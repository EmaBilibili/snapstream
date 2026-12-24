use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use http::HeaderMap;

pub const MAX_RATE_LIMIT_ENTRIES: usize = 1024;
pub const FAILURE_WINDOW: Duration = Duration::from_secs(60);
pub const MAX_FAILURES_IN_WINDOW: usize = 5;
const ENTRY_IDLE_TTL: Duration = Duration::from_secs(600);

#[derive(Debug, Clone)]
struct IpAuthState {
    failures: VecDeque<Instant>,
    lockout_level: u32,
    blocked_until: Option<Instant>,
    last_seen: Instant,
}

impl IpAuthState {
    fn new(now: Instant) -> Self {
        Self {
            failures: VecDeque::new(),
            lockout_level: 0,
            blocked_until: None,
            last_seen: now,
        }
    }

    fn prune_failures(&mut self, now: Instant) {
        while let Some(&oldest) = self.failures.front() {
            if now.saturating_duration_since(oldest) >= FAILURE_WINDOW {
                self.failures.pop_front();
            } else {
                break;
            }
        }
    }

    fn remaining_block_secs(&self, now: Instant) -> Option<u64> {
        let until = self.blocked_until?;
        if until <= now {
            return None;
        }
        let rem = until.saturating_duration_since(now);
        let ceil_secs = rem.as_secs() + u64::from(rem.subsec_nanos() > 0);
        Some(ceil_secs.max(1))
    }

    fn is_expired(&self, now: Instant) -> bool {
        if self.remaining_block_secs(now).is_some() {
            return false;
        }
        let has_recent_failure = self
            .failures
            .back()
            .is_some_and(|&t| now.saturating_duration_since(t) < FAILURE_WINDOW);
        !has_recent_failure && now.saturating_duration_since(self.last_seen) >= ENTRY_IDLE_TTL
    }
}

fn backoff_duration(lockout_level: u32) -> Duration {
    match lockout_level {
        1 => Duration::from_secs(15),
        2 => Duration::from_secs(60),
        _ => Duration::from_secs(300),
    }
}

/// Bounded per-IP authentication failure rate limiter with escalating backoff (15s -> 60s -> 300s).
pub struct AuthRateLimiter {
    entries: Mutex<HashMap<IpAddr, IpAuthState>>,
    max_entries: usize,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthRateLimiter {
    pub fn new() -> Self {
        Self::with_max_entries(MAX_RATE_LIMIT_ENTRIES)
    }

    pub fn with_max_entries(max_entries: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_entries: max_entries.max(1),
        }
    }

    /// Returns `Some(retry_after_secs)` if `ip` is currently blocked.
    pub fn check_blocked(&self, ip: IpAddr) -> Option<u64> {
        self.check_blocked_at(ip, Instant::now())
    }

    fn check_blocked_at(&self, ip: IpAddr, now: Instant) -> Option<u64> {
        let guard = self.entries.lock().ok()?;
        guard.get(&ip).and_then(|s| s.remaining_block_secs(now))
    }

    /// Records an authentication failure for `ip`.
    /// Returns `Some(retry_after_secs)` when this failure triggers (or extends) a lockout.
    pub fn record_failure(&self, ip: IpAddr) -> Option<u64> {
        self.record_failure_at(ip, Instant::now())
    }

    fn record_failure_at(&self, ip: IpAddr, now: Instant) -> Option<u64> {
        let mut guard = self.entries.lock().ok()?;

        if !guard.contains_key(&ip) && guard.len() >= self.max_entries {
            evict_entries(&mut guard, now, self.max_entries);
        }

        let entry = guard.entry(ip).or_insert_with(|| IpAuthState::new(now));
        entry.last_seen = now;

        if let Some(rem) = entry.remaining_block_secs(now) {
            return Some(rem);
        }

        entry.prune_failures(now);
        entry.failures.push_back(now);

        if entry.failures.len() >= MAX_FAILURES_IN_WINDOW {
            entry.lockout_level = entry.lockout_level.saturating_add(1).min(3);
            let backoff = backoff_duration(entry.lockout_level);
            entry.blocked_until = Some(now + backoff);
            entry.failures.clear();
            Some(backoff.as_secs())
        } else {
            None
        }
    }

    /// Resets any tracked failures and lockout escalation for `ip` upon valid authentication.
    pub fn record_success(&self, ip: IpAddr) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.remove(&ip);
        }
    }

    #[cfg(test)]
    pub fn tracked_len(&self) -> usize {
        self.entries.lock().map(|g| g.len()).unwrap_or(0)
    }
}

fn evict_entries(map: &mut HashMap<IpAddr, IpAuthState>, now: Instant, max_entries: usize) {
    // 1. Evict fully expired entries.
    map.retain(|_, state| !state.is_expired(now));
    if map.len() < max_entries {
        return;
    }

    // 2. Evict unblocked entries whose failure window has elapsed.
    map.retain(|_, state| {
        if state.remaining_block_secs(now).is_some() {
            return true;
        }
        state
            .failures
            .back()
            .is_some_and(|&t| now.saturating_duration_since(t) < FAILURE_WINDOW)
    });
    if map.len() < max_entries {
        return;
    }

    // 3. Hard cap: evict oldest by `last_seen` so memory remains strictly bounded.
    while map.len() >= max_entries {
        let oldest_key = map
            .iter()
            .min_by_key(|(_, state)| state.last_seen)
            .map(|(k, _)| *k);
        if let Some(k) = oldest_key {
            map.remove(&k);
        } else {
            break;
        }
    }
}

