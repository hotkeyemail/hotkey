//! Testable offer/download lifecycle; the production adapter alone performs crypto.
use super::{MAX_DOWNLOAD, UpdateSnapshot, plain_version};
use std::{future::Future, time::Duration};
use tokio::sync::watch;

pub(super) trait Offer: Clone + Send + Sync {
    fn version(&self) -> &str;
    fn notes(&self) -> &str;
    fn same(&self, other: &Self) -> bool;
    fn valid_transport(&self) -> bool;
    /// Resolves successfully only after signature and signed-version verification.
    fn download(
        &self,
        progress: impl FnMut(usize, Option<u64>) + Send,
    ) -> impl Future<Output = Result<Vec<u8>, ()>> + Send;
}
pub(super) trait Source: Send + Sync {
    type Offer: Offer;
    fn check(&self) -> impl Future<Output = Result<Option<Self::Offer>, ()>> + Send;
}
pub(super) struct Session<S: Source> {
    pub source: S,
    pub offer: Option<S::Offer>,
    pub bytes: Option<Vec<u8>>,
    disabled: bool,
}
impl<S: Source> Session<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            offer: None,
            bytes: None,
            disabled: false,
        }
    }
    pub fn disable(&mut self) {
        self.disabled = true;
        self.offer = None;
        self.bytes = None;
    }
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }
    pub async fn refresh(
        &mut self,
        check: bool,
        download: bool,
        state: &watch::Sender<UpdateSnapshot>,
    ) -> bool {
        if self.disabled {
            return false;
        }
        if check {
            state.send_replace(UpdateSnapshot::Checking);
            match self.source.check().await {
                Ok(found) => {
                    if !matches!((&self.offer, &found), (Some(a), Some(b)) if a.same(b)) {
                        self.bytes = None;
                    }
                    self.offer = found;
                }
                Err(()) => return false,
            }
        }
        let Some(offer) = self.offer.as_ref() else {
            state.send_replace(UpdateSnapshot::Idle);
            return true;
        };
        if !offer.valid_transport()
            || !plain_version(offer.version())
            || offer.notes().len() > 64 * 1024
        {
            self.offer = None;
            self.bytes = None;
            return false;
        }
        let version = offer.version().to_owned();
        let notes = offer.notes().to_owned();
        if self.bytes.is_none() && download {
            let limit = tokio::sync::Notify::new();
            let mut received = 0usize;
            let mut exceeded = false;
            let work = offer.download(|chunk, total| {
                received = received.saturating_add(chunk);
                if received > MAX_DOWNLOAD || total.is_some_and(|size| size > MAX_DOWNLOAD as u64) {
                    exceeded = true;
                    limit.notify_one();
                }
                state.send_replace(UpdateSnapshot::Downloading {
                    received: received.to_string(),
                    total: total.map(|n| n.to_string()),
                });
            });
            let downloaded = tokio::select! {
                _ = limit.notified() => return false,
                result = tokio::time::timeout(Duration::from_secs(15 * 60), work) => result,
            };
            if exceeded {
                return false;
            }
            match downloaded {
                Ok(Ok(bytes)) if bytes.len() <= MAX_DOWNLOAD => self.bytes = Some(bytes),
                _ => return false,
            }
        }
        state.send_replace(if self.bytes.is_some() {
            UpdateSnapshot::Ready { version, notes }
        } else {
            UpdateSnapshot::Available { version, notes }
        });
        true
    }
}

// The plugin's request timeout travels with an offer and also governs downloads.
// Bound metadata independently instead of imposing its short deadline on artifacts.
async fn check_with_deadline<T, E>(
    work: impl Future<Output = Result<T, E>>,
    deadline: Duration,
) -> Result<T, ()> {
    tokio::time::timeout(deadline, work)
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}

