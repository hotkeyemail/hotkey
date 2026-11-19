//! A provider that wraps another and records which lane each attachment fetch
//! used, so a test can show that fetching an attachment is foreground work.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

use std::sync::{Arc, Mutex};

use hotkey_engine::Capabilities;
use hotkey_engine::budget::Lane;
use hotkey_engine::provider::{
    AttachmentRequest, Changes, ListedPage, MailProvider, ProviderFuture, RemoteMailbox,
    RemoteState,
};

pub struct LaneProbe {
    inner: Arc<dyn MailProvider>,
    lane: Option<Lane>,
    /// Lanes of the provider handles that served `attachment`, in order.
    pub attachment_lanes: Arc<Mutex<Vec<Option<Lane>>>>,
    /// How many times the raw message was fetched, by lane.
    pub raw_lanes: Arc<Mutex<Vec<Option<Lane>>>>,
}

impl LaneProbe {
    pub fn new(inner: Arc<dyn MailProvider>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            lane: None,
            attachment_lanes: Arc::default(),
            raw_lanes: Arc::default(),
        })
    }

    pub fn attachment_lanes(&self) -> Vec<Option<Lane>> {
        self.attachment_lanes
            .lock()
            .map(|lanes| lanes.clone())
            .unwrap_or_default()
    }

    pub fn raw_lanes(&self) -> Vec<Option<Lane>> {
        self.raw_lanes
            .lock()
            .map(|lanes| lanes.clone())
            .unwrap_or_default()
    }
}

impl MailProvider for LaneProbe {
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }

    fn with_lane(&self, lane: Lane) -> Option<Arc<dyn MailProvider>> {
        Some(Arc::new(Self {
            inner: Arc::clone(&self.inner),
            lane: Some(lane),
            attachment_lanes: Arc::clone(&self.attachment_lanes),
            raw_lanes: Arc::clone(&self.raw_lanes),
        }))
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        self.inner.mailboxes()
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        self.inner.scopes()
    }

    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String> {
        self.inner.current_cursor(scope)
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        self.inner.changes_since(scope, cursor)
    }

    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        self.inner.list(scope, page, limit)
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        self.inner.states(scope, references)
    }

    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        if let Ok(mut lanes) = self.raw_lanes.lock() {
            lanes.push(self.lane);
        }
        self.inner.raw(scope, reference)
    }

    fn attachment<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
        request: AttachmentRequest<'a>,
    ) -> ProviderFuture<'a, Vec<u8>> {
        if let Ok(mut lanes) = self.attachment_lanes.lock() {
            lanes.push(self.lane);
        }
        self.inner.attachment(scope, reference, request)
    }
}
