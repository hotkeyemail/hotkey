use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    time::Duration,
};

pub trait Jitter: Send + Sync + 'static {
    fn fraction(&self) -> f64;
}

pub struct RandomJitter;

impl Jitter for RandomJitter {
    fn fraction(&self) -> f64 {
        let bits = RandomState::new().build_hasher().finish() >> 11;
        bits as f64 / (1_u64 << 53) as f64
    }
}

pub struct Backoff {
    initial: Duration,
    cap: Duration,
    next: Duration,
}

impl Backoff {
    pub fn new(initial: Duration, cap: Duration) -> Self {
        Self {
            initial,
            cap,
            next: initial,
        }
    }

    pub fn after_failure(&mut self, jitter: f64) -> Duration {
        let ceiling = self.next;
        self.next = (self.next * 2).min(self.cap);
        ceiling.mul_f64(0.5 + 0.5 * jitter.clamp(0.0, 1.0))
    }

    pub fn reset(&mut self) {
        self.next = self.initial;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn delays_double_up_to_the_cap_and_reset_after_a_healthy_session() {
        let mut backoff = Backoff::new(SECOND, 8 * SECOND);
        let ceilings: Vec<_> = (0..6).map(|_| backoff.after_failure(1.0)).collect();
        assert_eq!(
            ceilings,
            [1, 2, 4, 8, 8, 8].map(Duration::from_secs),
            "doubling stops at the cap"
        );
        backoff.reset();
        assert_eq!(backoff.after_failure(1.0), SECOND);
    }

    #[test]
    fn jitter_spreads_each_delay_between_half_and_all_of_its_ceiling() {
        let mut backoff = Backoff::new(4 * SECOND, 60 * SECOND);
        assert_eq!(backoff.after_failure(0.0), 2 * SECOND);
        assert_eq!(backoff.after_failure(0.5), 6 * SECOND);
        assert_eq!(backoff.after_failure(7.0), 16 * SECOND);
        assert_eq!(backoff.after_failure(-3.0), 16 * SECOND);
    }

    #[test]
    fn random_jitter_stays_inside_the_unit_interval_and_varies() {
        let samples: Vec<f64> = (0..64).map(|_| RandomJitter.fraction()).collect();
        assert!(samples.iter().all(|sample| (0.0..1.0).contains(sample)));
        assert!(samples.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
