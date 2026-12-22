//! Testable offer/download lifecycle; the production adapter alone performs crypto.
use super::{MAX_DOWNLOAD, UpdateSnapshot, plain_version};
use crate::update_restart::{RestartAttempt, RestartSafety};
use crate::update_schedule::Schedule;
use std::time::SystemTime;
use std::{future::Future, time::Duration};
use tokio::sync::watch;

pub(super) async fn until_stopped<T>(
    stopped: &mut watch::Receiver<bool>,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        _ = stopped.changed() => None,
        result = work => Some(result),
    }
}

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
#[derive(Clone, Copy)]
pub(super) enum Request {
    Check { automatic_download: bool },
    Download,
}

/// Why an installation did not complete.
#[derive(Debug)]
pub(super) enum InstallError {
    /// The installation failed without stranding the previous app.
    Failed,
    /// Replacing and restoring both failed; `previous_app` is where the app was kept.
    RecoveryRequired { previous_app: String },
}

enum Abort {
    Blocked,
    Unconfirmed,
    Install(InstallError),
    Abandoned,
}

pub(super) struct Session<S: Source> {
    source: S,
    schedule: Schedule,
    state: watch::Sender<UpdateSnapshot>,
    offer: Option<S::Offer>,
    bytes: Option<Vec<u8>>,
    disabled: bool,
}
impl<S: Source> Session<S> {
    pub fn new(source: S, state: watch::Sender<UpdateSnapshot>, now: SystemTime) -> Self {
        Self {
            source,
            state,
            schedule: Schedule::new(now),
            offer: None,
            bytes: None,
            disabled: false,
        }
    }
    /// Starts over with another channel's source, discarding the current offer.
    ///
    /// A disabled session ignores the change, so its recovery snapshot stays.
    pub fn change_channel(&mut self, source: S, now: SystemTime) {
        if self.disabled {
            return;
        }
        self.state.send_replace(UpdateSnapshot::Idle);
        *self = Self::new(source, self.state.clone(), now);
    }

    pub fn disable(&mut self) {
        self.disabled = true;
        self.offer = None;
        self.bytes = None;
        self.state
            .send_replace(UpdateSnapshot::ChannelRecoveryRequired);
    }

    pub fn due(&self, now: SystemTime, automatic: bool) -> bool {
        !self.disabled && self.schedule.due(now, automatic)
    }

    fn ready(&self) -> bool {
        self.bytes.is_some()
    }

    /// Installs the downloaded offer and requests a restart, if mail is safe to leave.
    ///
    /// Does nothing without downloaded bytes, on a disabled session or during
    /// another restart. A failure reopens sends and then publishes its snapshot.
    ///
    /// Setting `stopped` cancels preparation and offer revalidation. Once the
    /// installation has started, this returns without waiting for it, publishing
    /// nothing and leaving sends refused. Waiting could deadlock, because the
    /// installation may need the thread that is blocked on this shutdown.
    pub async fn restart<'a, P, F>(
        &mut self,
        safety: &'a RestartSafety,
        stopped: &mut watch::Receiver<bool>,
        now: impl FnOnce() -> SystemTime,
        prepare: impl FnOnce(RestartAttempt<'a>) -> P,
        install: impl FnOnce(S::Offer, Vec<u8>) -> F,
        request_restart: impl FnOnce(),
    ) where
        P: Future<Output = Option<RestartAttempt<'a>>>,
        F: Future<Output = Result<(), InstallError>>,
    {
        if self.disabled || !self.ready() {
            return;
        }
        let Some(attempt) = safety.begin_restart() else {
            return;
        };
        self.state.send_replace(UpdateSnapshot::PreparingRestart);
        match self
            .install_confirmed(attempt, stopped, prepare, install)
            .await
        {
            Ok(()) => request_restart(),
            Err(Abort::Blocked) => {
                self.state.send_replace(UpdateSnapshot::RestartBlocked);
            }
            Err(Abort::Unconfirmed | Abort::Install(InstallError::Failed)) => {
                self.completed(now(), false);
            }
            Err(Abort::Install(InstallError::RecoveryRequired { previous_app })) => {
                self.disabled = true;
                self.state
                    .send_replace(UpdateSnapshot::InstallRecoveryRequired { previous_app });
            }
            Err(Abort::Abandoned) => {}
        }
    }

