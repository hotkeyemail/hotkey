//! The lookup pipeline: cache, single flight, BIMI, site icon, normalization.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{OnceCell, Semaphore};
use url::Url;

use crate::bimi::{self, Bimi};
use crate::cache::{AnswerCache, CachePolicy, Entry, Read};
use crate::clock::Clock;
use crate::dmarc::{self, Dmarc};
use crate::dns::{DnsError, TxtResolver};
use crate::domain::Domain;
use crate::fetch::{BodyLimit, FetchError, Fetcher};
use crate::metrics::{CacheResult, Failure, Gauges, Metrics, Source};
use crate::raster::{self, RasterError};
use crate::{site, svg};

const MAX_CONCURRENT_RENDERS: usize = 2;
const MAX_LOOKUPS_PER_REGISTRABLE_DOMAIN: usize = 8;

/// Limits on one lookup's upstream work.
#[derive(Clone, Copy, Debug)]
pub struct LookupConfig {
    /// Lookups allowed to run upstream at once; more are refused, not queued.
    pub max_concurrent: usize,
    /// Time allowed for one lookup end to end.
    pub max_lookup_time: Duration,
    /// Cap on a BIMI logo.
    pub bimi_max_bytes: usize,
    /// Cap on a page read for icon links.
    pub page_max_bytes: usize,
    /// Cap on an icon image.
    pub image_max_bytes: usize,
}

impl Default for LookupConfig {
    fn default() -> Self {
        Self {
            max_concurrent: 32,
            max_lookup_time: Duration::from_secs(20),
            bimi_max_bytes: 32 * 1024,
            page_max_bytes: 256 * 1024,
            image_max_bytes: 1024 * 1024,
        }
    }
}

/// What a lookup concluded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnswerKind {
    /// A 128x128 PNG.
    Icon {
        /// The image bytes.
        png: Arc<[u8]>,
        /// The domain the icon was found for.
        resolved: Domain,
        /// Which source produced it.
        source: Source,
        /// How long a client may cache it.
        max_age: Duration,
    },
    /// No icon; the client keeps its monogram.
    Miss {
        /// How long a client may cache the miss.
        max_age: Duration,
    },
    /// A transient failure or overload; clients should not cache it.
    Unavailable,
}

/// A lookup result and how the cache served it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Answer {
    /// The conclusion.
    pub kind: AnswerKind,
    /// What the answer cache did, when it was consulted.
    pub cache: Option<CacheResult>,
}

#[derive(Clone)]
enum Resolution {
    Cached(Answer),
    Icon {
        png: Arc<[u8]>,
        resolved: Domain,
        source: Source,
        fresh_until: Option<Duration>,
    },
    Miss {
        fresh_until: Duration,
    },
    Transient,
    Overloaded,
}

#[derive(Clone)]
enum Step {
    Found(Arc<[u8]>),
    Nothing,
    Transient,
}

#[derive(Clone)]
struct SiteResult {
    step: Step,
    fresh_until: Duration,
}

type Flights<T = Resolution> = Mutex<HashMap<Domain, Arc<OnceCell<T>>>>;

/// Removes a lookup's flight entry when the caller finishes or is cancelled.
struct FlightGuard<'a, T> {
    flights: &'a Flights<T>,
    domain: &'a Domain,
    cell: Arc<OnceCell<T>>,
}

impl<T> Drop for FlightGuard<'_, T> {
    fn drop(&mut self) {
        let mut flights = self.flights.lock().unwrap_or_else(PoisonError::into_inner);
        if flights
            .get(self.domain)
            .is_some_and(|cell| Arc::ptr_eq(cell, &self.cell) && Arc::strong_count(cell) == 2)
        {
            flights.remove(self.domain);
        }
    }
}

type ActiveLookups = Mutex<HashMap<Domain, usize>>;

struct DomainSlot<'a> {
    active: &'a ActiveLookups,
    org: Domain,
}

impl<'a> DomainSlot<'a> {
    fn claim(active: &'a ActiveLookups, org: Domain) -> Option<Self> {
        let mut counts = active.lock().unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry(org.clone()).or_default();
        if *count >= MAX_LOOKUPS_PER_REGISTRABLE_DOMAIN {
            return None;
        }
        *count += 1;
        Some(Self { active, org })
    }
}

impl Drop for DomainSlot<'_> {
    fn drop(&mut self) {
        let mut counts = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = counts.get_mut(&self.org) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.org);
            }
        }
    }
}

/// Turns domains into icons over the DNS, fetch and clock seams.
pub struct Service<D, F, C> {
    dns: D,
    fetcher: F,
    clock: C,
    cache: AnswerCache,
    /// Site-icon results by registrable domain, shared by all its subdomains.
    site_cache: AnswerCache,
    flights: Flights,
    site_flights: Flights<SiteResult>,
    render_permits: Arc<Semaphore>,
    permits: Arc<Semaphore>,
    active_lookups: ActiveLookups,
    metrics: Arc<Metrics>,
    config: LookupConfig,
}

async fn blocking<T: Send + 'static>(
    permits: &Arc<Semaphore>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let permit = Arc::clone(permits).acquire_owned().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .ok()
}

impl<D: TxtResolver, F: Fetcher, C: Clock> Service<D, F, C> {
    /// Builds a service over the given providers.
    pub fn new(
        dns: D,
        fetcher: F,
        clock: C,
        policy: CachePolicy,
        config: LookupConfig,
        metrics: Arc<Metrics>,
    ) -> Self {
        Self {
            dns,
            fetcher,
            clock,
            cache: AnswerCache::new(policy),
            site_cache: AnswerCache::new(policy),
            flights: Mutex::new(HashMap::new()),
            site_flights: Mutex::new(HashMap::new()),
            render_permits: Arc::new(Semaphore::new(
                config.max_concurrent.clamp(1, MAX_CONCURRENT_RENDERS),
            )),
            permits: Arc::new(Semaphore::new(config.max_concurrent.max(1))),
            active_lookups: Mutex::new(HashMap::new()),
            metrics,
            config,
        }
    }

