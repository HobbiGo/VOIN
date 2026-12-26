//! Bounded peer reconnect backoff and process-local peer health observations.
//!
//! This module is policy/state only. It does not claim to provide a health RPC,
//! durable peer replay ledger, or an operating-system process supervisor.

use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct PeerReconnectBackoff {
    minimum: Duration,
    maximum: Duration,
    current: Duration,
}

impl Default for PeerReconnectBackoff {
    fn default() -> Self {
        let minimum = Duration::from_secs(1);
        Self { minimum, maximum: Duration::from_secs(30), current: minimum }
    }
}

impl PeerReconnectBackoff {
    pub fn new(minimum: Duration, maximum: Duration) -> Self {
        let minimum = minimum.max(Duration::from_millis(100));
        let maximum = maximum.max(minimum);
        Self { minimum, maximum, current: minimum }
    }

    /// Return the delay for the next retry and advance the bounded schedule.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.current;
        self.current = self.current.saturating_mul(2).min(self.maximum);
        delay
    }

    /// Reset after a peer has completed authentication and the session is usable.
    pub fn reset(&mut self) {
        self.current = self.minimum;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerHealth {
    Unknown,
    Healthy,
    Degraded,
    Unhealthy,
}

#[derive(Debug, Default)]
pub struct PeerHealthTracker {
    last_authenticated: Option<Instant>,
    last_failure: Option<Instant>,
    consecutive_failures: u32,
}

impl Default for PeerHealthTracker {
    fn default() -> Self {
        Self { last_authenticated: None, last_failure: None, consecutive_failures: 0 }
    }
}

impl PeerHealthTracker {
    pub fn record_authenticated(&mut self, now: Instant) {
        self.last_authenticated = Some(now);
        self.consecutive_failures = 0;
    }

    pub fn record_failure(&mut self, now: Instant) {
        self.last_failure = Some(now);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    pub fn status(&self, now: Instant, healthy_for: Duration, unhealthy_after: Duration) -> PeerHealth {
        let Some(last) = self.last_authenticated else { return PeerHealth::Unknown; };
        let age = now.saturating_duration_since(last);
        if age >= unhealthy_after || self.consecutive_failures >= 5 {
            PeerHealth::Unhealthy
        } else if age >= healthy_for || self.consecutive_failures > 0 {
            PeerHealth::Degraded
        } else {
            PeerHealth::Healthy
        }
    }

    pub fn last_failure_age(&self, now: Instant) -> Option<Duration> {
        self.last_failure.map(|value| now.saturating_duration_since(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_backoff_grows_and_is_bounded_then_resets() {
        let mut backoff = PeerReconnectBackoff::new(Duration::from_secs(1), Duration::from_secs(4));
        assert_eq!(backoff.next_delay(), Duration::from_secs(1));
        assert_eq!(backoff.next_delay(), Duration::from_secs(2));
        assert_eq!(backoff.next_delay(), Duration::from_secs(4));
        assert_eq!(backoff.next_delay(), Duration::from_secs(4));
        backoff.reset();
        assert_eq!(backoff.next_delay(), Duration::from_secs(1));
    }

    #[test]
    fn peer_health_degrades_and_recovers_after_authentication() {
        let start = Instant::now();
        let mut health = PeerHealthTracker::default();
        assert_eq!(health.status(start, Duration::from_secs(5), Duration::from_secs(20)), PeerHealth::Unknown);
        health.record_authenticated(start);
        assert_eq!(health.status(start, Duration::from_secs(5), Duration::from_secs(20)), PeerHealth::Healthy);
        health.record_failure(start + Duration::from_secs(1));
        assert_eq!(health.status(start + Duration::from_secs(1), Duration::from_secs(5), Duration::from_secs(20)), PeerHealth::Degraded);
        health.record_authenticated(start + Duration::from_secs(2));
        assert_eq!(health.status(start + Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(20)), PeerHealth::Healthy);
    }
}