    async fn install_confirmed<'a, P, F>(
        &mut self,
        attempt: RestartAttempt<'a>,
        stopped: &mut watch::Receiver<bool>,
        prepare: impl FnOnce(RestartAttempt<'a>) -> P,
        install: impl FnOnce(S::Offer, Vec<u8>) -> F,
    ) -> Result<(), Abort>
    where
        P: Future<Output = Option<RestartAttempt<'a>>>,
        F: Future<Output = Result<(), InstallError>>,
    {
        let attempt = until_stopped(stopped, prepare(attempt))
            .await
            .flatten()
            .ok_or(Abort::Blocked)?;
        let (offer, bytes) = until_stopped(stopped, self.confirmed_package())
            .await
            .ok_or(Abort::Blocked)?
            .ok_or(Abort::Unconfirmed)?;
        let Some(installed) = until_stopped(stopped, install(offer, bytes)).await else {
            attempt.commit();
            return Err(Abort::Abandoned);
        };
        installed.map_err(Abort::Install)?;
        attempt.commit();
        Ok(())
    }

    async fn confirmed_package(&mut self) -> Option<(S::Offer, Vec<u8>)> {
        if !self.ready() {
            return None;
        }
        let checked = self.source.check().await;
        let bytes = self.bytes.take()?;
        let current = self.offer.take()?;
        let fresh = checked.ok()??;
        current.same(&fresh).then_some((current, bytes))
    }

    fn completed(&mut self, now: SystemTime, success: bool) {
        self.schedule.completed(now, success);
        if !success {
            self.state.send_replace(UpdateSnapshot::Failed);
        }
    }

    pub async fn refresh(&mut self, request: Request, now: impl FnOnce() -> SystemTime) -> bool {
        if self.disabled {
            return false;
        }
        let success = self.fetch(request).await;
        self.completed(now(), success);
        success
    }