    /// The shared metrics.
    #[must_use]
    pub fn metrics(&self) -> &Arc<Metrics> {
        &self.metrics
    }

    /// The service's clock.
    pub fn clock(&self) -> &C {
        &self.clock
    }

    /// Cache and flight sizes for the operator's gauges.
    pub fn gauges(&self, clients_tracked: usize) -> Gauges {
        let (answers, sites) = (self.cache.size(), self.site_cache.size());
        Gauges {
            cache_entries: answers.entries + sites.entries,
            cache_bytes: answers.bytes + sites.bytes,
            lookups_in_flight: self
                .flights
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
            clients_tracked,
        }
    }

    /// Finds the icon for `domain`, from the cache or upstream.
    pub async fn lookup(&self, domain: &Domain) -> Answer {
        let policy = *self.cache.policy();
        if domain.is_mailbox_provider() {
            return Answer {
                kind: AnswerKind::Miss {
                    max_age: policy.miss_ttl,
                },
                cache: None,
            };
        }
        let stale = match self.cache.get(domain, self.clock.now()) {
            Read::Fresh { entry, remaining } => {
                return Self::from_entry(entry, remaining, CacheResult::Hit);
            }
            Read::Stale(entry, cutoff) => Some((entry, cutoff)),
            Read::Absent => None,
        };
        let (resolution, _flight_guard) = self.resolve_shared(domain).await;
        self.finish_lookup(domain, stale, resolution)
    }

    fn finish_lookup(
        &self,
        domain: &Domain,
        stale: Option<(Entry, Duration)>,
        resolution: Resolution,
    ) -> Answer {
        let policy = *self.cache.policy();
        let now = self.clock.now();
        match resolution {
            Resolution::Cached(answer) => answer,
            Resolution::Icon {
                png,
                resolved,
                source,
                fresh_until,
            } => {
                let entry = Entry::Icon {
                    png: Arc::clone(&png),
                    resolved: resolved.clone(),
                    source,
                };
                let ttl =
                    fresh_until.map_or(policy.hit_ttl, |deadline| deadline.saturating_sub(now));
                self.cache.put_for(domain, entry, now, ttl);
                Answer {
                    kind: AnswerKind::Icon {
                        png,
                        resolved,
                        source,
                        max_age: ttl,
                    },
                    cache: Some(CacheResult::Miss),
                }
            }
            Resolution::Miss { fresh_until } => {
                let ttl = fresh_until.saturating_sub(now).min(policy.miss_ttl);
                self.cache.put_for(domain, Entry::Miss, now, ttl);
                Answer {
                    kind: AnswerKind::Miss { max_age: ttl },
                    cache: Some(CacheResult::Miss),
                }
            }
            Resolution::Transient | Resolution::Overloaded => {
                if let Some((
                    Entry::Icon {
                        png,
                        resolved,
                        source,
                    },
                    cutoff,
                )) = stale
                    && now < cutoff
                {
                    // Serve the stale icon, and do not retry upstream for a while.
                    self.cache.extend_fresh(domain, now, policy.transient_ttl);
                    return Answer {
                        kind: AnswerKind::Icon {
                            png,
                            resolved,
                            source,
                            max_age: policy.transient_ttl.min(cutoff - now),
                        },
                        cache: Some(CacheResult::Stale),
                    };
                }
                if matches!(resolution, Resolution::Transient) {
                    self.cache.put(domain, Entry::Transient, now);
                }
                Answer {
                    kind: AnswerKind::Unavailable,
                    cache: Some(CacheResult::Miss),
                }
            }
        }
    }

    fn from_entry(entry: Entry, remaining: Duration, cache: CacheResult) -> Answer {
        let kind = match entry {
            Entry::Icon {
                png,
                resolved,
                source,
            } => AnswerKind::Icon {
                png,
                resolved,
                source,
                max_age: remaining,
            },
            Entry::Miss => AnswerKind::Miss { max_age: remaining },
            Entry::Transient => AnswerKind::Unavailable,
        };
        Answer {
            kind,
            cache: Some(cache),
        }
    }

