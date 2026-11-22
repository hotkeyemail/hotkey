//! Remembers what the service said about each domain, and makes sure a burst of
//! requests for one domain (every message of a thread from one sender) asks once.
//!
//! State is in memory: a launch asks again, which is what the service's own cache
//! absorbs. Locks are held only to read or change a map, never across an await.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use tokio::sync::{Semaphore, watch};

use super::source::{Fetched, LogoSource};

/// A logo as the webview shows it: a `data:` URL, which the content security policy
/// already allows for images and which needs no file or custom protocol.
pub type Logo = Arc<str>;

/// How long each kind of answer is remembered, and the limits on work.
#[derive(Clone, Copy)]
pub struct Policy {
    pub logo_lifetime: Duration,
    pub no_logo_lifetime: Duration,
    /// A failure is remembered briefly so an offline machine does not retry once per
    /// message, but a returning connection is noticed soon.
    pub retry_after: Duration,
    /// The most domains remembered.
    pub capacity: usize,
    /// The most lookups running at once.
    pub concurrency: usize,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            logo_lifetime: Duration::from_secs(24 * 60 * 60),
            no_logo_lifetime: Duration::from_secs(6 * 60 * 60),
            retry_after: Duration::from_secs(5 * 60),
            capacity: 512,
            concurrency: 4,
        }
    }
}

struct Remembered {
    logo: Option<Logo>,
    expires: Instant,
}

pub struct SenderLogos {
    source: Arc<dyn LogoSource>,
    policy: Policy,
    remembered: Mutex<HashMap<String, Remembered>>,
    /// Lookups running now, by domain. A caller that finds one waits for its answer. A
    /// lookup is its own task, so it finishes and clears its entry even when every
    /// caller that wanted it has gone.
    in_flight: Mutex<HashMap<String, watch::Receiver<Option<Option<Logo>>>>>,
    permits: Arc<Semaphore>,
}

/// Clears a domain's in-flight entry when the lookup task ends, however it ends.
struct Finished<'a> {
    service: &'a SenderLogos,
    domain: &'a str,
}