/// Returns `true` when `SNAPSTREAM_TRUST_PROXY=1` is set in the environment.
pub fn trust_proxy_enabled() -> bool {
    std::env::var("SNAPSTREAM_TRUST_PROXY")
        .ok()
        .is_some_and(|v| v.trim() == "1")
}

/// Resolves the effective client IP for rate limiting.
/// Proxy forwarding headers (`X-Forwarded-For`, `X-Real-IP`) are ONLY honored when
/// `trust_proxy == true` AND `peer_ip.is_loopback()`.
pub fn resolve_client_ip(peer_ip: IpAddr, headers: &HeaderMap, trust_proxy: bool) -> IpAddr {
    if trust_proxy && peer_ip.is_loopback() {
        if let Some(xff) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|raw| raw.split(',').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Ok(ip) = xff.parse::<IpAddr>() {
                return ip;
            }
        }

        if let Some(xri) = headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Ok(ip) = xri.parse::<IpAddr>() {
                return ip;
            }
        }
    }

    peer_ip
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::HeaderValue;
    use std::net::Ipv4Addr;

    #[test]
    fn blocks_after_five_failures_with_escalating_backoff_and_resets_on_success() {
        let limiter = AuthRateLimiter::new();
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50));
        let t0 = Instant::now();

        for i in 0..4 {
            assert_eq!(
                limiter.record_failure_at(ip, t0 + Duration::from_secs(i)),
                None
            );
            assert_eq!(
                limiter.check_blocked_at(ip, t0 + Duration::from_secs(i)),
                None
            );
        }

        // 5th failure within 60s triggers 15s lockout
        assert_eq!(
            limiter.record_failure_at(ip, t0 + Duration::from_secs(4)),
            Some(15)
        );
        assert_eq!(
            limiter.check_blocked_at(ip, t0 + Duration::from_secs(5)),
            Some(14)
        );

        // After 15s expires, another 5 failures escalate to 60s
        let t1 = t0 + Duration::from_secs(20);
        assert_eq!(limiter.check_blocked_at(ip, t1), None);
        for i in 0..4 {
            assert_eq!(
                limiter.record_failure_at(ip, t1 + Duration::from_secs(i)),
                None
            );
        }
        assert_eq!(
            limiter.record_failure_at(ip, t1 + Duration::from_secs(4)),
            Some(60)
        );

        // After 60s expires, another 5 failures escalate to 300s
        let t2 = t1 + Duration::from_secs(65);
        for i in 0..4 {
            assert_eq!(
                limiter.record_failure_at(ip, t2 + Duration::from_secs(i)),
                None
            );
        }
        assert_eq!(
            limiter.record_failure_at(ip, t2 + Duration::from_secs(4)),
            Some(300)
        );

        // Valid auth resets lockout & counter completely
        limiter.record_success(ip);
        assert_eq!(
            limiter.check_blocked_at(ip, t2 + Duration::from_secs(5)),
            None
        );
        for i in 0..4 {
            assert_eq!(
                limiter.record_failure_at(ip, t2 + Duration::from_secs(6 + i)),
                None
            );
        }
        // Back to first tier (15s) after reset
        assert_eq!(
            limiter.record_failure_at(ip, t2 + Duration::from_secs(10)),
            Some(15)
        );
    }

    #[test]
    fn bounded_map_never_exceeds_max_entries() {
        let limiter = AuthRateLimiter::with_max_entries(4);
        let t0 = Instant::now();
        for i in 1u8..=10 {
            let ip = IpAddr::V4(Ipv4Addr::new(10, 0, 0, i));
            limiter.record_failure_at(ip, t0 + Duration::from_secs(u64::from(i)));
            assert!(limiter.tracked_len() <= 4);
        }
    }

    #[test]
    fn proxy_headers_trusted_only_for_loopback_when_enabled() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.10, 10.0.0.1"),
        );
        headers.insert("x-real-ip", HeaderValue::from_static("198.51.100.7"));

        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let lan_peer = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));

        // Disabled -> always peer IP
        assert_eq!(resolve_client_ip(loopback, &headers, false), loopback);
        assert_eq!(resolve_client_ip(lan_peer, &headers, false), lan_peer);

        // Enabled + non-loopback peer -> ignores spoofed headers
        assert_eq!(resolve_client_ip(lan_peer, &headers, true), lan_peer);

        // Enabled + loopback peer -> uses leftmost X-Forwarded-For
        assert_eq!(
            resolve_client_ip(loopback, &headers, true),
            IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))
        );

        // Falls back to X-Real-IP when X-Forwarded-For is absent
        headers.remove("x-forwarded-for");
        assert_eq!(
            resolve_client_ip(loopback, &headers, true),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
    }
}
