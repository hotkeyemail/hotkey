//! The in-memory answer cache: bounded by entries and bytes, least recently used first out.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::domain::Domain;
use crate::metrics::Source;

/// Bounds and lifetimes. The `Cache-Control` the client sees follows these.
#[derive(Clone, Copy, Debug)]
pub struct CachePolicy {
    /// How long an icon is fresh.
    pub hit_ttl: Duration,
    /// How long a definitive miss is remembered.
    pub miss_ttl: Duration,
    /// How long a transient failure is remembered, internally only.
    pub transient_ttl: Duration,
    /// How long past expiry an icon may still be served when a refresh fails.
    pub stale_grace: Duration,
    /// Most entries kept.
    pub max_entries: usize,
    /// Most bytes of icons kept.
    pub max_bytes: usize,
}

impl Default for CachePolicy {
    fn default() -> Self {
        const DAY: u64 = 24 * 60 * 60;
        Self {
            hit_ttl: Duration::from_secs(7 * DAY),
            miss_ttl: Duration::from_secs(DAY),
            transient_ttl: Duration::from_secs(5 * 60),
            stale_grace: Duration::from_secs(30 * DAY),
            max_entries: 50_000,
            max_bytes: 256 * 1024 * 1024,
        }
    }
}

/// What the cache remembers about a domain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Entry {
    /// A normalized icon and where it came from.
    Icon {
        /// The 128x128 PNG.
        png: Arc<[u8]>,
        /// The domain the icon was found for.
        resolved: Domain,
        /// Which source produced it.
        source: Source,
    },
    /// A definitive miss.
    Miss,
    /// A transient failure, held briefly so a flaky site is not hammered.
    Transient,
}

/// The result of a cache read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Read {
    /// Within its lifetime; `remaining` is the time left to serve it as fresh.
    Fresh {
        /// The cached entry.
        entry: Entry,
        /// Time left before expiry.
        remaining: Duration,
    },
    /// An expired icon still inside the stale grace period.
    Stale(Entry, Duration),
    /// Nothing usable.
    Absent,
}

struct Slot {
    entry: Entry,
    fresh_until: Duration,
    stale_until: Duration,
    sequence: u64,
    bytes: usize,
}

#[derive(Default)]
struct Inner {
    slots: HashMap<Domain, Slot>,
    order: BTreeMap<u64, Domain>,
    next_sequence: u64,
    bytes: usize,
}

/// A bounded, thread-safe answer cache. Locks are never held across an await.
pub struct AnswerCache {
    policy: CachePolicy,
    inner: Mutex<Inner>,
}

/// Counts for the operator's gauges.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CacheSize {
    /// Entries held.
    pub entries: usize,
    /// Bytes of icons held.
    pub bytes: usize,
}

fn entry_bytes(domain: &Domain, entry: &Entry) -> usize {
    let icon = match entry {
        Entry::Icon { png, .. } => png.len(),
        Entry::Miss | Entry::Transient => 0,
    };
    icon + domain.as_str().len() + 96
}

impl AnswerCache {
    /// An empty cache with the given bounds.
    #[must_use]
    pub fn new(policy: CachePolicy) -> Self {
        Self {
            policy,
            inner: Mutex::new(Inner::default()),
        }
    }

