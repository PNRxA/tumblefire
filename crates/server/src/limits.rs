//! What one connection, and one address, may ask for.

use crate::rooms::ServerConfig;
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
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
        self.take_all(1, now)
    }

    /// Whether so many more are within the allowance. If not, nothing is taken.
    fn take_all(&mut self, count: usize, now: Instant) -> bool {
        self.refill(now);
        let ok = self.level >= count as f32;
        self.level -= if ok { count as f32 } else { 0.0 };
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

/// The sockets there are. Those that have not even finished the handshake cost nothing to open, so
/// they never keep anybody out: when it gets tight, they make way.
#[derive(Clone, Default)]
pub struct Door(Arc<Mutex<Sockets>>);

#[derive(Default)]
struct Sockets {
    open: usize,
    /// How many there have been.
    arrivals: u64,
    /// Before the end of the handshake, oldest first.
    silent: BTreeMap<u64, Silent>,
}

struct Silent {
    from: IpAddr,
    /// Dropped to send the socket away.
    _stay: oneshot::Sender<()>,
}

/// Counts as a socket for as long as it lives, or until it is sent away.
pub struct Place {
    door: Door,
    id: u64,
    inside: bool,
    stay: oneshot::Receiver<()>,
}

impl Door {
    /// `None` if there is no place left. `ip` is the other end of the socket, which may be a
    /// `proxy`: whom it speaks for is not known yet, and nobody has to tell the truth about it.
    pub fn arrive(&self, ip: IpAddr, proxy: bool, config: &ServerConfig) -> Option<Place> {
        let somebody = identify(ip).filter(|_| !proxy);
        let from = identify(ip).unwrap_or(ip.to_canonical());
        let mut sockets = self.0.lock().unwrap();
        if somebody.is_some() {
            let silent = sockets.silent.values().filter(|s| s.from == from).count();
            if silent > 0 && silent >= config.max_connections_per_address {
                sockets.send_away(from);
            }
        }
        if sockets.open >= config.max_connections {
            let crowd = sockets.crowd()?;
            sockets.send_away(crowd);
        }
        sockets.open += 1;
        sockets.arrivals += 1;
        let id = sockets.arrivals;
        let (_stay, stay) = oneshot::channel();
        sockets.silent.insert(id, Silent { from, _stay });
        Some(Place { door: self.clone(), id, inside: false, stay })
    }
}

impl Sockets {
    /// Where most of the silent ones come from; of several, the one who has been silent longest.
    fn crowd(&self) -> Option<IpAddr> {
        let mut crowds: HashMap<IpAddr, (usize, u64)> = HashMap::new();
        for (&id, silent) in &self.silent {
            crowds.entry(silent.from).or_insert((0, u64::MAX - id)).0 += 1;
        }
        crowds.into_iter().max_by_key(|&(_, rank)| rank).map(|(from, _)| from)
    }

    /// The oldest silent one from there.
    fn send_away(&mut self, from: IpAddr) {
        let oldest = self.silent.iter().find(|(_, s)| s.from == from).map(|(&id, _)| id);
        self.open -= oldest.and_then(|id| self.silent.remove(&id)).is_some() as usize;
    }
}

impl Place {
    /// Waits until somebody else needs the place, which can only happen before [`Self::settle`].
    pub async fn lost(&mut self) {
        let _ = (&mut self.stay).await;
    }

    /// The handshake is done. False if the place has just been lost.
    pub fn settle(&mut self) -> bool {
        self.inside = self.door.0.lock().unwrap().silent.remove(&self.id).is_some();
        self.inside
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut sockets = self.door.0.lock().unwrap();
        let counts = self.inside || sockets.silent.remove(&self.id).is_some();
        sockets.open -= counts as usize;
    }
}

struct Visitor {
    connections: usize,
    /// New rooms.
    rooms: Bucket,
    /// Codes that no room has.
    misses: Bucket,
    /// The same for guests while [`Visitors::guesses`] is used up.
    last_guess: Bucket,
    /// New custom maps, each of which takes a trial run of up to a second or two.
    maps: Bucket,
    /// For one trial run at a time.
    trial: Arc<Semaphore>,
}

impl Visitor {
    fn forgettable(&mut self, now: Instant) -> bool {
        let buckets = [&mut self.rooms, &mut self.misses, &mut self.last_guess, &mut self.maps];
        self.connections == 0
            && Arc::strong_count(&self.trial) == 1
            && buckets.into_iter().all(|b| b.full(now))
    }
}

/// Keeps one address from taking everything. Those that say nothing about who somebody is (see
/// [`identify`]) are not limited.
#[derive(Clone)]
pub struct Visitors {
    known: Arc<Mutex<HashMap<IpAddr, Visitor>>>,
    /// Codes that no room has, for all guests together: whoever enters the code of the server again
    /// has another address, and with it an allowance as good as new. When this is used up, each still
    /// has one guess, so that nobody who gets it right at once is ever kept out.
    guesses: Arc<Mutex<Bucket>>,
}

impl Default for Visitors {
    fn default() -> Self {
        let guesses = Arc::new(Mutex::new(Bucket::new(0.2, 60.0)));
        Self { known: Default::default(), guesses }
    }
}

/// Counts as a connection for as long as it lives.
pub struct Visit {
    visitors: Visitors,
    ip: IpAddr,
}

impl Visitors {
    fn with<T>(&self, ip: IpAddr, f: impl FnOnce(&mut Visitor, Instant) -> T) -> T {
        let now = Instant::now();
        let mut all = self.known.lock().unwrap();
        if all.len() >= CLEANUP && !all.contains_key(&ip) {
            all.retain(|_, v| !v.forgettable(now));
        }
        let visitor = all.entry(ip).or_insert_with(|| Visitor {
            connections: 0,
            rooms: Bucket::new(0.1, 12.0),
            misses: Bucket::new(0.2, 12.0),
            last_guess: Bucket::new(1.0 / 600.0, 1.0),
            maps: Bucket::new(0.2, 48.0),
            trial: Arc::new(Semaphore::new(1)),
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

    /// Whether to say if there is a room with that code. `guest`: see [`crate::Entrance::guests`].
    pub fn may_try_code(&self, ip: Option<IpAddr>, guest: bool) -> bool {
        let may = |v: &mut Visitor, now| {
            let calm = !guest || self.guesses.lock().unwrap().has(now) || v.last_guess.has(now);
            calm && v.misses.has(now)
        };
        ip.is_none_or(|ip| self.with(ip, may))
    }

    pub fn wrong_code(&self, ip: Option<IpAddr>, guest: bool) {
        let Some(ip) = ip else { return };
        self.with(ip, |v, now| {
            v.misses.take(now);
            if guest {
                v.last_guess.take(now);
                self.guesses.lock().unwrap().take(now);
            }
        });
    }

    pub fn may_bring_maps(&self, ip: Option<IpAddr>, count: usize) -> bool {
        ip.is_none_or(|ip| self.with(ip, |v, now| v.maps.take_all(count, now)))
    }

    /// Waits until no other map from this address is being tried out, so that those of one address
    /// queue up behind each other rather than in front of everybody else's.
    pub async fn turn(&self, ip: Option<IpAddr>) -> Option<OwnedSemaphorePermit> {
        let trial = self.with(ip?, |v, _| v.trial.clone());
        trial.acquire_owned().await.ok()
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.visitors.with(self.ip, |v, _| v.connections -= 1);
    }
}

/// Goodbyes to those who have no place, and are not counted by [`Visitors`] either. Beyond these,
/// they are cut off, and may miss why.
const GOODBYES: usize = 64;
const GOODBYES_PER_ADDRESS: usize = 8;

/// Those goodbyes that are going on.
#[derive(Clone, Default)]
pub struct Goodbyes(Arc<Mutex<Vec<IpAddr>>>);

/// Counts as a goodbye for as long as it lives.
pub struct Goodbye {
    all: Goodbyes,
    ip: IpAddr,
}

impl Goodbyes {
    /// `None` if there are too many already.
    pub fn begin(&self, ip: IpAddr) -> Option<Goodbye> {
        let mut all = self.0.lock().unwrap();
        let theirs = all.iter().filter(|other| **other == ip).count();
        if all.len() >= GOODBYES || theirs >= GOODBYES_PER_ADDRESS {
            return None;
        }
        all.push(ip);
        Some(Goodbye { all: self.clone(), ip })
    }
}

impl Drop for Goodbye {
    fn drop(&mut self) {
        let mut all = self.all.0.lock().unwrap();
        if let Some(i) = all.iter().position(|ip| *ip == self.ip) {
            all.swap_remove(i);
        }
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

    const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 9));
    const LAN: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(172, 17, 0, 1));

    fn config(max_connections: usize, per_address: usize) -> ServerConfig {
        ServerConfig {
            max_connections,
            max_connections_per_address: per_address,
            ..Default::default()
        }
    }

    /// Whether it still has its place.
    fn stays(place: &mut Place) -> bool {
        place.stay.try_recv() == Err(oneshot::error::TryRecvError::Empty)
    }

    #[test]
    fn silent_sockets_of_one_address_are_few() {
        let (door, config) = (Door::default(), config(100, 5));
        let mut silent: Vec<Place> =
            (0..100).map(|_| door.arrive(HOME, false, &config).unwrap()).collect();
        assert_eq!(door.0.lock().unwrap().open, 5);
        // The newest, so that somebody else in the same house gets a turn as well.
        let left: Vec<usize> = (0..100).filter(|&i| stays(&mut silent[i])).collect();
        assert_eq!(left, [95, 96, 97, 98, 99]);
        assert!(!silent[0].settle() && silent[99].settle());
        // Whoever is inside is no longer one of them, and stays.
        let _more: Vec<_> = (0..20).map(|_| door.arrive(HOME, false, &config).unwrap()).collect();
        assert_eq!(door.0.lock().unwrap().open, 6);
        assert!(silent[99].inside);
        drop(silent);
        assert_eq!(door.0.lock().unwrap().open, 5);
    }

    #[test]
    fn a_proxy_is_not_a_person() {
        // Everybody comes from there, so there is no limit but the one for all. The same goes for
        // addresses of the local network.
        for (ip, trust) in [(HOME, true), (LAN, true), (LAN, false)] {
            let (door, config) = (Door::default(), config(100, 5));
            let mut all: Vec<Place> =
                (0..100).map(|_| door.arrive(ip, trust, &config).unwrap()).collect();
            assert!(all.iter_mut().all(stays), "{ip} {trust}");
            // One more: the oldest of the silent ones makes way.
            assert!(all[1].settle());
            let _another = door.arrive(ip, trust, &config).unwrap();
            assert!(!stays(&mut all[0]) && all[1].inside && stays(&mut all[2]));
            assert_eq!(door.0.lock().unwrap().open, 100);
        }
    }

    #[test]
    fn the_crowd_makes_way() {
        let (door, config) = (Door::default(), config(6, 4));
        let mut friend = door.arrive(LAN, false, &config).unwrap();
        let mut crowd: Vec<Place> =
            (0..4).map(|_| door.arrive(HOME, false, &config).unwrap()).collect();
        let mut others: Vec<Place> =
            (0..2).map(|_| door.arrive(LAN, false, &config).unwrap()).collect();
        assert!(stays(&mut friend) && !stays(&mut crowd[0]));
        // When all have finished the handshake, it is full.
        assert!(friend.settle());
        assert!(others.iter_mut().chain(&mut crowd[1..]).all(Place::settle));
        assert!(door.arrive(LAN, false, &config).is_none());
        drop(friend);
        assert!(door.arrive(LAN, false, &config).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn maps_have_an_allowance() {
        let visitors = Visitors::default();
        assert!((0..6).all(|_| visitors.may_bring_maps(Some(HOME), 8)));
        assert!(!visitors.may_bring_maps(Some(HOME), 1));
        assert!(visitors.may_bring_maps(None, 8));
        tokio::time::advance(Duration::from_secs(41)).await;
        assert!(!visitors.may_bring_maps(Some(HOME), 9));
        assert!(visitors.may_bring_maps(Some(HOME), 8));
        // One at a time.
        let turn = visitors.turn(Some(HOME)).await;
        let next = tokio::time::timeout(Duration::from_secs(9), visitors.turn(Some(HOME)));
        assert!(turn.is_some() && next.await.is_err());
        drop(turn);
        assert!(visitors.turn(Some(HOME)).await.is_some());
        assert!(visitors.turn(None).await.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn guests_share_an_allowance_for_guesses() {
        let visitors = Visitors::default();
        let ip = |i: usize| Some(IpAddr::from([9, 9, (i / 256) as u8, i as u8]));
        let guess = |i, guest| {
            let may = visitors.may_try_code(ip(i), guest);
            if may {
                visitors.wrong_code(ip(i), guest);
            }
            may
        };
        // Somebody who comes back as somebody else whenever they are refused.
        let count = |who: std::ops::Range<usize>| {
            who.map(|i| (0..20).filter(|_| guess(i, true)).count()).collect::<Vec<_>>()
        };
        assert_eq!(count(0..7), [12, 12, 12, 12, 12, 1, 1]);
        // More people than are remembered for no reason, and they do not get another turn soon.
        assert!(count(7..CLEANUP * 2).iter().all(|n| *n == 1));
        assert!(count(5..CLEANUP * 2).iter().all(|n| *n == 0));
        // Nobody else is kept out: right codes cost nothing.
        assert!((0..100).all(|_| visitors.may_try_code(ip(9999), true)));
        assert!(!visitors.may_try_code(ip(9), true));
        // Nor does it concern those who have an address of their own.
        assert_eq!((0..20).filter(|_| guess(8888, false)).count(), 12);
        tokio::time::advance(Duration::from_secs(16)).await;
        assert_eq!(count(5..8), [3, 0, 0]);
        tokio::time::advance(Duration::from_secs(601)).await;
        assert_eq!(count(5..11), [12, 12, 12, 12, 12, 1]);
    }

    #[test]
    fn goodbyes_have_their_limits() {
        let goodbyes = Goodbyes::default();
        let ip = |i: usize| IpAddr::from([9, 9, 9, i as u8]);
        let mut all: Vec<_> = (0..100).map_while(|_| goodbyes.begin(ip(0))).collect();
        assert_eq!(all.len(), GOODBYES_PER_ADDRESS);
        // That is no reason to be short with others.
        all.extend((1..100).filter_map(|i| goodbyes.begin(ip(i))));
        assert_eq!(all.len(), GOODBYES);
        all.remove(0);
        all.push(goodbyes.begin(ip(0)).unwrap());
        assert!(goodbyes.begin(ip(200)).is_none());
        drop(all);
        assert!(goodbyes.0.lock().unwrap().is_empty());
    }

    #[test]
    fn visitors_are_forgotten() {
        let visitors = Visitors::default();
        let ip = |i: usize| IpAddr::from([9, 9, (i / 256) as u8, i as u8]);
        let visit = visitors.enter(ip(0), 1).unwrap();
        assert!(visitors.enter(ip(0), 1).is_none());
        for i in 1..CLEANUP * 3 {
            assert!(visitors.may_try_code(Some(ip(i)), i % 2 == 0));
        }
        assert!(visitors.known.lock().unwrap().len() <= CLEANUP);
        drop(visit);
        assert!(visitors.enter(ip(0), 1).is_some());
    }
}