impl Drop for Finished<'_> {
    fn drop(&mut self) {
        locked(&self.service.in_flight).remove(self.domain);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SenderLogos {
    pub fn new(source: Arc<dyn LogoSource>, policy: Policy) -> Self {
        Self {
            source,
            permits: Arc::new(Semaphore::new(policy.concurrency.max(1))),
            policy,
            remembered: Mutex::default(),
            in_flight: Mutex::default(),
        }
    }

    /// The logo for `domain`, or `None` when there is none, the service could not be
    /// reached, or the lookup was abandoned. Never fails: a missing logo is a monogram.
    pub async fn logo(self: &Arc<Self>, domain: &str) -> Option<Logo> {
        if let Some(answer) = self.recall(domain) {
            return answer;
        }
        let mut answer = {
            let mut in_flight = locked(&self.in_flight);
            if let Some(running) = in_flight.get(domain) {
                running.clone()
            } else {
                let (sender, receiver) = watch::channel(None);
                in_flight.insert(domain.to_owned(), receiver.clone());
                let service = Arc::clone(self);
                let domain = domain.to_owned();
                tokio::spawn(async move {
                    let _finished = Finished {
                        service: &service,
                        domain: &domain,
                    };
                    let logo = service.look_up(&domain).await;
                    sender.send_replace(Some(logo));
                });
                receiver
            }
        };
        // A task that ended without answering (it panicked) shows no logo.
        match answer.wait_for(Option::is_some).await {
            Ok(answer) => answer.clone().flatten(),
            Err(_) => None,
        }
    }

    fn recall(&self, domain: &str) -> Option<Option<Logo>> {
        let mut remembered = locked(&self.remembered);
        match remembered.get(domain) {
            Some(entry) if entry.expires > Instant::now() => Some(entry.logo.clone()),
            Some(_) => {
                remembered.remove(domain);
                None
            }
            None => None,
        }
    }

    async fn look_up(&self, domain: &str) -> Option<Logo> {
        let (logo, lifetime) = match self.fetch(domain).await {
            Fetched::Logo(png) => {
                let url = format!("data:image/png;base64,{}", STANDARD.encode(png));
                (Some(Logo::from(url)), self.policy.logo_lifetime)
            }
            Fetched::NoLogo => (None, self.policy.no_logo_lifetime),
            Fetched::Unavailable => (None, self.policy.retry_after),
        };
        self.remember(domain, logo.clone(), lifetime);
        logo
    }

    async fn fetch(&self, domain: &str) -> Fetched {
        // The semaphore is never closed, so a refusal cannot happen; treat it as a
        // failed lookup anyway.
        let Ok(permit) = Arc::clone(&self.permits).acquire_owned().await else {
            return Fetched::Unavailable;
        };
        let source = Arc::clone(&self.source);
        let domain = domain.to_owned();
        // The permit travels with the blocking call, which keeps running when its
        // task is stopped, so the limit covers work that is actually running.
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            source.fetch(&domain)
        })
        .await
        .unwrap_or(Fetched::Unavailable)
    }

    fn remember(&self, domain: &str, logo: Option<Logo>, lifetime: Duration) {
        let now = Instant::now();
        let mut remembered = locked(&self.remembered);
        if remembered.len() >= self.policy.capacity && !remembered.contains_key(domain) {
            remembered.retain(|_, entry| entry.expires > now);
        }
        if remembered.len() >= self.policy.capacity && !remembered.contains_key(domain) {
            let soonest = remembered
                .iter()
                .min_by_key(|(_, entry)| entry.expires)
                .map(|(domain, _)| domain.clone());
            if let Some(soonest) = soonest {
                remembered.remove(&soonest);
            }
        }
        remembered.insert(
            domain.to_owned(),
            Remembered {
                logo,
                expires: now + lifetime,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    /// Counts lookups and answers from a script, one answer per lookup.
    struct Scripted {
        answers: Mutex<Vec<Fetched>>,
        lookups: AtomicUsize,
        active: AtomicUsize,
        peak: AtomicUsize,
        delay: Duration,
    }

    impl Scripted {
        fn new(mut answers: Vec<Fetched>, delay: Duration) -> Arc<Self> {
            answers.reverse();
            Arc::new(Self {
                answers: Mutex::new(answers),
                lookups: AtomicUsize::new(0),
                active: AtomicUsize::new(0),
                peak: AtomicUsize::new(0),
                delay,
            })
        }

        fn lookups(&self) -> usize {
            self.lookups.load(Ordering::SeqCst)
        }

        fn peak(&self) -> usize {
            self.peak.load(Ordering::SeqCst)
        }
    }

    impl LogoSource for Scripted {
        fn fetch(&self, _domain: &str) -> Fetched {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(active, Ordering::SeqCst);
            thread::sleep(self.delay);
            self.active.fetch_sub(1, Ordering::SeqCst);
            locked(&self.answers).pop().unwrap_or(Fetched::Unavailable)
        }
    }

    fn service(source: &Arc<Scripted>, policy: Policy) -> Arc<SenderLogos> {
        let source: Arc<dyn LogoSource> = Arc::clone(source) as Arc<dyn LogoSource>;
        Arc::new(SenderLogos::new(source, policy))
    }

    #[tokio::test]
    async fn a_logo_is_a_png_data_url_and_is_remembered() {
        let source = Scripted::new(vec![Fetched::Logo(b"\x89PNG".to_vec())], Duration::ZERO);
        let logos = service(&source, Policy::default());
        let first = logos.logo("example.com").await.expect("a logo");
        assert_eq!(&*first, "data:image/png;base64,iVBORw==");
        assert_eq!(logos.logo("example.com").await, Some(first));
        assert_eq!(source.lookups(), 1, "the second ask is remembered");
    }

    #[tokio::test]
    async fn a_burst_for_one_domain_asks_once_and_every_caller_gets_the_answer() {
        let source = Scripted::new(
            vec![Fetched::Logo(b"\x89PNG".to_vec())],
            Duration::from_millis(100),
        );
        let logos = service(&source, Policy::default());
        let answers = futures_all((0..8).map(|_| {
            let logos = Arc::clone(&logos);
            tokio::spawn(async move { logos.logo("example.com").await })
        }))
        .await;
        assert_eq!(source.lookups(), 1);
        assert!(answers.iter().all(Option::is_some));
        assert!(
            locked(&logos.in_flight).is_empty(),
            "nothing is left in flight"
        );
    }

    async fn futures_all(
        tasks: impl Iterator<Item = tokio::task::JoinHandle<Option<Logo>>>,
    ) -> Vec<Option<Logo>> {
        let mut answers = Vec::new();
        for task in tasks.collect::<Vec<_>>() {
            answers.push(task.await.expect("task"));
        }
        answers
    }

    #[tokio::test]
    async fn a_missing_logo_and_a_failure_are_remembered_for_different_times() {
        let source = Scripted::new(
            vec![
                Fetched::NoLogo,
                Fetched::Unavailable,
                Fetched::Logo(b"\x89PNG".to_vec()),
            ],
            Duration::ZERO,
        );
        let policy = Policy {
            no_logo_lifetime: Duration::from_secs(60),
            retry_after: Duration::from_millis(30),
            ..Policy::default()
        };
        let logos = service(&source, policy);
        assert_eq!(logos.logo("none.example").await, None);
        assert_eq!(logos.logo("none.example").await, None);
        assert_eq!(source.lookups(), 1, "no logo stays known");

        assert_eq!(logos.logo("down.example").await, None);
        assert_eq!(logos.logo("down.example").await, None);
        assert_eq!(source.lookups(), 2, "a failure is held back briefly");
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(
            logos.logo("down.example").await.is_some(),
            "then asked again"
        );
        assert_eq!(source.lookups(), 3);
    }

    #[tokio::test]
    async fn the_memory_is_bounded_and_drops_what_expires_first() {
        let source = Scripted::new(
            vec![Fetched::NoLogo, Fetched::Unavailable, Fetched::NoLogo],
            Duration::ZERO,
        );
        let policy = Policy {
            capacity: 2,
            ..Policy::default()
        };
        let logos = service(&source, policy);
        // The failure expires first (5 minutes against 6 hours).
        logos.logo("a.example").await;
        logos.logo("b.example").await;
        logos.logo("c.example").await;
        let remembered = locked(&logos.remembered);
        assert_eq!(remembered.len(), 2);
        assert!(!remembered.contains_key("b.example"));
    }

    #[tokio::test]
    async fn an_abandoned_lookup_finishes_and_serves_the_next_caller() {
        let source = Scripted::new(
            vec![Fetched::Logo(b"\x89PNG".to_vec())],
            Duration::from_millis(80),
        );
        let logos = service(&source, Policy::default());
        let abandoned = {
            let logos = Arc::clone(&logos);
            tokio::spawn(async move { logos.logo("example.com").await })
        };
        tokio::time::sleep(Duration::from_millis(10)).await;
        abandoned.abort();
        assert!(logos.logo("example.com").await.is_some());
        assert_eq!(
            source.lookups(),
            1,
            "the next caller shared the running lookup"
        );
    }

    #[tokio::test]
    async fn abandoned_lookups_for_many_domains_leave_nothing_behind() {
        let source = Scripted::new(Vec::new(), Duration::from_millis(30));
        let logos = service(&source, Policy::default());
        for index in 0..6 {
            let logos = Arc::clone(&logos);
            let domain = format!("d{index}.example");
            let waiter = tokio::spawn(async move { logos.logo(&domain).await });
            tokio::time::sleep(Duration::from_millis(5)).await;
            waiter.abort();
        }
        for _ in 0..100 {
            if locked(&logos.in_flight).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            locked(&logos.in_flight).is_empty(),
            "no entry outlives its lookup"
        );
        assert_eq!(
            source.lookups(),
            6,
            "each abandoned lookup still finished once"
        );
    }

    #[tokio::test]
    async fn a_cancelled_caller_does_not_free_its_place_among_the_running_lookups() {
        let source = Scripted::new(Vec::new(), Duration::from_millis(60));
        let policy = Policy {
            concurrency: 1,
            ..Policy::default()
        };
        let logos = service(&source, policy);
        let first = {
            let logos = Arc::clone(&logos);
            tokio::spawn(async move { logos.logo("a.example").await })
        };
        tokio::time::sleep(Duration::from_millis(15)).await;
        first.abort();
        logos.logo("b.example").await;
        assert_eq!(source.lookups(), 2);
        assert_eq!(source.peak(), 1, "never two fetches at once");
    }
}