    async fn fetch(&mut self, request: Request) -> bool {
        let state = &self.state;
        state.send_replace(UpdateSnapshot::Checking);
        let Ok(found) = self.source.check().await else {
            self.bytes = None;
            self.offer = None;
            return false;
        };
        let unchanged = matches!((&self.offer, &found), (Some(a), Some(b)) if a.same(b));
        if !unchanged {
            self.bytes = None;
        }
        self.offer = found;
        let download = match request {
            Request::Check { automatic_download } => automatic_download,
            Request::Download => unchanged,
        };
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
    use std::pin::Pin;
    use std::sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU32, Ordering},
    };
    use std::task::{Context, Wake, Waker};
    const AUTO: Request = Request::Check {
        automatic_download: true,
    };
    const MANUAL: Request = Request::Check {
        automatic_download: false,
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
            tokio::task::yield_now().await;
            self.0.lock().expect("fake").clone()
        }
    }

    async fn ready_session() -> (Session<FakeSource>, watch::Receiver<UpdateSnapshot>) {
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(
            FakeSource(Mutex::new(Ok(Some(FakeOffer {
                version: "0.1.1".into(),
                signature_ok: true,
                oversized: false,
                downloads: Arc::default(),
            })))),
            sender,
            SystemTime::now(),
        );
        assert!(session.refresh(AUTO, SystemTime::now).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Ready { .. }));
        (session, state)
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_during_preparation_or_revalidation_reopens_sends_without_installing() {
        for stall_preparation in [true, false] {
            let (mut session, state) = ready_session().await;
            let safety = RestartSafety::default();
            let (stop, mut stopped) = watch::channel(false);
            let restart = session.restart(
                &safety,
                &mut stopped,
                SystemTime::now,
                |attempt| async move {
                    if stall_preparation {
                        std::future::pending::<()>().await;
                    }
                    Some(attempt)
                },
                |_, _| async { panic!("installation after shutdown") },
                || panic!("restart"),
            );
            let shutdown = async {
                assert!(safety.begin_send().is_none());
                stop.send(true).expect("worker");
            };
            tokio::time::timeout(Duration::from_secs(1), async {
                tokio::join!(biased; restart, shutdown);
            })
            .await
            .expect("shutdown must cancel pending work");
            assert!(safety.begin_send().is_some());
            assert!(matches!(*state.borrow(), UpdateSnapshot::RestartBlocked));
            assert!(session.ready());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_leaves_a_started_install_pending_with_sends_blocked() {
        let (mut session, state) = ready_session().await;
        let safety = RestartSafety::default();
        let (stop, mut stopped) = watch::channel(false);
        let (started, installing) = tokio::sync::oneshot::channel();
        let restart = session.restart(
            &safety,
            &mut stopped,
            SystemTime::now,
            |attempt| std::future::ready(Some(attempt)),
            |_, _| async {
                started.send(()).expect("shutdown");
                std::future::pending().await
            },
            || panic!("restart"),
        );
        let shutdown = async {
            installing.await.expect("installer started");
            stop.send(true).expect("worker");
        };
        tokio::time::timeout(Duration::from_secs(1), async {
            tokio::join!(biased; restart, shutdown);
        })
        .await
        .expect("shutdown must not wait for the installation");
        assert!(safety.begin_send().is_none());
        assert!(matches!(*state.borrow(), UpdateSnapshot::PreparingRestart));
    }

    #[derive(Default)]
    struct PublicationProbe {
        safety: RestartSafety,
        sends_open: OnceLock<bool>,
    }
    impl Wake for PublicationProbe {
        fn wake(self: Arc<Self>) {
            let _ = self.sends_open.set(self.safety.begin_send().is_some());
        }
    }

    fn probe_next_publication(
        probe: &Arc<PublicationProbe>,
        mut state: watch::Receiver<UpdateSnapshot>,
    ) -> Pin<Box<dyn Future<Output = ()>>> {
        state.borrow_and_update();
        let mut published = Box::pin(async move {
            let _ = state.changed().await;
        });
        let waker = Waker::from(Arc::clone(probe));
        assert!(
            published
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
        published
    }

    #[tokio::test]
    async fn every_failure_is_published_after_sends_reopen() {
        for (prepared, offered, installed) in [
            (false, true, Ok(())),
            (true, false, Ok(())),
            (true, true, Err(InstallError::Failed)),
            (
                true,
                true,
                Err(InstallError::RecoveryRequired {
                    previous_app: "/previous.app".into(),
                }),
            ),
        ] {
            let (mut session, state) = ready_session().await;
            if !offered {
                *session.source.0.lock().expect("fake") = Ok(None);
            }
            let probe = Arc::new(PublicationProbe::default());
            let mut published = None;
            session
                .restart(
                    &probe.safety,
                    &mut watch::channel(false).1,
                    || SystemTime::UNIX_EPOCH,
                    |attempt| {
                        published = Some(probe_next_publication(&probe, state.clone()));
                        std::future::ready(prepared.then_some(attempt))
                    },
                    |_, _| async { installed },
                    || panic!("restart"),
                )
                .await;
            assert_eq!(probe.sends_open.get(), Some(&true), "{:?}", *state.borrow());
        }
    }

    #[tokio::test]
    async fn blocked_preparation_can_retry_but_failed_install_consumes_the_package() {
        let (mut session, state) = ready_session().await;
        let safety = RestartSafety::default();
        session
            .restart(
                &safety,
                &mut watch::channel(false).1,
                || SystemTime::UNIX_EPOCH,
                |_| std::future::ready(None),
                |_, _| async { panic!("blocked") },
                || panic!("restart"),
            )
            .await;
        assert!(matches!(*state.borrow(), UpdateSnapshot::RestartBlocked));
        assert!(safety.begin_send().is_some());
        session
            .restart(
                &safety,
                &mut watch::channel(false).1,
                || SystemTime::UNIX_EPOCH,
                |attempt| std::future::ready(Some(attempt)),
                |_, _| async { Err(InstallError::Failed) },
                || panic!("restart"),
            )
            .await;
        assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
        assert!(!session.due(SystemTime::UNIX_EPOCH + Duration::from_secs(119), true));
        assert!(session.due(SystemTime::UNIX_EPOCH + Duration::from_secs(120), true));
        assert!(safety.begin_send().is_some());
        session
            .restart(
                &safety,
                &mut watch::channel(false).1,
                || SystemTime::UNIX_EPOCH,
                |attempt| std::future::ready(Some(attempt)),
                |_, _| async { panic!("reused package") },
                || panic!("restart"),
            )
            .await;
    }

    #[tokio::test]
    async fn failed_restore_preserves_recovery_across_checks_and_channel_changes() {
        let (mut session, state) = ready_session().await;
        let safety = RestartSafety::default();
        session
            .restart(
                &safety,
                &mut watch::channel(false).1,
                || SystemTime::UNIX_EPOCH,
                |attempt| std::future::ready(Some(attempt)),
                |_, _| async {
                    Err(InstallError::RecoveryRequired {
                        previous_app: "/previous.app".into(),
                    })
                },
                || panic!("restart"),
            )
            .await;
        assert!(safety.begin_send().is_some());
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        session.change_channel(FakeSource(Mutex::new(Ok(None))), SystemTime::now());
        assert!(
            matches!(&*state.borrow(), UpdateSnapshot::InstallRecoveryRequired {previous_app} if previous_app == "/previous.app")
        );
    }

    #[tokio::test]
    async fn explicit_restart_installs_verified_bytes_once() {
        let (mut session, _state) = ready_session().await;
        let safety = &RestartSafety::default();
        let actions = &std::cell::RefCell::new(Vec::new());
        session
            .restart(
                safety,
                &mut watch::channel(false).1,
                || SystemTime::UNIX_EPOCH,
                |attempt| std::future::ready(Some(attempt)),
                |offer, bytes| async move {
                    assert_eq!(offer.version, "0.1.1");
                    assert_eq!(bytes, [1, 2, 3]);
                    assert!(safety.begin_send().is_none());
                    actions.borrow_mut().push("install");
                    Ok(())
                },
                || actions.borrow_mut().push("restart"),
            )
            .await;
        assert_eq!(*actions.borrow(), ["install", "restart"]);
        assert!(safety.begin_send().is_none());
    }
    #[tokio::test]
    async fn launch_manual_retry_and_channel_change_share_one_schedule() {
        let start = SystemTime::UNIX_EPOCH;
        let at = |seconds| start + Duration::from_secs(seconds);
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(FakeSource(Mutex::new(Err(()))), sender, start);
        assert!(!session.due(at(9), false));
        assert!(session.due(at(10), false));
        assert!(!session.refresh(MANUAL, || at(10)).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
        assert!(!session.due(at(129), true));
        assert!(session.due(at(130), true));
        assert!(!session.due(at(130), false));
        *session.source.0.lock().expect("fake") = Ok(None);
        assert!(session.refresh(MANUAL, || at(130)).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Idle));
        assert!(!session.due(at(86529), true));
        assert!(session.due(at(86530), true));
        session.change_channel(FakeSource(Mutex::new(Ok(None))), at(140));
        assert!(!session.due(at(149), false));
        assert!(session.due(at(150), false));
    }

    #[tokio::test]
    async fn shutdown_cancels_stalled_source_check() {
        struct Stalled;
        impl Source for Stalled {
            type Offer = FakeOffer;
            async fn check(&self) -> Result<Option<FakeOffer>, ()> {
                std::future::pending().await
            }
        }
        let (stop, mut stopped) = watch::channel(false);
        let (sender, mut state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(Stalled, sender, SystemTime::now());
        let shutdown = async {
            state.changed().await.expect("checking");
            assert!(matches!(*state.borrow(), UpdateSnapshot::Checking));
            stop.send(true).expect("worker");
        };
        let (result, ()) = tokio::join!(
            until_stopped(&mut stopped, session.refresh(AUTO, SystemTime::now)),
            shutdown
        );
        assert!(result.is_none());
        assert!(!session.ready());
    }

    #[tokio::test]
    async fn switching_channels_discards_verified_bytes_even_for_identical_offers() {
        let downloads = Arc::new(AtomicU32::new(0));
        let source = || {
            FakeSource(Mutex::new(Ok(Some(FakeOffer {
                version: "0.1.1".into(),
                signature_ok: true,
                oversized: false,
                downloads: downloads.clone(),
            }))))
        };
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(source(), sender, SystemTime::now());
        assert!(session.refresh(AUTO, SystemTime::now).await);
        assert!(session.ready());
        session.change_channel(source(), SystemTime::now());
        assert!(matches!(*state.borrow(), UpdateSnapshot::Idle));
        assert!(session.confirmed_package().await.is_none());
        assert!(session.refresh(MANUAL, SystemTime::now).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Available { .. }));
        assert_eq!(downloads.load(Ordering::SeqCst), 1);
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
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(
            FakeSource(Mutex::new(Ok(Some(offer.clone())))),
            sender,
            SystemTime::UNIX_EPOCH,
        );
        assert!(session.refresh(AUTO, SystemTime::now).await);
        session.disable();
        let mut later = offer;
        later.version = "0.1.2".into();
        *session.source.0.lock().expect("fake") = Ok(Some(later));
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        assert!(matches!(
            *state.borrow(),
            UpdateSnapshot::ChannelRecoveryRequired
        ));
        assert!(!session.ready());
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
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(
            FakeSource(Mutex::new(Ok(Some(offer.clone())))),
            sender,
            SystemTime::UNIX_EPOCH,
        );
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        assert_eq!(downloads.load(Ordering::SeqCst), 0);
        offer.version = "0.1.1".into();
        offer.oversized = true;
        *session.source.0.lock().expect("fake") = Ok(Some(offer));
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        assert!(!session.ready());
        assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
    }

    #[tokio::test]
    async fn check_failure_and_bad_signature_recover_without_installable_bytes() {
        let source = FakeSource(Mutex::new(Err(())));
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(source, sender, SystemTime::UNIX_EPOCH);
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        let downloads = Arc::new(AtomicU32::new(0));
        let mut offer = FakeOffer {
            version: "0.1.1".into(),
            signature_ok: false,
            oversized: false,
            downloads: downloads.clone(),
        };
        *session.source.0.lock().expect("fake") = Ok(Some(offer.clone()));
        assert!(!session.refresh(AUTO, SystemTime::now).await);
        assert!(!session.ready());
        assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
        offer.signature_ok = true;
        *session.source.0.lock().expect("fake") = Ok(Some(offer));
        assert!(session.refresh(AUTO, SystemTime::now).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Ready { .. }));
        assert_eq!(downloads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn changed_withdrawn_or_unavailable_metadata_aborts_before_installation() {
        let changed = FakeOffer {
            version: "0.1.2".into(),
            signature_ok: true,
            oversized: false,
            downloads: Arc::default(),
        };
        for fresh in [Ok(Some(changed)), Ok(None), Err(())] {
            let (mut session, state) = ready_session().await;
            let safety = RestartSafety::default();
            *session.source.0.lock().expect("fake") = fresh;
            session
                .restart(
                    &safety,
                    &mut watch::channel(false).1,
                    || SystemTime::UNIX_EPOCH,
                    |attempt| std::future::ready(Some(attempt)),
                    |_, _| async { panic!("unconfirmed offer") },
                    || panic!("restart"),
                )
                .await;
            assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
            assert!(session.due(SystemTime::UNIX_EPOCH + Duration::from_secs(120), true));
            assert!(safety.begin_send().is_some());
        }
    }

    #[tokio::test]
    async fn failed_check_discards_a_ready_package() {
        let downloads = Arc::new(AtomicU32::new(0));
        let offer = FakeOffer {
            version: "0.1.1".into(),
            signature_ok: true,
            oversized: false,
            downloads: downloads.clone(),
        };
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(
            FakeSource(Mutex::new(Ok(Some(offer)))),
            sender,
            SystemTime::UNIX_EPOCH,
        );
        assert!(session.refresh(AUTO, SystemTime::now).await);
        assert!(session.ready());
        *session.source.0.lock().expect("fake") = Err(());
        assert!(!session.refresh(MANUAL, SystemTime::now).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Failed));
        assert!(!session.ready());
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
        let (sender, state) = watch::channel(UpdateSnapshot::Idle);
        let mut session = Session::new(
            FakeSource(Mutex::new(Ok(Some(offer)))),
            sender,
            SystemTime::UNIX_EPOCH,
        );
        assert!(session.refresh(MANUAL, SystemTime::now).await);
        assert_eq!(downloads.load(Ordering::SeqCst), 0);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Available { .. }));
        assert!(session.refresh(Request::Download, SystemTime::now).await);
        assert!(session.refresh(AUTO, SystemTime::now).await);
        assert_eq!(
            downloads.load(Ordering::SeqCst),
            1,
            "reuse identical verified offer"
        );
        *session.source.0.lock().expect("fake") = Ok(Some(FakeOffer {
            version: "0.1.2".into(),
            signature_ok: true,
            oversized: false,
            downloads: downloads.clone(),
        }));
        assert!(session.refresh(Request::Download, SystemTime::now).await);
        assert!(
            matches!(&*state.borrow(), UpdateSnapshot::Available {version, ..} if version == "0.1.2")
        );
        assert_eq!(downloads.load(Ordering::SeqCst), 1);
        assert!(session.refresh(Request::Download, SystemTime::now).await);
        *session.source.0.lock().expect("fake") = Ok(None);
        assert!(session.refresh(Request::Download, SystemTime::now).await);
        assert!(matches!(*state.borrow(), UpdateSnapshot::Idle));
        assert!(!session.ready());
        assert!(session.confirmed_package().await.is_none());
    }
}
