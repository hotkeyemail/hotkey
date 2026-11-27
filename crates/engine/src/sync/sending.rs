//! Delivering outgoing mail (docs/email-engine-design.md, "Sending").
//!
//! Sending twice cannot be undone, so the order matters:
//!
//! 1. Messages whose last attempt has an unknown outcome (an unclear reply, or a
//!    crash mid-attempt) are looked up in sent mail first. Found means sent; not
//!    found means uncertain. Nothing new is sent while one is unresolved.
//! 2. Uncertain messages are looked for again for a while, because a provider's
//!    search can lag a message it just accepted. They are never sent again
//!    automatically: only the person can choose to.
//! 3. Due messages are sent one by one. Each is marked as being sent, durably,
//!    before the provider is called.
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::import::{Fetch, Importer};
use super::{SyncFailure, SyncSettings};
use crate::provider::{MailProvider, Outgoing, ProviderError, SendOutcome};
use crate::store::{AccountStore, SendResolution};
use crate::{RemoteLocation, Role};

/// Messages sent per pass, so a long queue cannot starve the rest of the pass.
const SENDS_PER_PASS: usize = 10;
const SENT_COPY_IMPORT_BUDGET: Duration = Duration::from_secs(5);
/// How long an uncertain message is looked for again. After a day a provider's
/// search has long caught up; the person decides from then on.
const RECHECK_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;

/// Milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Delivers what is due and returns when the next waiting message becomes due.
pub(super) async fn deliver_outgoing(
    store: &AccountStore,
    provider: &Arc<dyn MailProvider>,
    settings: SyncSettings,
    accepted_send: &mut bool,
) -> Result<Option<i64>, SyncFailure> {
    if !provider.supports_sending() {
        // Queued mail waits for an adapter that can send; nothing to wake for.
        return Ok(None);
    }
    verify_unknown_outcomes(store, provider.as_ref()).await?;
    recheck_uncertain(
        store,
        provider.as_ref(),
        settings.uncertain_recheck_interval,
    )
    .await;
    let mut sent_copies = Vec::new();
    let delivery = send_due(store, provider.as_ref(), accepted_send, &mut sent_copies).await;
    let imports = async {
        for copy in sent_copies {
            let _ = import_sent_copy(store, provider, copy).await;
        }
    };
    let _ = tokio::time::timeout(SENT_COPY_IMPORT_BUDGET, imports).await;
    delivery?;
    Ok(store.next_send_after().await?)
}

async fn verify_unknown_outcomes(
    store: &AccountStore,
    provider: &dyn MailProvider,
) -> Result<(), SyncFailure> {
    for unverified in store.unverified_sends().await? {
        // A failed lookup leaves it unverified and stops the pass: nothing new
        // may go out until we know whether this one did.
        let found = provider.find_sent(&unverified.rfc_message_id).await?;
        let resolution = if found {
            SendResolution::Sent { reference: None }
        } else {
            SendResolution::Uncertain {
                checked_at: now_ms(),
            }
        };
        store
            .resolve_send(unverified.id, "sending", &resolution)
            .await?;
    }
    Ok(())
}

/// Best effort: an unreachable provider just means trying again next pass.
async fn recheck_uncertain(store: &AccountStore, provider: &dyn MailProvider, interval: Duration) {
    let interval_ms = i64::try_from(interval.as_millis()).unwrap_or(i64::MAX);
    let Ok(uncertain) = store
        .uncertain_to_recheck(now_ms(), interval_ms, RECHECK_WINDOW_MS)
        .await
    else {
        return;
    };
    for message in uncertain {
        let resolution = match provider.find_sent(&message.rfc_message_id).await {
            Ok(true) => SendResolution::Sent { reference: None },
            Ok(false) => SendResolution::Uncertain {
                checked_at: now_ms(),
            },
            Err(_) => return,
        };
        if store
            .resolve_send(message.id, "uncertain", &resolution)
            .await
            .is_err()
        {
            return;
        }
    }
}

async fn send_due(
    store: &AccountStore,
    provider: &dyn MailProvider,
    accepted_send: &mut bool,
    sent_copies: &mut Vec<RemoteLocation>,
) -> Result<(), SyncFailure> {
    for _ in 0..SENDS_PER_PASS {
        let Some(claimed) = store.claim_due_send(now_ms()).await? else {
            break;
        };
        let message = Outgoing {
            raw: &claimed.raw,
            thread: claimed.thread_ref.as_deref(),
        };
        let (resolution, sent_copy) = match provider.send(message).await {
            Ok(SendOutcome::Accepted { location }) => {
                *accepted_send = true;
                store.clear_provider_counts();
                let reference = location.as_ref().map(|copy| copy.reference.clone());
                (SendResolution::Sent { reference }, location)
            }
            Ok(SendOutcome::Refused) => (SendResolution::Failed, None),
            Ok(SendOutcome::NotSent) => {
                store
                    .resolve_send(claimed.id, "sending", &SendResolution::Rescheduled)
                    .await?;
                // The provider is not ready (no token, rejected credentials):
                // back off instead of trying again at once.
                return Err(ProviderError::Temporary.into());
            }
            // Unknown outcome: the message stays marked as being sent and is
            // looked up first thing next pass.
            Err(error) => return Err(error.into()),
        };
        store
            .resolve_send(claimed.id, "sending", &resolution)
            .await?;
        sent_copies.extend(sent_copy);
    }
    Ok(())
}

async fn import_sent_copy(
    store: &AccountStore,
    provider: &Arc<dyn MailProvider>,
    copy: RemoteLocation,
) -> Result<(), SyncFailure> {
    if !store
        .mailboxes()
        .await?
        .iter()
        .any(|mailbox| mailbox.role == Some(Role::Sent))
    {
        return Ok(());
    }

    Importer {
        store,
        provider,
        scope: &copy.scope,
        concurrency: 1,
    }
    .import(&[copy.reference], Fetch::Full)
    .await
}
