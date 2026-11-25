use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::BACKFILL_BATCH;
use crate::store::AccountStore;

const PAUSE_BETWEEN_BATCHES: Duration = Duration::from_millis(25);

pub(crate) struct BackfillTask {
    stop: watch::Sender<bool>,
    handle: JoinHandle<()>,
}

impl BackfillTask {
    pub(crate) fn spawn(store: Arc<AccountStore>) -> Self {
        let (stop, stopped) = watch::channel(false);
        let handle = tokio::spawn(run(store, stopped));
        Self { stop, handle }
    }

    pub(crate) fn request_stop(&self) {
        let _ = self.stop.send(true);
    }

    pub(crate) async fn stop(self) {
        self.request_stop();
        let _ = self.handle.await;
    }

    pub(crate) async fn stop_by(mut self, deadline: Instant) {
        self.request_stop();
        if tokio::time::timeout_at(deadline, &mut self.handle)
            .await
            .is_err()
        {
            self.handle.abort();
        }
    }
}

async fn run(store: Arc<AccountStore>, mut stopped: watch::Receiver<bool>) {
    let mut cursor = None;
    let mut analyzed = 0_usize;
    loop {
        let step = tokio::select! {
            _ = stopped.changed() => return,
            step = store.backfill_signals(cursor, BACKFILL_BATCH) => step,
        };
        let Ok(progress) = step else {
            return;
        };
        analyzed += progress.analyzed;
        let Some(next) = progress.next else {
            break;
        };
        cursor = Some(next);
        tokio::select! {
            _ = stopped.changed() => return,
            _ = tokio::time::sleep(PAUSE_BETWEEN_BATCHES) => {}
        }
    }
    if analyzed > 0 {
        store.announce_signals();
    }
}