    async fn resolve_shared<'a>(
        &'a self,
        domain: &'a Domain,
    ) -> (Resolution, FlightGuard<'a, Resolution>) {
        let cell = {
            let mut flights = self.flights.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(flights.entry(domain.clone()).or_default())
        };
        let guard = FlightGuard {
            flights: &self.flights,
            domain,
            cell,
        };
        let resolution = guard
            .cell
            .get_or_init(|| async {
                if let Read::Fresh { entry, remaining } = self.cache.get(domain, self.clock.now()) {
                    return Resolution::Cached(Self::from_entry(
                        entry,
                        remaining,
                        CacheResult::Hit,
                    ));
                }
                self.resolve(domain).await
            })
            .await
            .clone();
        (resolution, guard)
    }

    async fn resolve(&self, domain: &Domain) -> Resolution {
        let Some(_slot) = DomainSlot::claim(&self.active_lookups, domain.registrable()) else {
            self.fail(Failure::Overload);
            return Resolution::Overloaded;
        };
        let Ok(_permit) = Arc::clone(&self.permits).try_acquire_owned() else {
            self.fail(Failure::Overload);
            return Resolution::Overloaded;
        };
        if let Ok(resolution) =
            tokio::time::timeout(self.config.max_lookup_time, self.pipeline(domain)).await
        {
            resolution
        } else {
            self.fail(Failure::Deadline);
            Resolution::Transient
        }
    }

    fn fail(&self, failure: Failure) {
        self.metrics.record_failure(self.clock.now(), failure);
    }

    async fn pipeline(&self, domain: &Domain) -> Resolution {
        let org = domain.registrable();
        let mut names = vec![domain.clone()];
        if org != *domain {
            names.push(org.clone());
        }
        let mut transient = false;
        for name in &names {
            match self.bimi(name, &org).await {
                Step::Found(png) => {
                    return Resolution::Icon {
                        png,
                        resolved: name.clone(),
                        source: Source::Bimi,
                        fresh_until: None,
                    };
                }
                Step::Transient => transient = true,
                Step::Nothing => {}
            }
        }
        // A site icon needs the same enforcing DMARC policy as a BIMI logo, so a logo is
        // only returned for a domain that blocks spoofed mail.
        match self.dmarc_enforced(domain, &org).await {
            Ok(true) => {}
            Ok(false) => {
                let now = self.clock.now();
                return Resolution::Miss {
                    fresh_until: now + self.site_cache.policy().miss_ttl,
                };
            }
            Err(()) => return Resolution::Transient,
        }
        let site = self.site(&org).await;
        match site.step {
            Step::Found(png) => Resolution::Icon {
                png,
                resolved: org,
                source: Source::Site,
                fresh_until: Some(site.fresh_until),
            },
            Step::Transient => Resolution::Transient,
            Step::Nothing if transient => Resolution::Transient,
            Step::Nothing => Resolution::Miss {
                fresh_until: site.fresh_until,
            },
        }
    }

    async fn txt(&self, name: &str) -> Result<Option<Vec<String>>, ()> {
        match self.dns.txt(name).await {
            Ok(records) => Ok(Some(records)),
            Err(DnsError::NotFound) => Ok(None),
            Err(DnsError::Transient) => {
                self.fail(Failure::Dns);
                Err(())
            }
        }
    }

    /// Whether `name` publishes an enforcing DMARC policy, falling back to the
    /// organizational domain as DMARC specifies.
    async fn dmarc_enforced(&self, name: &Domain, org: &Domain) -> Result<bool, ()> {
        let own = match self.txt(&format!("_dmarc.{name}")).await? {
            Some(records) => dmarc::policy(&records, false),
            None => Dmarc::Absent,
        };
        if own != Dmarc::Absent || name == org {
            return Ok(own == Dmarc::Enforcing);
        }
        let parent = match self.txt(&format!("_dmarc.{org}")).await? {
            Some(records) => dmarc::policy(&records, true),
            None => Dmarc::Absent,
        };
        Ok(parent == Dmarc::Enforcing)
    }

    async fn bimi(&self, name: &Domain, org: &Domain) -> Step {
        match self.dmarc_enforced(name, org).await {
            Ok(true) => {}
            Ok(false) => return Step::Nothing,
            Err(()) => return Step::Transient,
        }
        let records = match self.txt(&format!("default._bimi.{name}")).await {
            Ok(Some(records)) => records,
            Ok(None) => return Step::Nothing,
            Err(()) => return Step::Transient,
        };
        let Bimi::Logo(location) = bimi::parse(&records) else {
            return Step::Nothing;
        };
        let body = match self
            .fetcher
            .get(&location, BodyLimit::Reject(self.config.bimi_max_bytes))
            .await
        {
            Ok(fetched) => fetched.body,
            Err(error) => return self.fetch_failed(error),
        };
        let rendered = blocking(&self.render_permits, move || {
            svg::rasterize(&body)
                .ok()
                .and_then(|image| raster::compose_tile(&image))
                .and_then(|tile| raster::encode_png(&tile).ok())
        })
        .await
        .flatten();
        match rendered {
            Some(png) => Step::Found(Arc::from(png)),
            None => {
                self.fail(Failure::Decode);
                Step::Nothing
            }
        }
    }

    /// Records and classifies a failed fetch.
    fn fetch_failed(&self, error: FetchError) -> Step {
        match error {
            FetchError::Transient => {
                self.fail(Failure::Upstream);
                Step::Transient
            }
            FetchError::Blocked => {
                self.fail(Failure::Blocked);
                Step::Nothing
            }
            FetchError::TooLarge | FetchError::Invalid => {
                self.fail(Failure::Decode);
                Step::Nothing
            }
            FetchError::NotFound => Step::Nothing,
        }
    }

    /// The site-icon step, remembered per registrable domain so that the many
    /// subdomains a sender uses cost one page fetch, not one each.
    async fn site(&self, org: &Domain) -> SiteResult {
        let cell = {
            let mut flights = self
                .site_flights
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            Arc::clone(flights.entry(org.clone()).or_default())
        };
        let guard = FlightGuard {
            flights: &self.site_flights,
            domain: org,
            cell,
        };
        guard
            .cell
            .get_or_init(|| self.site_cached(org))
            .await
            .clone()
    }

    async fn site_cached(&self, org: &Domain) -> SiteResult {
        let now = self.clock.now();
        if let Read::Fresh { entry, remaining } = self.site_cache.get(org, now) {
            let step = match entry {
                Entry::Icon { png, .. } => Step::Found(png),
                Entry::Miss => Step::Nothing,
                Entry::Transient => Step::Transient,
            };
            return SiteResult {
                step,
                fresh_until: now + remaining,
            };
        }
        let step = self.site_uncached(org).await;
        let now = self.clock.now();
        match &step {
            Step::Found(png) => self.site_cache.put(
                org,
                Entry::Icon {
                    png: Arc::clone(png),
                    resolved: org.clone(),
                    source: Source::Site,
                },
                now,
            ),
            Step::Nothing => self.site_cache.put(org, Entry::Miss, now),
            Step::Transient => self.site_cache.put(org, Entry::Transient, now),
        }
        let policy = self.site_cache.policy();
        let ttl = match step {
            Step::Found(_) => policy.hit_ttl,
            Step::Nothing => policy.miss_ttl,
            Step::Transient => policy.transient_ttl,
        };
        SiteResult {
            step,
            fresh_until: now + ttl,
        }
    }

    async fn site_uncached(&self, org: &Domain) -> Step {
        let (Ok(secure), Ok(plain)) = (
            Url::parse(&format!("https://{org}/")),
            Url::parse(&format!("http://{org}/")),
        ) else {
            return Step::Nothing;
        };
        let page_cap = BodyLimit::Truncate(self.config.page_max_bytes);
        let mut transient = false;
        let page = match self.fetcher.get(&secure, page_cap).await {
            Ok(page) => Some(page),
            Err(FetchError::Blocked) => return self.fetch_failed(FetchError::Blocked),
            Err(FetchError::NotFound | FetchError::TooLarge) => None,
            Err(secure_error) => {
                transient = secure_error == FetchError::Transient;
                match self.fetcher.get(&plain, page_cap).await {
                    Ok(page) => Some(page),
                    Err(FetchError::Transient) => return self.fetch_failed(FetchError::Transient),
                    Err(_) => None,
                }
            }
        };
        let (html, page_url) = match page {
            Some(page) => (page.body, page.url),
            None => (Vec::new(), secure),
        };
        let Some(candidates) = blocking(&self.render_permits, move || {
            site::candidates(&html, &page_url)
        })
        .await
        else {
            self.fail(Failure::Decode);
            return Step::Nothing;
        };
        for candidate in candidates {
            let body = match self
                .fetcher
                .get(&candidate, BodyLimit::Reject(self.config.image_max_bytes))
                .await
            {
                Ok(fetched) => fetched.body,
                Err(error) => {
                    transient |= matches!(self.fetch_failed(error), Step::Transient);
                    continue;
                }
            };
            match blocking(&self.render_permits, move || {
                raster::normalize_site_icon(&body)
            })
            .await
            {
                Some(Ok(png)) => return Step::Found(Arc::from(png)),
                Some(Err(RasterError::TooSmall)) => self.fail(Failure::BelowFloor),
                Some(Err(_)) | None => self.fail(Failure::Decode),
            }
        }
        if transient {
            Step::Transient
        } else {
            Step::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use image::{Rgba, RgbaImage};
    use tokio::sync::Notify;

    use super::{Answer, AnswerKind, LookupConfig, Service};
    use crate::cache::CachePolicy;
    use crate::clock::{Clock, ManualClock};
    use crate::dns::DnsError;
    use crate::domain::Domain;
    use crate::fetch::FetchError;
    use crate::metrics::{CacheResult, Metrics, Source};
    use crate::raster::encode_png;
    use crate::testing::{FakeDns, FakeFetcher};

    const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps" viewBox="0 0 100 100"><title>Logo</title><rect x="10" y="10" width="80" height="80" fill="#336699"/></svg>"##;

    type Harness = Service<Arc<FakeDns>, Arc<FakeFetcher>, Arc<ManualClock>>;

    struct Rig {
        service: Arc<Harness>,
        dns: Arc<FakeDns>,
        fetcher: Arc<FakeFetcher>,
        clock: Arc<ManualClock>,
        policy: CachePolicy,
    }

    fn rig_with(dns: FakeDns, fetcher: FakeFetcher, config: LookupConfig) -> Rig {
        let (dns, fetcher, clock) = (
            Arc::new(dns),
            Arc::new(fetcher),
            Arc::new(ManualClock::new()),
        );
        let policy = CachePolicy::default();
        let service = Service::new(
            Arc::clone(&dns),
            Arc::clone(&fetcher),
            Arc::clone(&clock),
            policy,
            config,
            Arc::new(Metrics::new()),
        );
        Rig {
            service: Arc::new(service),
            dns,
            fetcher,
            clock,
            policy,
        }
    }

    fn rig(dns: FakeDns, fetcher: FakeFetcher) -> Rig {
        rig_with(dns, fetcher, LookupConfig::default())
    }

    fn domain(name: &str) -> Domain {
        Domain::parse(name).expect("synthetic domain")
    }

    fn png(side: u32) -> Vec<u8> {
        encode_png(&RgbaImage::from_pixel(side, side, Rgba([30, 120, 60, 255])))
            .expect("synthetic png")
    }

    fn bimi_dns(name: &str) -> FakeDns {
        FakeDns::new()
            .with_txt(&format!("_dmarc.{name}"), &["v=DMARC1; p=reject"])
            .with_txt(
                &format!("default._bimi.{name}"),
                &["v=BIMI1; l=https://assets.example.net/logo.svg"],
            )
    }

    /// DNS where the domains the site-icon tests use publish an enforcing policy.
    fn site_dns() -> FakeDns {
        FakeDns::new().with_enforcing_dmarc(&[
            "brand.com",
            "one.com",
            "two.com",
            "slow.com",
            "nowhere.com",
            "flaky.com",
        ])
    }

    fn icon(answer: &Answer) -> (&Domain, Source) {
        match &answer.kind {
            AnswerKind::Icon {
                resolved, source, ..
            } => (resolved, *source),
            other => panic!("expected an icon, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn serves_a_bimi_logo_when_dmarc_enforces() {
        let rig = rig(
            bimi_dns("brand.com"),
            FakeFetcher::new().with_body("https://assets.example.net/logo.svg", LOGO.as_bytes()),
        );
        let answer = rig.service.lookup(&domain("brand.com")).await;
        let (resolved, source) = icon(&answer);
        assert_eq!((resolved.as_str(), source), ("brand.com", Source::Bimi));
        let AnswerKind::Icon { png, max_age, .. } = &answer.kind else {
            unreachable!()
        };
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(*max_age, rig.policy.hit_ttl);
        assert_eq!(
            rig.fetcher.calls(),
            vec!["https://assets.example.net/logo.svg"],
            "no site fetch needed"
        );
    }

    #[tokio::test]
    async fn a_subdomain_uses_the_parents_bimi_and_dmarc() {
        let dns = FakeDns::new()
            .with_txt("_dmarc.brand.com", &["v=DMARC1; p=quarantine"])
            .with_txt(
                "default._bimi.brand.com",
                &["v=BIMI1; l=https://assets.example.net/logo.svg"],
            );
        let rig = rig(
            dns,
            FakeFetcher::new().with_body("https://assets.example.net/logo.svg", LOGO.as_bytes()),
        );
        let answer = rig.service.lookup(&domain("mail.brand.com")).await;
        let (resolved, source) = icon(&answer);
        assert_eq!((resolved.as_str(), source), ("brand.com", Source::Bimi));
    }

    #[tokio::test]
    async fn bimi_is_skipped_without_an_enforcing_policy_or_when_declined() {
        for dmarc in ["v=DMARC1; p=none", "v=DMARC1; p=reject; pct=10"] {
            let dns = FakeDns::new()
                .with_txt("_dmarc.brand.com", &[dmarc])
                .with_txt(
                    "default._bimi.brand.com",
                    &["v=BIMI1; l=https://assets.example.net/logo.svg"],
                );
            let rig = rig(
                dns,
                FakeFetcher::new()
                    .with_body("https://assets.example.net/logo.svg", LOGO.as_bytes()),
            );
            let answer = rig.service.lookup(&domain("brand.com")).await;
            assert!(matches!(answer.kind, AnswerKind::Miss { .. }), "{dmarc}");
            assert!(
                !rig.fetcher
                    .calls()
                    .contains(&"https://assets.example.net/logo.svg".to_owned())
            );
        }
        let declined = FakeDns::new()
            .with_txt("_dmarc.brand.com", &["v=DMARC1; p=reject"])
            .with_txt("default._bimi.brand.com", &["v=BIMI1; l=;"]);
        let rig = rig(declined, FakeFetcher::new());
        assert!(matches!(
            rig.service.lookup(&domain("brand.com")).await.kind,
            AnswerKind::Miss { .. }
        ));
    }

    #[tokio::test]
    async fn an_invalid_or_hostile_bimi_logo_falls_through_to_the_site() {
        let hostile = r#"<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps"><script>alert(1)</script></svg>"#;
        let fetcher = FakeFetcher::new()
            .with_body("https://assets.example.net/logo.svg", hostile.as_bytes())
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/logo.png" sizes="128x128">"#,
            )
            .with_body("https://brand.com/logo.png", &png(128));
        let rig = rig(bimi_dns("brand.com"), fetcher);
        let answer = rig.service.lookup(&domain("brand.com")).await;
        assert_eq!(icon(&answer).1, Source::Site);
    }

    #[tokio::test]
    async fn a_site_icon_needs_an_enforcing_dmarc_policy_like_a_bimi_logo() {
        for dmarc in [
            None,
            Some("v=DMARC1; p=none"),
            Some("v=DMARC1; p=none; pct=50"),
        ] {
            let mut dns = FakeDns::new();
            if let Some(record) = dmarc {
                dns = dns.with_txt("_dmarc.brand.com", &[record]);
            }
            let fetcher = FakeFetcher::new()
                .with_body(
                    "https://brand.com/",
                    br#"<link rel="apple-touch-icon" href="/touch.png">"#,
                )
                .with_body("https://brand.com/touch.png", &png(180));
            let rig = rig(dns, fetcher);
            let answer = rig.service.lookup(&domain("brand.com")).await;
            assert!(
                matches!(answer.kind, AnswerKind::Miss { .. }),
                "{dmarc:?} must not return a logo, got {:?}",
                answer.kind
            );
            assert!(
                rig.fetcher.calls().is_empty(),
                "the site is not even fetched without a policy: {:?}",
                rig.fetcher.calls()
            );
        }
    }

    #[tokio::test]
    async fn a_subdomain_gets_the_site_icon_when_its_parent_enforces() {
        let dns = FakeDns::new().with_txt("_dmarc.brand.com", &["v=DMARC1; p=reject"]);
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="apple-touch-icon" href="/touch.png">"#,
            )
            .with_body("https://brand.com/touch.png", &png(180));
        let rig = rig(dns, fetcher);
        let answer = rig.service.lookup(&domain("mail.brand.com")).await;
        let (resolved, source) = icon(&answer);
        assert_eq!((resolved.as_str(), source), ("brand.com", Source::Site));
    }

    #[tokio::test]
    async fn finds_a_site_icon_on_the_registrable_domain_only() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="apple-touch-icon" href="/touch.png">"#,
            )
            .with_body("https://brand.com/touch.png", &png(180));
        let rig = rig(site_dns(), fetcher);
        let answer = rig.service.lookup(&domain("e.news.brand.com")).await;
        let (resolved, source) = icon(&answer);
        assert_eq!((resolved.as_str(), source), ("brand.com", Source::Site));
        assert!(
            rig.fetcher
                .calls()
                .iter()
                .all(|call| call.contains("//brand.com/")),
            "the subdomain's own page is never fetched: {:?}",
            rig.fetcher.calls()
        );
    }

    #[tokio::test]
    async fn a_page_larger_than_the_cap_is_still_searched_for_icon_links() {
        let mut page = br#"<html><head><link rel="apple-touch-icon" href="/touch.png">"#.to_vec();
        page.resize(LookupConfig::default().page_max_bytes * 2, b' ');
        let fetcher = FakeFetcher::new()
            .with_body("https://brand.com/", &page)
            .with_body("https://brand.com/touch.png", &png(180));
        let rig = rig(site_dns(), fetcher);
        let answer = rig.service.lookup(&domain("brand.com")).await;
        assert_eq!(icon(&answer).1, Source::Site);
    }

    #[tokio::test]
    async fn sibling_subdomains_share_one_site_icon_fetch() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
            )
            .with_body("https://brand.com/i.png", &png(128));
        let rig = rig(site_dns(), fetcher);
        for sender in [
            "mail.brand.com",
            "email.brand.com",
            "bounce.brand.com",
            "brand.com",
        ] {
            let answer = rig.service.lookup(&domain(sender)).await;
            assert_eq!(icon(&answer).0.as_str(), "brand.com", "{sender}");
        }
        assert_eq!(
            rig.fetcher.calls().len(),
            2,
            "one page and one icon fetch in total"
        );
    }

    #[tokio::test]
    async fn a_site_without_an_icon_is_not_refetched_for_each_subdomain() {
        let rig = rig(site_dns(), FakeFetcher::new());
        for sender in ["a.brand.com", "b.brand.com", "c.brand.com"] {
            assert!(matches!(
                rig.service.lookup(&domain(sender)).await.kind,
                AnswerKind::Miss { .. }
            ));
        }
        let calls = rig.fetcher.calls();
        let pages = calls
            .iter()
            .filter(|call| call.as_str() == "https://brand.com/")
            .count();
        assert_eq!(pages, 1, "{calls:?}");
    }

    #[tokio::test]
    async fn a_vector_icon_is_served_when_the_bitmaps_are_too_small() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/32.png" sizes="32x32"><link rel="icon" href="/icon.svg">"#,
            )
            .with_body(
                "https://brand.com/icon.svg",
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="#336699"/></svg>"##,
            )
            .with_body("https://brand.com/32.png", &png(32));
        let rig = rig(site_dns(), fetcher);
        let answer = rig.service.lookup(&domain("brand.com")).await;
        assert_eq!(icon(&answer).1, Source::Site);
    }

    #[tokio::test]
    async fn small_icons_are_a_miss_not_a_blurry_logo() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/fav.png">"#,
            )
            .with_body("https://brand.com/fav.png", &png(32));
        let rig = rig(site_dns(), fetcher);
        assert!(matches!(
            rig.service.lookup(&domain("brand.com")).await.kind,
            AnswerKind::Miss { .. }
        ));
    }

    #[tokio::test]
    async fn mailbox_providers_answer_without_any_upstream_work() {
        let rig = rig(site_dns(), FakeFetcher::new());
        let answer = rig.service.lookup(&domain("gmail.com")).await;
        assert!(matches!(answer.kind, AnswerKind::Miss { .. }));
        assert!(rig.dns.queries().is_empty() && rig.fetcher.calls().is_empty());
    }

    #[tokio::test]
    async fn repeat_lookups_hit_the_cache_until_it_expires() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
            )
            .with_body("https://brand.com/i.png", &png(128));
        let rig = rig(site_dns(), fetcher);
        let brand = domain("brand.com");
        let first = rig.service.lookup(&brand).await;
        assert_eq!(first.cache, Some(CacheResult::Miss));
        let calls = rig.fetcher.calls().len();
        rig.clock.advance(Duration::from_secs(3600));
        let second = rig.service.lookup(&brand).await;
        assert_eq!(second.cache, Some(CacheResult::Hit));
        assert_eq!(rig.fetcher.calls().len(), calls, "served from the cache");
        let AnswerKind::Icon { max_age, .. } = second.kind else {
            panic!("expected an icon")
        };
        assert_eq!(max_age, rig.policy.hit_ttl - Duration::from_secs(3600));
        rig.clock.advance(rig.policy.hit_ttl);
        let third = rig.service.lookup(&brand).await;
        assert_eq!(third.cache, Some(CacheResult::Miss));
        assert!(
            rig.fetcher.calls().len() > calls,
            "an expired entry is refreshed"
        );
    }

    #[tokio::test]
    async fn misses_are_remembered_for_a_day() {
        let rig = rig(site_dns(), FakeFetcher::new());
        let nowhere = domain("nowhere.com");
        assert!(matches!(
            rig.service.lookup(&nowhere).await.kind,
            AnswerKind::Miss { .. }
        ));
        let calls = rig.fetcher.calls().len();
        let again = rig.service.lookup(&nowhere).await;
        assert_eq!(again.cache, Some(CacheResult::Hit));
        assert_eq!(rig.fetcher.calls().len(), calls);
        rig.clock.advance(rig.policy.miss_ttl);
        rig.service.lookup(&nowhere).await;
        assert!(rig.fetcher.calls().len() > calls);
    }

    #[tokio::test]
    async fn transient_failures_are_not_hammered_and_retry_after_five_minutes() {
        let fetcher = FakeFetcher::new()
            .with_error("https://flaky.com/", FetchError::Transient)
            .with_error("http://flaky.com/", FetchError::Transient);
        let rig = rig(site_dns(), fetcher);
        let flaky = domain("flaky.com");
        assert_eq!(
            rig.service.lookup(&flaky).await.kind,
            AnswerKind::Unavailable
        );
        let calls = rig.fetcher.calls().len();
        assert_eq!(
            rig.service.lookup(&flaky).await.kind,
            AnswerKind::Unavailable
        );
        assert_eq!(
            rig.fetcher.calls().len(),
            calls,
            "the failure is held briefly"
        );
        rig.clock.advance(rig.policy.transient_ttl);
        rig.service.lookup(&flaky).await;
        assert!(rig.fetcher.calls().len() > calls, "retried after the hold");
    }

    #[tokio::test]
    async fn dns_failures_are_transient_not_misses() {
        let dns = FakeDns::new().with_error("_dmarc.brand.com", DnsError::Transient);
        let rig = rig(dns, FakeFetcher::new());
        assert_eq!(
            rig.service.lookup(&domain("brand.com")).await.kind,
            AnswerKind::Unavailable
        );
    }

    #[tokio::test]
    async fn serves_a_stale_icon_when_a_refresh_fails_then_retries_later() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
            )
            .with_body("https://brand.com/i.png", &png(128));
        let rig = rig(site_dns(), fetcher);
        let brand = domain("brand.com");
        rig.service.lookup(&brand).await;

        // The icon expires and the site goes down.
        rig.clock
            .advance(rig.policy.hit_ttl + Duration::from_secs(1));
        rig.fetcher
            .fail("https://brand.com/", FetchError::Transient);
        rig.fetcher.fail("http://brand.com/", FetchError::Transient);
        let served = rig.service.lookup(&brand).await;
        assert_eq!(served.cache, Some(CacheResult::Stale));
        let AnswerKind::Icon { max_age, .. } = served.kind else {
            panic!("expected the stale icon")
        };
        assert_eq!(
            max_age, rig.policy.transient_ttl,
            "clients may cache the stale copy only briefly"
        );
        let attempts = rig.fetcher.calls().len();

        let again = rig.service.lookup(&brand).await;
        assert_eq!(
            again.cache,
            Some(CacheResult::Hit),
            "no retry while the extension lasts"
        );
        assert_eq!(rig.fetcher.calls().len(), attempts);

        // Past the grace period the stale copy is gone and the failure shows.
        rig.clock
            .advance(rig.policy.hit_ttl + rig.policy.stale_grace);
        assert_eq!(
            rig.service.lookup(&brand).await.kind,
            AnswerKind::Unavailable
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_for_one_domain_makes_one_upstream_attempt() {
        let fetcher = FakeFetcher::new()
            .with_body(
                "https://brand.com/",
                br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
            )
            .with_body("https://brand.com/i.png", &png(128))
            .with_delay(Duration::from_millis(50));
        let rig = rig(site_dns(), fetcher);
        let brand = domain("brand.com");
        let mut tasks = tokio::task::JoinSet::new();
        for _ in 0..12 {
            let service = Arc::clone(&rig.service);
            let brand = brand.clone();
            tasks.spawn(async move { service.lookup(&brand).await });
        }
        let mut answers = Vec::new();
        while let Some(answer) = tasks.join_next().await {
            answers.push(answer.expect("lookup task"));
        }
        assert!(
            answers
                .iter()
                .all(|answer| matches!(answer.kind, AnswerKind::Icon { .. }))
        );
        assert_eq!(
            rig.fetcher.calls().len(),
            2,
            "one page and one icon fetch for twelve callers"
        );
        assert_eq!(
            rig.service.gauges(0).lookups_in_flight,
            0,
            "flights are cleaned up"
        );
    }

    #[tokio::test]
    async fn refuses_extra_lookups_when_the_upstream_budget_is_used() {
        let gate = Arc::new(Notify::new());
        let fetcher = FakeFetcher::new().with_gate(Arc::clone(&gate));
        let config = LookupConfig {
            max_concurrent: 1,
            ..LookupConfig::default()
        };
        let rig = Arc::new(rig_with(site_dns(), fetcher, config));
        let first = {
            let rig = Arc::clone(&rig);
            tokio::spawn(async move { rig.service.lookup(&domain("one.com")).await })
        };
        while rig.fetcher.calls().is_empty() {
            tokio::task::yield_now().await;
        }
        let refused = rig.service.lookup(&domain("two.com")).await;
        assert_eq!(refused.kind, AnswerKind::Unavailable);
        assert!(
            rig.fetcher
                .calls()
                .iter()
                .all(|call| call.contains("one.com")),
            "no work started for the refused domain"
        );
        gate.notify_waiters();
        first.abort();
    }

    #[tokio::test]
    async fn one_registrable_domain_cannot_take_the_whole_lookup_budget() {
        let gate = Arc::new(Notify::new());
        let rig = Arc::new(rig(
            site_dns(),
            FakeFetcher::new().with_gate(Arc::clone(&gate)),
        ));
        let start = |name: String| {
            let rig = Arc::clone(&rig);
            tokio::spawn(async move { rig.service.lookup(&domain(&name)).await })
        };
        let held: Vec<_> = (0..super::MAX_LOOKUPS_PER_REGISTRABLE_DOMAIN)
            .map(|index| start(format!("s{index}.brand.com")))
            .collect();
        while rig.service.gauges(0).lookups_in_flight < held.len() || rig.fetcher.calls().is_empty()
        {
            tokio::task::yield_now().await;
        }
        let refused = rig.service.lookup(&domain("extra.brand.com")).await;
        assert_eq!(refused.kind, AnswerKind::Unavailable);
        let other = start("one.com".to_owned());
        while !rig
            .fetcher
            .calls()
            .iter()
            .any(|call| call.contains("one.com"))
        {
            tokio::task::yield_now().await;
        }
        for task in held.into_iter().chain([other]) {
            task.abort();
            let _ = task.await;
        }
        assert!(
            rig.service
                .active_lookups
                .lock()
                .expect("test lock")
                .is_empty(),
            "cancelled lookups release their domain slot"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_lookup_that_overruns_its_deadline_is_transient() {
        let fetcher = FakeFetcher::new().with_delay(Duration::from_secs(60));
        let config = LookupConfig {
            max_lookup_time: Duration::from_secs(5),
            ..LookupConfig::default()
        };
        let rig = rig_with(site_dns(), fetcher, config);
        assert_eq!(
            rig.service.lookup(&domain("slow.com")).await.kind,
            AnswerKind::Unavailable
        );
    }
    #[tokio::test]
    async fn invalid_child_dmarc_does_not_inherit_parent_policy() {
        let rig = rig(
            site_dns()
                .with_txt(
                    "_dmarc.mail.brand.com",
                    &["v=DMARC1; p=reject", "v=DMARC1; p=reject"],
                )
                .with_txt("_dmarc.brand.com", &["v=DMARC1; p=reject"]),
            FakeFetcher::new(),
        );
        assert_eq!(
            rig.service
                .dmarc_enforced(&domain("mail.brand.com"), &domain("brand.com"))
                .await,
            Ok(false)
        );
        assert_eq!(
            rig.service
                .dmarc_enforced(&domain("bounce.brand.com"), &domain("brand.com"))
                .await,
            Ok(true)
        );
    }

    #[tokio::test]
    async fn https_failure_with_no_http_icon_remains_transient_for_siblings() {
        let rig = rig(
            site_dns(),
            FakeFetcher::new().with_error("https://brand.com/", FetchError::Transient),
        );
        for name in ["mail.brand.com", "bounce.brand.com"] {
            assert_eq!(
                rig.service.lookup(&domain(name)).await.kind,
                AnswerKind::Unavailable
            );
        }
        assert_eq!(
            rig.fetcher
                .calls()
                .iter()
                .filter(|url| url.as_str() == "https://brand.com/")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn sibling_lookups_share_one_site_refresh() {
        let rig = rig(
            site_dns(),
            FakeFetcher::new()
                .with_body("https://brand.com/apple-touch-icon.png", &png(128))
                .with_delay(Duration::from_millis(20)),
        );
        let mail = domain("mail.brand.com");
        let bounce = domain("bounce.brand.com");
        let (first, second) = tokio::join!(rig.service.lookup(&mail), rig.service.lookup(&bounce));
        assert_eq!(icon(&first).1, Source::Site);
        assert_eq!(icon(&second).1, Source::Site);
        assert_eq!(
            rig.fetcher
                .calls()
                .iter()
                .filter(|url| url.as_str() == "https://brand.com/")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn cancelled_render_retains_capacity_until_work_exits() {
        let permits = Arc::new(tokio::sync::Semaphore::new(1));
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let owned = Arc::clone(&permits);
        let task = tokio::spawn(async move {
            super::blocking(&owned, move || {
                started_tx.send(()).expect("started");
                release_rx.recv().expect("release");
            })
            .await
        });
        started_rx.await.expect("worker started");
        task.abort();
        let _ = task.await;
        assert_eq!(permits.available_permits(), 0);
        release_tx.send(()).expect("release worker");
        let _permit = permits.acquire().await.expect("worker returned permit");
    }
    #[tokio::test]
    async fn stale_response_freshness_stops_at_original_cutoff() {
        let rig = rig(
            site_dns(),
            FakeFetcher::new().with_error("https://brand.com/", FetchError::Transient),
        );
        let brand = domain("brand.com");
        rig.service.cache.put(
            &brand,
            crate::cache::Entry::Icon {
                png: Arc::from(png(128)),
                resolved: brand.clone(),
                source: Source::Site,
            },
            Duration::ZERO,
        );
        rig.clock
            .advance(rig.policy.hit_ttl + rig.policy.stale_grace - Duration::from_secs(1));
        let answer = rig.service.lookup(&brand).await;
        assert!(
            matches!(answer.kind, AnswerKind::Icon { max_age, .. } if max_age == Duration::from_secs(1))
        );
        rig.clock.advance(Duration::from_secs(1));
        assert_eq!(
            rig.service.lookup(&brand).await.kind,
            AnswerKind::Unavailable
        );
    }
    #[tokio::test]
    async fn sibling_answers_do_not_extend_site_cache_lifetimes() {
        for has_icon in [false, true] {
            let fetcher = if has_icon {
                FakeFetcher::new().with_body("https://brand.com/apple-touch-icon.png", &png(128))
            } else {
                FakeFetcher::new()
            };
            let rig = rig(site_dns(), fetcher);
            rig.service.lookup(&domain("first.brand.com")).await;
            let ttl = if has_icon {
                rig.policy.hit_ttl
            } else {
                rig.policy.miss_ttl
            };
            rig.clock.advance(ttl - Duration::from_secs(1));
            let answer = rig.service.lookup(&domain("second.brand.com")).await;
            match answer.kind {
                AnswerKind::Icon { max_age, .. } | AnswerKind::Miss { max_age } => {
                    assert_eq!(max_age, Duration::from_secs(1))
                }
                AnswerKind::Unavailable => panic!("expected cached result"),
            }
        }
    }
    #[tokio::test]
    async fn flight_cache_recheck_preserves_the_original_stale_cutoff() {
        let rig = rig(site_dns(), FakeFetcher::new());
        let brand = domain("brand.com");
        rig.service.cache.put(
            &brand,
            crate::cache::Entry::Icon {
                png: Arc::from(png(128)),
                resolved: brand.clone(),
                source: Source::Bimi,
            },
            Duration::ZERO,
        );
        let cutoff = rig.policy.hit_ttl + rig.policy.stale_grace;
        rig.clock.advance(cutoff - Duration::from_secs(2));
        let crate::cache::Read::Stale(entry, deadline) =
            rig.service.cache.get(&brand, rig.clock.now())
        else {
            panic!("stale entry");
        };
        // Another lookup fails its refresh between our first read and flight recheck.
        rig.service
            .cache
            .extend_fresh(&brand, rig.clock.now(), rig.policy.transient_ttl);
        let (resolution, _guard) = rig.service.resolve_shared(&brand).await;
        let answer = rig
            .service
            .finish_lookup(&brand, Some((entry, deadline)), resolution);
        assert!(
            matches!(answer.kind, AnswerKind::Icon { max_age, .. } if max_age == Duration::from_secs(2))
        );
        rig.clock.advance(Duration::from_secs(2));
        assert_eq!(
            rig.service.cache.get(&brand, rig.clock.now()),
            crate::cache::Read::Absent
        );
    }

    #[tokio::test]
    async fn a_replaced_site_entry_cannot_extend_an_earlier_result() {
        let rig = rig(
            site_dns(),
            FakeFetcher::new().with_body("https://brand.com/apple-touch-icon.png", &png(128)),
        );
        let brand = domain("brand.com");
        rig.service.lookup(&domain("first.brand.com")).await;
        rig.clock
            .advance(rig.policy.hit_ttl - Duration::from_secs(1));
        let second = domain("second.brand.com");
        let result = rig.service.pipeline(&second).await;
        rig.clock.advance(Duration::from_secs(2));
        rig.service.site_cache.put(
            &brand,
            crate::cache::Entry::Icon {
                png: Arc::from(png(128)),
                resolved: brand.clone(),
                source: Source::Site,
            },
            rig.clock.now(),
        );
        let answer = rig.service.finish_lookup(&second, None, result);
        assert!(
            matches!(answer.kind, AnswerKind::Icon { max_age, .. } if max_age == Duration::ZERO)
        );
    }

    #[tokio::test]
    async fn an_empty_http_page_does_not_hide_an_https_transient() {
        let rig = rig(
            site_dns(),
            FakeFetcher::new()
                .with_error("https://brand.com/", FetchError::Transient)
                .with_body("http://brand.com/", b"<html></html>"),
        );
        assert_eq!(
            rig.service.lookup(&domain("brand.com")).await.kind,
            AnswerKind::Unavailable
        );
    }
}
