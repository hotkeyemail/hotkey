//! Opt-in, read-only quota observation. No engine, mail database or provider writes.
use super::*;
use hotkey_engine::provider::{MailProvider, ProviderError as MailError};
use tokio::{
    task::JoinSet,
    time::{Instant, MissedTickBehavior},
};

const PROBE_DURATION: Duration = Duration::from_secs(240);
const REQUEST_INTERVAL: Duration = Duration::from_millis(100);
const MAX_REQUESTS: u32 = 2_400;
const MAX_IN_FLIGHT: usize = 4;

#[tokio::test]
#[ignore = "opens Google sign-in; read-only quota observation, keep other Hotkey instances closed"]
async fn live_google_quota_observation() -> TestResult {
    let google = GoogleProvider::from_environment()
        .ok_or("set HOTKEY_GOOGLE_CLIENT_ID and HOTKEY_GOOGLE_CLIENT_SECRET")?;
    println!("Sign in with your development Google account in the newly opened browser page…");
    let authorized = google
        .authorize(AuthorizationRequest { login_hint: None })
        .await?;
    let store = Arc::new(MemoryStore::default());
    let account = AccountId(1);
    store.write(account, &authorized.credentials)?;
    let provider = google
        .mail_provider(account, Credentials::new(store))
        .ok_or("mail adapter unavailable")?;
    let scope = provider
        .scopes()
        .await?
        .into_iter()
        .next()
        .ok_or("no mail scope")?;
    let reference = provider
        .list(&scope, None, 1)
        .await?
        .references
        .into_iter()
        .next()
        .ok_or("quota observation needs one existing message")?;

    println!("Connected. Cooling down for 61 seconds before the bounded read-only probe.");
    tokio::time::sleep(Duration::from_secs(61)).await;
    observe(provider, scope, reference).await
}

async fn observe(provider: Arc<dyn MailProvider>, scope: String, reference: String) -> TestResult {
    let initial = provider.request_metrics();
    let started = Instant::now();
    let deadline = started + PROBE_DURATION;
    let mut requests = tokio::time::interval(REQUEST_INTERVAL);
    requests.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut reports = tokio::time::interval(Duration::from_secs(15));
    reports.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut in_flight: JoinSet<Result<(), MailError>> = JoinSet::new();
    let mut issued = 0_u32;
    let mut successful_by_minute = [0_u32; 4];
    let mut read_failed = false;

    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => break,
            _ = reports.tick() => {
                let metrics = provider.request_metrics();
                println!("probe_elapsed_s={} issued={} successful_by_minute={:?} units={} rate_limit_responses={}",
                    started.elapsed().as_secs(), issued, successful_by_minute,
                    metrics.quota_units.saturating_sub(initial.quota_units),
                    metrics.throttled.saturating_sub(initial.throttled));
            }
            result = in_flight.join_next(), if !in_flight.is_empty() => {
                let result = result.ok_or("missing probe task")?.map_err(|_| "probe task failed")?;
                if result.is_err() {
                    read_failed = true;
                    break;
                }
                let minute = usize::try_from(started.elapsed().as_secs() / 60).unwrap_or(usize::MAX);
                if let Some(successful) = successful_by_minute.get_mut(minute) { *successful += 1; }
            }
            _ = requests.tick(), if in_flight.len() < MAX_IN_FLIGHT && issued < MAX_REQUESTS => {
                issued += 1;
                let provider = Arc::clone(&provider);
                let scope = scope.clone();
                let reference = reference.clone();
                in_flight.spawn(async move {
                    let states = provider.states(&scope, &[reference]).await?;
                    if states.is_empty() { return Err(MailError::MessageMissing); }
                    Ok(())
                });
            }
        }
    }
    // Finish every issued read before taking the final metrics. No retries and
    // no detached request tasks; Gmail's existing 30-second HTTP timeout bounds drain.
    while let Some(result) = in_flight.join_next().await {
        let result = result.map_err(|_| "probe task failed")?;
        read_failed |= result.is_err();
    }
    let metrics = provider.request_metrics();
    let throttled = metrics.throttled.saturating_sub(initial.throttled);
    println!(
        "quota_observation elapsed_s={} issued={} successful_by_minute={:?} requests={} estimated_units={} rate_limit_responses={} latency_p50_upper_ms={} latency_p95_upper_ms={}",
        started.elapsed().as_secs(),
        issued,
        successful_by_minute,
        metrics.requests.saturating_sub(initial.requests),
        metrics.quota_units.saturating_sub(initial.quota_units),
        throttled,
        metrics.latency_p50_ms,
        metrics.latency_p95_ms
    );
    if read_failed && throttled == 0 {
        return Err("quota observation interrupted by a non-rate-limit read failure; result is inconclusive".into());
    }
    Ok(())
}
