//! A Gmail-like provider whose requests cost quota units and take time.
//!
//! It uses the engine's real [`RequestBudget`] the way an adapter does (cost charged
//! before the request, lanes, the in-flight limits) and meters what it receives like
//! the provider would: more than the quota in any minute is answered with a
//! throttling failure. Tests read back what happened: the busiest minute, throttled
//! requests, the order things were fetched in and how many fetches overlapped.
//!
//! `speed` multiplies the allowance (budget and quota alike), so a test about
//! scheduling is not slowed by a quota it is not about. These tests run in real time:
//! the store's SQLite threads cannot be driven by a paused clock.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hotkey_engine::budget::{BudgetConfig, Lane, RequestBudget};
use hotkey_engine::provider::{
    ApplyResult, Changes, ListedPage, MailProvider, ProviderError, ProviderFuture, RemoteFull,
    RemoteHead, RemoteMailbox, RemoteMailboxCounts, RemoteOperation, RemoteState, RequestMetrics,
};
use hotkey_engine::{Capabilities, Role};
use tokio::sync::Semaphore;
use tokio::time::Instant;

pub const SCOPE: &str = "account";
/// The provider's per-user quota, in units per minute.
pub const QUOTA_PER_MINUTE: u32 = 6_000;

const LIST_UNITS: u32 = 5;
const METADATA_UNITS: u32 = 20;
const RAW_UNITS: u32 = 60;
const LABEL_UNITS: u32 = 1;
const HISTORY_UNITS: u32 = 2;
const MODIFY_UNITS: u32 = 5;

/// One request as the provider saw it.
#[derive(Debug, Clone)]
pub struct Call {
    pub at: Instant,
    pub lane: Lane,
    pub kind: &'static str,
    pub reference: String,
}

struct Data {
    inbox: u32,
    sent: u32,
    spam: u32,
    /// Units spent by requests in the last minute, for the quota.
    window: VecDeque<(Instant, u32)>,
    busiest_minute: u32,
    throttled: u32,
    calls: Vec<Call>,
    in_flight: u32,
    most_in_flight: u32,
    /// Backfill requests are throttled until then, whatever the quota says.
    throttle_backfill_until: Option<Instant>,
    applied: Vec<Instant>,
    counts: [u32; 3],
    /// Every share of the allowance the engine asked for, in order.
    shares: Vec<u8>,
}

struct Shared {
    budget: RequestBudget,
    quota: u32,
    latency: Duration,
    account: Arc<Semaphore>,
    background: Arc<Semaphore>,
    data: Mutex<Data>,
}

/// An account with `inbox` messages in the Inbox, `sent` sent and `spam` in Spam.
/// References are `i<n>`, `s<n>` and `x<n>`; larger numbers are newer.
#[derive(Clone)]
pub struct SimGmail {
    shared: Arc<Shared>,
    lane: Lane,
}

impl SimGmail {
    pub fn new(inbox: u32, sent: u32, spam: u32, latency: Duration, speed: u32) -> Self {
        Self {
            shared: Arc::new(Shared {
                budget: RequestBudget::new(
                    BudgetConfig::new(QUOTA_PER_MINUTE * speed, 300 * speed),
                    80,
                ),
                quota: QUOTA_PER_MINUTE * speed,
                latency,
                account: Arc::new(Semaphore::new(4)),
                background: Arc::new(Semaphore::new(3)),
                data: Mutex::new(Data {
                    inbox,
                    sent,
                    spam,
                    window: VecDeque::new(),
                    busiest_minute: 0,
                    throttled: 0,
                    calls: Vec::new(),
                    in_flight: 0,
                    most_in_flight: 0,
                    throttle_backfill_until: None,
                    applied: Vec::new(),
                    counts: [0; 3],
                    shares: Vec::new(),
                }),
            }),
            lane: Lane::Incremental,
        }
    }

    fn with_data<T>(&self, change: impl FnOnce(&mut Data) -> T) -> T {
        let mut data = self
            .shared
            .data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        change(&mut data)
    }

    /// Throttles every backfill-lane request for `duration` from now.
    pub fn throttle_backfill_for(&self, duration: Duration) {
        self.with_data(|data| data.throttle_backfill_until = Some(Instant::now() + duration));
    }

    /// The most units any single minute carried.
    pub fn busiest_minute(&self) -> u32 {
        self.with_data(|data| data.busiest_minute)
    }

    /// How many requests the provider answered with a throttling failure.
    pub fn throttled(&self) -> u32 {
        self.with_data(|data| data.throttled)
    }

