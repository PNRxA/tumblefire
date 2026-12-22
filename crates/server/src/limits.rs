//! What one connection, and one address, may ask for.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use tokio::time::Instant;

/// Addresses remembered before those with nothing to remember are forgotten.
const CLEANUP: usize = 1024;

/// Token bucket.
#[derive(Clone)]
pub struct Bucket {
    per_second: f32,
    burst: f32,
    level: f32,
    at: Option<Instant>,
}

impl Bucket {
    pub const fn new(per_second: f32, burst: f32) -> Self {
        Self { per_second, burst, level: burst, at: None }
    }

    fn refill(&mut self, now: Instant) {
        let passed = self.at.map_or(0.0, |at| (now - at).as_secs_f32());
        self.at = Some(now);
        self.level = (self.level + passed * self.per_second).min(self.burst);
    }

    /// Whether one more is within the allowance.
    pub fn take(&mut self, now: Instant) -> bool {
        let ok = self.has(now);
        self.level -= ok as u8 as f32;
        ok
    }

    /// Like [`Self::take`], without taking it.
    pub fn has(&mut self, now: Instant) -> bool {
        self.refill(now);
        self.level >= 1.0
    }

    fn full(&mut self, now: Instant) -> bool {
        self.refill(now);
        self.level >= self.burst
    }
}

struct Visitor {
    connections: usize,
    /// New rooms.
    rooms: Bucket,
    /// Codes that no room has.
    misses: Bucket,
}

/// Keeps one address from taking everything. Those that say nothing about who somebody is (see
/// [`identify`]) are not limited.
#[derive(Clone, Default)]
pub struct Visitors(Arc<Mutex<HashMap<IpAddr, Visitor>>>);

/// Counts as a connection for as long as it lives.
pub struct Visit {
    visitors: Visitors,
    ip: IpAddr,
}

impl Visitors {
    fn with<T>(&self, ip: IpAddr, f: impl FnOnce(&mut Visitor, Instant) -> T) -> T {
        let now = Instant::now();
        let mut all = self.0.lock().unwrap();
        if all.len() >= CLEANUP && !all.contains_key(&ip) {
            all.retain(|_, v| v.connections > 0 || !v.rooms.full(now) || !v.misses.full(now));
        }
        let visitor = all.entry(ip).or_insert_with(|| Visitor {
            connections: 0,
            rooms: Bucket::new(0.1, 12.0),
            misses: Bucket::new(0.2, 12.0),
        });
        f(visitor, now)
    }

    /// `None` if there are `max` connections already.
    pub fn enter(&self, ip: IpAddr, max: usize) -> Option<Visit> {
        let ok = self.with(ip, |v, _| {
            let ok = v.connections < max;
            v.connections += ok as usize;
            ok
        });
        ok.then(|| Visit { visitors: self.clone(), ip })
    }

    pub fn may_open_room(&self, ip: Option<IpAddr>) -> bool {
        ip.is_none_or(|ip| self.with(ip, |v, now| v.rooms.take(now)))
    }

    pub fn may_try_code(&self, ip: Option<IpAddr>) -> bool {
        ip.is_none_or(|ip| self.with(ip, |v, now| v.misses.has(now)))
    }

    pub fn wrong_code(&self, ip: Option<IpAddr>) {
        if let Some(ip) = ip {
            self.with(ip, |v, now| v.misses.take(now));
        }
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.visitors.with(self.ip, |v, _| v.connections -= 1);
    }
}

/// The address, if it is likely to be somebody's own. Those of this machine and of the local
/// network may just as well be a proxy's, or belong to a whole living room.
pub fn identify(ip: IpAddr) -> Option<IpAddr> {
    let ip = ip.to_canonical();
    let local = match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    };
    let ip = match ip {
        // Everybody has a whole network of these.
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & (u128::MAX << 64))),
        v4 => v4,
    };
    (!local).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bucket_refills() {
        let mut bucket = Bucket::new(10.0, 5.0);
        let start = Instant::now();
        assert_eq!((0..20).filter(|_| bucket.take(start)).count(), 5);
        let later = start + Duration::from_millis(210);
        assert_eq!((0..20).filter(|_| bucket.take(later)).count(), 2);
        let much_later = start + Duration::from_secs(60);
        assert_eq!((0..20).filter(|_| bucket.take(much_later)).count(), 5);
    }

    #[test]
    fn who_is_who() {
        let who = |ip: &str| identify(ip.parse().unwrap()).map(|ip| ip.to_string());
        for local in ["127.0.0.1", "192.168.1.4", "::1", "fd00::1", "::ffff:10.0.0.1"] {
            assert_eq!(who(local), None, "{local}");
        }
        assert_eq!(who("::ffff:203.0.113.9").as_deref(), Some("203.0.113.9"));
        assert_eq!(who("2001:db8:1:2:3:4:5:6").as_deref(), Some("2001:db8:1:2::"));
    }

    #[test]
    fn visitors_are_forgotten() {
        let visitors = Visitors::default();
        let ip = |i: usize| IpAddr::from([9, 9, (i / 256) as u8, i as u8]);
        let visit = visitors.enter(ip(0), 1).unwrap();
        assert!(visitors.enter(ip(0), 1).is_none());
        for i in 1..CLEANUP * 3 {
            assert!(visitors.may_try_code(Some(ip(i))));
        }
        assert!(visitors.0.lock().unwrap().len() <= CLEANUP);
        drop(visit);
        assert!(visitors.enter(ip(0), 1).is_some());
    }
}