impl Source for tauri_plugin_updater::Updater {
    type Offer = tauri_plugin_updater::Update;
    async fn check(&self) -> Result<Option<Self::Offer>, ()> {
        check_with_deadline(self.check(), Duration::from_secs(30)).await
    }
}
impl Offer for tauri_plugin_updater::Update {
    fn version(&self) -> &str {
        &self.version
    }
    fn notes(&self) -> &str {
        self.body.as_deref().unwrap_or_default()
    }
    fn same(&self, other: &Self) -> bool {
        super::same_offer(Some(self), Some(other))
    }
    fn valid_transport(&self) -> bool {
        self.download_url.scheme() == "https"
            && self.download_url.username().is_empty()
            && self.download_url.password().is_none()
            && self.download_url.fragment().is_none()
    }
    async fn download(
        &self,
        progress: impl FnMut(usize, Option<u64>) + Send,
    ) -> Result<Vec<u8>, ()> {
        self.download(progress, || {}).await.map_err(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    };
    #[derive(Clone)]
    struct FakeOffer {
        version: String,
        signature_ok: bool,
        oversized: bool,
        downloads: Arc<AtomicU32>,
    }
    impl Offer for FakeOffer {
        fn version(&self) -> &str {
            &self.version
        }
        fn notes(&self) -> &str {
            "<script>untrusted notes</script>"
        }
        fn same(&self, other: &Self) -> bool {
            self.version == other.version && self.signature_ok == other.signature_ok
        }
        fn valid_transport(&self) -> bool {
            true
        }
        async fn download(
            &self,
            mut progress: impl FnMut(usize, Option<u64>) + Send,
        ) -> Result<Vec<u8>, ()> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            progress(if self.oversized { MAX_DOWNLOAD + 1 } else { 3 }, Some(3));
            if self.signature_ok {
                Ok(vec![1, 2, 3])
            } else {
                Err(())
            }
        }
    }
    struct FakeSource(Mutex<Result<Option<FakeOffer>, ()>>);
    impl Source for FakeSource {
        type Offer = FakeOffer;
        async fn check(&self) -> Result<Option<FakeOffer>, ()> {
            self.0.lock().expect("fake").clone()
        }
    }
    #[tokio::test]
    async fn uncertain_channel_save_disables_old_session_even_after_source_changes() {
        let downloads = Arc::new(AtomicU32::new(0));
        let offer = FakeOffer {
            version: "0.1.1".into(),
            signature_ok: true,
            oversized: false,
            downloads: downloads.clone(),
        };
        let mut session = Session::new(FakeSource(Mutex::new(Ok(Some(offer.clone())))));
        let (state, _) = watch::channel(UpdateSnapshot::Idle);
        assert!(session.refresh(true, true, &state).await);
        session.disable();
        let mut later = offer;
        later.version = "0.1.2".into();
        *session.source.0.lock().expect("fake") = Ok(Some(later));
        assert!(!session.refresh(true, true, &state).await);
        assert!(session.offer.is_none() && session.bytes.is_none());
        assert_eq!(downloads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn stalled_metadata_is_cancelled_without_shortening_download_requests() {
        let stalled = std::future::pending::<Result<(), ()>>();
        assert_eq!(
            check_with_deadline(stalled, Duration::from_millis(1)).await,
            Err(())
        );
        assert_eq!(
            check_with_deadline(async { Ok::<_, ()>(Some(42)) }, Duration::from_secs(30)).await,
            Ok(Some(42))
        );
    }

    #[tokio::test]
    async fn invalid_metadata_and_oversized_download_never_become_ready() {
        let downloads = Arc::new(AtomicU32::new(0));
        let mut offer = FakeOffer {
            version: "0.1.1-nightly.1".into(),
            signature_ok: true,
            oversized: false,
            downloads: downloads.clone(),
        };
        let mut session = Session::new(FakeSource(Mutex::new(Ok(Some(offer.clone())))));
        let (state, _) = watch::channel(UpdateSnapshot::Idle);
        assert!(!session.refresh(true, true, &state).await);
        assert_eq!(downloads.load(Ordering::SeqCst), 0);
        offer.version = "0.1.1".into();
        offer.oversized = true;
        *session.source.0.lock().expect("fake") = Ok(Some(offer));
        assert!(!session.refresh(true, true, &state).await);
        assert!(session.bytes.is_none());
    }

    #[tokio::test]
    async fn check_failure_and_bad_signature_recover_without_installable_bytes() {
        let source = FakeSource(Mutex::new(Err(())));
        let mut session = Session::new(source);
        let (state, _) = watch::channel(UpdateSnapshot::Idle);
        assert!(!session.refresh(true, true, &state).await);
        let downloads = Arc::new(AtomicU32::new(0));
        let mut offer = FakeOffer {
            version: "0.1.1".into(),
            signature_ok: false,
            oversized: false,
            downloads: downloads.clone(),
        };
        *session.source.0.lock().expect("fake") = Ok(Some(offer.clone()));
        assert!(!session.refresh(true, true, &state).await);
        assert!(session.bytes.is_none());
        offer.signature_ok = true;
        *session.source.0.lock().expect("fake") = Ok(Some(offer));
        assert!(session.refresh(true, true, &state).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Ready { .. }));
        assert_eq!(downloads.load(Ordering::SeqCst), 2);
    }
    #[tokio::test]
    async fn explicit_download_and_offer_withdrawal_control_cached_bytes() {
        let downloads = Arc::new(AtomicU32::new(0));
        let offer = FakeOffer {
            version: "0.1.1".into(),
            signature_ok: true,
            oversized: false,
            downloads: downloads.clone(),
        };
        let mut session = Session::new(FakeSource(Mutex::new(Ok(Some(offer)))));
        let (state, _) = watch::channel(UpdateSnapshot::Idle);
        assert!(session.refresh(true, false, &state).await);
        assert_eq!(downloads.load(Ordering::SeqCst), 0);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Available { .. }));
        assert!(session.refresh(false, true, &state).await);
        assert!(session.refresh(true, true, &state).await);
        assert_eq!(
            downloads.load(Ordering::SeqCst),
            1,
            "reuse identical verified offer"
        );
        *session.source.0.lock().expect("fake") = Ok(None);
        assert!(session.refresh(true, true, &state).await);
        assert!(session.bytes.is_none(), "withdrawal discards the package");
        assert!(matches!(*state.borrow(), UpdateSnapshot::Idle));
    }
}