    /// The lifetimes this cache applies.
    #[must_use]
    pub fn policy(&self) -> &CachePolicy {
        &self.policy
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A poisoned lock only means another thread panicked mid-update of plain
        // collections; keep serving rather than taking the whole server down.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Reads `domain` at time `now`, marking it recently used.
    pub fn get(&self, domain: &Domain, now: Duration) -> Read {
        let mut inner = self.lock();
        let Some(slot) = inner.slots.get(domain) else {
            return Read::Absent;
        };
        if now >= slot.stale_until {
            Self::remove(&mut inner, domain);
            return Read::Absent;
        }
        let (entry, fresh_until, stale_until) =
            (slot.entry.clone(), slot.fresh_until, slot.stale_until);
        let old_sequence = slot.sequence;
        let sequence = inner.next_sequence;
        inner.next_sequence += 1;
        inner.order.remove(&old_sequence);
        inner.order.insert(sequence, domain.clone());
        if let Some(slot) = inner.slots.get_mut(domain) {
            slot.sequence = sequence;
        }
        if now < fresh_until {
            Read::Fresh {
                entry,
                remaining: fresh_until - now,
            }
        } else {
            Read::Stale(entry, stale_until)
        }
    }

    /// Stores an answer with the lifetime its kind deserves, evicting as needed.
    pub fn put(&self, domain: &Domain, entry: Entry, now: Duration) {
        self.put_for(domain, entry, now, Duration::MAX);
    }

    /// Stores an answer without extending the lifetime of its upstream source.
    pub fn put_for(&self, domain: &Domain, entry: Entry, now: Duration, ttl: Duration) {
        let (fresh, grace) = match &entry {
            Entry::Icon { .. } => (self.policy.hit_ttl, self.policy.stale_grace),
            Entry::Miss => (self.policy.miss_ttl, Duration::ZERO),
            Entry::Transient => (self.policy.transient_ttl, Duration::ZERO),
        };
        let fresh = fresh.min(ttl);
        let bytes = entry_bytes(domain, &entry);
        if bytes > self.policy.max_bytes {
            return;
        }
        let mut inner = self.lock();
        Self::remove(&mut inner, domain);
        let sequence = inner.next_sequence;
        inner.next_sequence += 1;
        inner.order.insert(sequence, domain.clone());
        inner.bytes += bytes;
        inner.slots.insert(
            domain.clone(),
            Slot {
                entry,
                fresh_until: now + fresh,
                stale_until: now + fresh + grace,
                sequence,
                bytes,
            },
        );
        while inner.slots.len() > self.policy.max_entries || inner.bytes > self.policy.max_bytes {
            let Some((_, oldest)) = inner.order.pop_first() else {
                break;
            };
            if let Some(slot) = inner.slots.remove(&oldest) {
                inner.bytes -= slot.bytes;
            }
        }
    }

    /// Keeps an expired icon fresh for a short while after a failed refresh, so
    /// the stale copy is served without retrying upstream on every request.
    pub fn extend_fresh(&self, domain: &Domain, now: Duration, by: Duration) {
        let mut inner = self.lock();
        if let Some(slot) = inner.slots.get_mut(domain)
            && matches!(slot.entry, Entry::Icon { .. })
        {
            slot.fresh_until = slot.fresh_until.max(now + by).min(slot.stale_until);
        }
    }

    /// Entries and bytes currently held.
    pub fn size(&self) -> CacheSize {
        let inner = self.lock();
        CacheSize {
            entries: inner.slots.len(),
            bytes: inner.bytes,
        }
    }

    fn remove(inner: &mut Inner, domain: &Domain) {
        if let Some(slot) = inner.slots.remove(domain) {
            inner.order.remove(&slot.sequence);
            inner.bytes -= slot.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::{AnswerCache, CachePolicy, Entry, Read};
    use crate::domain::Domain;
    use crate::metrics::Source;

    fn domain(name: &str) -> Domain {
        Domain::parse(name).expect("synthetic domain")
    }

    fn icon(domain: &Domain, size: usize) -> Entry {
        Entry::Icon {
            png: Arc::from(vec![1_u8; size]),
            resolved: domain.clone(),
            source: Source::Site,
        }
    }

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn hits_misses_and_transients_expire_on_their_own_schedules() {
        let policy = CachePolicy::default();
        let cache = AnswerCache::new(policy);
        let (a, b, c) = (
            domain("a.example.com"),
            domain("b.example.com"),
            domain("c.example.com"),
        );
        cache.put(&a, icon(&a, 10), Duration::ZERO);
        cache.put(&b, Entry::Miss, Duration::ZERO);
        cache.put(&c, Entry::Transient, Duration::ZERO);

        let inside_transient = policy.transient_ttl - secs(1);
        assert!(matches!(
            cache.get(&c, inside_transient),
            Read::Fresh { .. }
        ));
        assert_eq!(cache.get(&c, policy.transient_ttl), Read::Absent);

        let inside_miss = policy.miss_ttl - secs(1);
        assert!(matches!(
            cache.get(&b, inside_miss),
            Read::Fresh {
                entry: Entry::Miss,
                ..
            }
        ));
        assert_eq!(cache.get(&b, policy.miss_ttl), Read::Absent);

        match cache.get(&a, secs(60)) {
            Read::Fresh { remaining, .. } => assert_eq!(remaining, policy.hit_ttl - secs(60)),
            other => panic!("expected a fresh icon, got {other:?}"),
        }
    }

    #[test]
    fn icons_are_served_stale_within_the_grace_period_only() {
        let policy = CachePolicy::default();
        let cache = AnswerCache::new(policy);
        let a = domain("a.example.com");
        cache.put(&a, icon(&a, 10), Duration::ZERO);
        let expired = policy.hit_ttl + secs(1);
        assert!(matches!(
            cache.get(&a, expired),
            Read::Stale(Entry::Icon { .. }, _)
        ));
        assert_eq!(
            cache.get(&a, policy.hit_ttl + policy.stale_grace),
            Read::Absent
        );
        assert_eq!(
            cache.size().entries,
            0,
            "an expired entry is dropped on read"
        );
    }

    #[test]
    fn a_failed_refresh_extends_freshness_but_never_past_the_grace_period() {
        let policy = CachePolicy::default();
        let cache = AnswerCache::new(policy);
        let a = domain("a.example.com");
        cache.put(&a, icon(&a, 10), Duration::ZERO);
        let now = policy.hit_ttl + secs(10);
        cache.extend_fresh(&a, now, policy.transient_ttl);
        match cache.get(&a, now + secs(60)) {
            Read::Fresh { remaining, .. } => assert_eq!(remaining, policy.transient_ttl - secs(60)),
            other => panic!("expected a fresh icon, got {other:?}"),
        }
        let late = policy.hit_ttl + policy.stale_grace - secs(5);
        cache.extend_fresh(&a, late, policy.transient_ttl);
        assert!(matches!(cache.get(&a, late + secs(1)), Read::Fresh { .. }));
        assert_eq!(
            cache.get(&a, policy.hit_ttl + policy.stale_grace),
            Read::Absent
        );
    }

    #[test]
    fn evicts_the_least_recently_used_entry_when_full() {
        let policy = CachePolicy {
            max_entries: 2,
            ..CachePolicy::default()
        };
        let cache = AnswerCache::new(policy);
        let (a, b, c) = (
            domain("a.example.com"),
            domain("b.example.com"),
            domain("c.example.com"),
        );
        cache.put(&a, Entry::Miss, Duration::ZERO);
        cache.put(&b, Entry::Miss, Duration::ZERO);
        assert!(
            matches!(cache.get(&a, secs(1)), Read::Fresh { .. }),
            "touch a so b is oldest"
        );
        cache.put(&c, Entry::Miss, secs(2));
        assert_eq!(cache.get(&b, secs(3)), Read::Absent);
        assert!(matches!(cache.get(&a, secs(3)), Read::Fresh { .. }));
        assert!(matches!(cache.get(&c, secs(3)), Read::Fresh { .. }));
        assert_eq!(cache.size().entries, 2);
    }

    #[test]
    fn stays_within_the_byte_bound_and_skips_oversized_icons() {
        let policy = CachePolicy {
            max_bytes: 1_000,
            ..CachePolicy::default()
        };
        let cache = AnswerCache::new(policy);
        let (a, b, big) = (
            domain("a.example.com"),
            domain("b.example.com"),
            domain("big.example.com"),
        );
        cache.put(&a, icon(&a, 500), Duration::ZERO);
        cache.put(&b, icon(&b, 500), Duration::ZERO);
        assert!(cache.size().bytes <= 1_000);
        assert_eq!(
            cache.get(&a, secs(1)),
            Read::Absent,
            "the older icon made room"
        );
        cache.put(&big, icon(&big, 5_000), secs(2));
        assert_eq!(cache.get(&big, secs(3)), Read::Absent);
    }

    #[test]
    fn replacing_an_entry_keeps_the_accounting_exact() {
        let cache = AnswerCache::new(CachePolicy::default());
        let a = domain("a.example.com");
        cache.put(&a, icon(&a, 400), Duration::ZERO);
        let before = cache.size();
        cache.put(&a, icon(&a, 400), secs(1));
        assert_eq!(cache.size(), before);
        cache.put(&a, Entry::Miss, secs(2));
        assert_eq!(cache.size().entries, 1);
        assert!(cache.size().bytes < before.bytes);
    }
}