    pub fn calls(&self) -> Vec<Call> {
        self.with_data(|data| data.calls.clone())
    }

    /// The most requests of one kind that were ever in flight at once.
    pub fn most_in_flight(&self) -> u32 {
        self.with_data(|data| data.most_in_flight)
    }

    /// When each organizing change reached the provider.
    pub fn applied_at(&self) -> Vec<Instant> {
        self.with_data(|data| data.applied.clone())
    }

    /// Every share of the allowance the engine asked for, in order.
    pub fn shares(&self) -> Vec<u8> {
        self.with_data(|data| data.shares.clone())
    }

    /// Units spent per lane (foreground, incremental, backfill).
    pub fn units_by_lane(&self) -> [u32; 3] {
        self.with_data(|data| data.counts)
    }

    /// One request: waits for the budget and an in-flight place like an adapter,
    /// takes `latency`, then is metered like the provider would.
    async fn request(
        &self,
        lane: Lane,
        kind: &'static str,
        reference: &str,
        units: u32,
    ) -> Result<(), ProviderError> {
        self.shared.budget.acquire(lane, units).await;
        let _background = if lane == Lane::Foreground {
            None
        } else {
            Some(
                Arc::clone(&self.shared.background)
                    .acquire_owned()
                    .await
                    .map_err(|_| ProviderError::Failed)?,
            )
        };
        let _account = Arc::clone(&self.shared.account)
            .acquire_owned()
            .await
            .map_err(|_| ProviderError::Failed)?;
        self.with_data(|data| {
            data.in_flight += 1;
            data.most_in_flight = data.most_in_flight.max(data.in_flight);
            data.calls.push(Call {
                at: Instant::now(),
                lane,
                kind,
                reference: reference.to_owned(),
            });
        });
        tokio::time::sleep(self.shared.latency).await;
        let throttled = self.with_data(|data| {
            data.in_flight -= 1;
            let now = Instant::now();
            data.counts[lane.index()] += units;
            while data
                .window
                .front()
                .is_some_and(|(at, _)| now.duration_since(*at) >= Duration::from_secs(60))
            {
                data.window.pop_front();
            }
            data.window.push_back((now, units));
            let minute: u32 = data.window.iter().map(|(_, units)| units).sum();
            let forced = lane == Lane::Backfill
                && data
                    .throttle_backfill_until
                    .is_some_and(|until| now < until);
            if minute > self.shared.quota || forced {
                data.throttled += 1;
                true
            } else {
                data.busiest_minute = data.busiest_minute.max(minute);
                false
            }
        });
        if throttled {
            // A short Retry-After keeps the tests quick; the budget's own default
            // pause is covered by its unit tests.
            self.shared
                .budget
                .report_throttled(Some(Duration::from_millis(200)));
            return Err(ProviderError::Temporary);
        }
        Ok(())
    }

    fn reference_state(&self, reference: &str) -> Result<RemoteState, ProviderError> {
        let (kind, number) = reference.split_at(1);
        let number: i64 = number.parse().map_err(|_| ProviderError::Failed)?;
        let label = match kind {
            "i" => "INBOX",
            "s" => "SENT",
            "x" => "SPAM",
            _ => return Err(ProviderError::Failed),
        };
        Ok(RemoteState {
            reference: reference.to_owned(),
            thread: Some(format!("t{reference}")),
            mailboxes: vec![label.to_owned()],
            unread: true,
            received_at: number * 1_000,
        })
    }

    fn raw_of(reference: &str) -> Vec<u8> {
        format!(
            "From: Sender <sender@example.test>\r\nSubject: Message {reference}\r\n\
             Message-ID: <{reference}@example.test>\r\n\r\nSynthetic body of {reference}.\r\n"
        )
        .into_bytes()
    }

    /// Every reference in the order history should download.
    fn history(&self) -> Vec<String> {
        let (inbox, sent, spam) = self.with_data(|data| (data.inbox, data.sent, data.spam));
        let newest_first = |prefix: &str, count: u32| -> Vec<String> {
            (1..=count).rev().map(|n| format!("{prefix}{n}")).collect()
        };
        let mut all = newest_first("i", inbox);
        all.extend(newest_first("s", sent));
        all.extend(newest_first("x", spam));
        all
    }

    fn page_of(all: &[String], page: Option<&str>, limit: u32) -> ListedPage {
        let start: usize = page.and_then(|token| token.parse().ok()).unwrap_or(0);
        let end = (start + usize::try_from(limit).unwrap_or(usize::MAX)).min(all.len());
        ListedPage {
            references: all[start.min(end)..end].to_vec(),
            next_page: (end < all.len()).then(|| end.to_string()),
        }
    }
}

