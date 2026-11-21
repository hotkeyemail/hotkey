//! Per-client request limiting, kept in memory and never persisted or logged.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// A fixed-window limiter with a bounded table of recent clients.
pub struct RateLimiter {
    per_window: u32,
    window: Duration,
    max_clients: usize,
    windows: Mutex<Windows>,
}

#[derive(Default)]
struct Windows {
    clients: HashMap<IpAddr, (u64, u32)>,
    newest: u64,
    pruned: Option<u64>,
}

/// Groups IPv6 addresses by their /64, the smallest block one customer controls.
fn client_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return IpAddr::V4(v4);
            }
            let mut octets = v6.octets();
            octets[8..].fill(0);
            IpAddr::from(octets)
        }
    }
}

impl RateLimiter {
    /// Allows `per_window` requests per client in each `window`, tracking at most
    /// `max_clients` clients at once.
    #[must_use]
    pub fn new(per_window: u32, window: Duration, max_clients: usize) -> Self {
        Self {
            per_window,
            window: window.max(Duration::from_secs(1)),
            max_clients,
            windows: Mutex::new(Windows::default()),
        }
    }

    /// Counts a request from `client` at time `now`; false means it is over the limit.
    ///
    /// When the table is full of current clients, a client it does not know is refused
    /// rather than growing memory without bound.
    pub fn check(&self, client: IpAddr, now: Duration) -> bool {
        let key = client_key(client);
        let index = now.as_secs() / self.window.as_secs();
        let mut windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        let index = index.max(windows.newest);
        windows.newest = index;
        if let Some((window_index, count)) = windows.clients.get_mut(&key) {
            if *window_index != index {
                *window_index = index;
                *count = 0;
            }
            if *count >= self.per_window {
                return false;
            }
            *count += 1;
            return true;
        }
        if windows.clients.len() >= self.max_clients {
            if windows.pruned != Some(index) {
                windows
                    .clients
                    .retain(|_, (window_index, _)| *window_index == index);
                windows.pruned = Some(index);
            }
            if windows.clients.len() >= self.max_clients {
                return false;
            }
        }
        windows.clients.insert(key, (index, 1));
        true
    }

    /// Clients currently tracked.
    pub fn tracked(&self) -> usize {
        self.windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clients
            .len()
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;
    use std::time::Duration;

    use super::RateLimiter;

    fn ip(text: &str) -> IpAddr {
        text.parse().expect("synthetic address")
    }

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn limits_each_client_per_window_and_resets() {
        let limiter = RateLimiter::new(3, secs(60), 100);
        let client = ip("203.0.113.9");
        assert!((0..3).all(|_| limiter.check(client, secs(1))));
        assert!(!limiter.check(client, secs(30)));
        assert!(
            limiter.check(ip("203.0.113.10"), secs(30)),
            "other clients are unaffected"
        );
        assert!(limiter.check(client, secs(61)), "a new window starts fresh");
    }

    #[test]
    fn groups_ipv6_addresses_by_their_64() {
        let limiter = RateLimiter::new(1, secs(60), 100);
        assert!(limiter.check(ip("2001:db8:1:2::1"), secs(1)));
        assert!(!limiter.check(ip("2001:db8:1:2:ffff::9"), secs(2)));
        assert!(limiter.check(ip("2001:db8:1:3::1"), secs(2)));
    }

    #[test]
    fn a_full_table_purges_old_windows_then_refuses_unknown_clients() {
        let limiter = RateLimiter::new(5, secs(60), 2);
        assert!(limiter.check(ip("198.51.100.1"), secs(1)));
        assert!(limiter.check(ip("198.51.100.2"), secs(1)));
        assert!(
            !limiter.check(ip("198.51.100.3"), secs(2)),
            "table full of current clients"
        );
        assert!(
            limiter.check(ip("198.51.100.3"), secs(61)),
            "stale windows are purged"
        );
        assert!(limiter.tracked() <= 2);
    }
    #[test]
    fn mapped_clients_keep_their_ipv4_identity() {
        let limiter = RateLimiter::new(1, secs(60), 10);
        assert!(limiter.check(ip("::ffff:192.0.2.1"), secs(1)));
        assert!(limiter.check(ip("::ffff:192.0.2.2"), secs(1)));
        assert!(!limiter.check(ip("192.0.2.1"), secs(1)));
    }

    #[test]
    fn delayed_samples_cannot_reset_a_newer_window() {
        let limiter = RateLimiter::new(2, secs(60), 10);
        let client = ip("192.0.2.1");
        assert!(limiter.check(client, secs(61)));
        assert!(limiter.check(client, secs(59)));
        assert!(!limiter.check(client, secs(61)));
        assert!(limiter.check(client, secs(120)));
    }
}