impl MailProvider for SimGmail {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: true,
        }
    }

    fn request_metrics(&self) -> RequestMetrics {
        RequestMetrics::default()
    }

    fn with_lane(&self, lane: Lane) -> Option<Arc<dyn MailProvider>> {
        Some(Arc::new(Self {
            shared: Arc::clone(&self.shared),
            lane,
        }))
    }

    fn set_request_budget(&self, percent: u8) {
        self.with_data(|data| {
            if data.shares.last() != Some(&percent) {
                data.shares.push(percent);
            }
        });
        self.shared.budget.set_share(percent);
    }

    fn supports_organizing_push(&self) -> bool {
        true
    }

    fn apply<'a>(&'a self, _operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        Box::pin(async move {
            // Changes are the person's own work whatever handle they arrive through.
            self.with_data(|data| data.applied.push(Instant::now()));
            self.request(Lane::Foreground, "modify", "", MODIFY_UNITS)
                .await?;
            Ok(ApplyResult::Applied)
        })
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            self.request(self.lane, "labels", "", LABEL_UNITS).await?;
            Ok(vec![
                RemoteMailbox {
                    reference: "INBOX".into(),
                    name: "Inbox".into(),
                    role: Some(Role::Inbox),
                    ..RemoteMailbox::default()
                },
                RemoteMailbox {
                    reference: "SENT".into(),
                    name: "Sent".into(),
                    role: Some(Role::Sent),
                    ..RemoteMailbox::default()
                },
                RemoteMailbox {
                    reference: "SPAM".into(),
                    name: "Spam".into(),
                    role: Some(Role::Spam),
                    ..RemoteMailbox::default()
                },
            ])
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteMailboxCounts>> {
        Box::pin(async { Ok(None) })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async { Ok(vec![SCOPE.to_owned()]) })
    }

    fn current_cursor<'a>(&'a self, _scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async move {
            self.request(self.lane, "profile", "", LABEL_UNITS).await?;
            Ok("1".to_owned())
        })
    }

    fn changes_since<'a>(
        &'a self,
        _scope: &'a str,
        cursor: &'a str,
    ) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            self.request(self.lane, "history", "", HISTORY_UNITS)
                .await?;
            Ok(Changes {
                changed: Vec::new(),
                removed: Vec::new(),
                cursor: cursor.to_owned(),
            })
        })
    }

    fn list<'a>(
        &'a self,
        _scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            self.request(self.lane, "list", "", LIST_UNITS).await?;
            Ok(Self::page_of(&self.history(), page, limit))
        })
    }

    fn inbox_list<'a>(
        &'a self,
        _scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        Box::pin(async move {
            self.request(self.lane, "inbox-list", "", LIST_UNITS)
                .await?;
            let inbox = self.with_data(|data| data.inbox);
            let all: Vec<String> = (1..=inbox).rev().map(|n| format!("i{n}")).collect();
            Ok(Some(Self::page_of(&all, page, limit)))
        })
    }

    fn heads<'a>(
        &'a self,
        _scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        Box::pin(async move {
            let mut heads = Vec::new();
            for reference in references {
                self.request(self.lane, "heads", reference, METADATA_UNITS)
                    .await?;
                heads.push(RemoteHead {
                    state: self.reference_state(reference)?,
                    headers: Some(
                        format!(
                            "From: Sender <sender@example.test>\r\nSubject: Message {reference}\r\n\
                             Message-ID: <{reference}@example.test>\r\n\r\n"
                        )
                        .into_bytes(),
                    ),
                    snippet: Some(format!("Preview of {reference}")),
                });
            }
            Ok(heads)
        })
    }

    fn full<'a>(&'a self, _scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        Box::pin(async move {
            self.request(self.lane, "full", reference, RAW_UNITS)
                .await?;
            Ok(RemoteFull {
                state: self.reference_state(reference)?,
                raw: Self::raw_of(reference),
            })
        })
    }

    fn states<'a>(
        &'a self,
        _scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            let mut states = Vec::new();
            for reference in references {
                self.request(self.lane, "states", reference, METADATA_UNITS)
                    .await?;
                states.push(self.reference_state(reference)?);
            }
            Ok(states)
        })
    }

    fn raw<'a>(&'a self, _scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            self.request(self.lane, "raw", reference, RAW_UNITS).await?;
            Ok(Self::raw_of(reference))
        })
    }
}
