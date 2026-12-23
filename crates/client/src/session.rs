//! A stay in a room: the connections of everybody on this couch, one interpolated view of the
//! arena, and the prediction of their blobs.
//!
//! Every local player has a [`Link`] of their own to the room, like any other player. All of them
//! are told the same about the world, so the view gets that from only one of them, the *feed*. The
//! others contribute what is private: which inputs have been used and how the blob is doing (for
//! the prediction), and card offers. When the feed goes away, another link takes over where it
//! stopped, which nobody can see: each keeps the last moments of events for that.

use crate::net::{Backend, NONSENSE, NetEvent};
use crate::predict::Predictor;
use crate::view::{Frame, View};
use std::collections::VecDeque;
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::protocol::*;
use tumblefire_core::{DT, TICK_RATE, Vec2};

/// How far back a new feed can fill a gap.
const MEMORY: Tick = 2 * TICK_RATE;

/// Time does not jump further than this; whoever says so is mistaken. Five minutes.
const LEAP: Tick = 300 * TICK_RATE;

/// Every local player knows first about the platforms under their own feet: what has gone further
/// counts.
fn all_crumbles(mut a: Vec<CrumbleState>, b: Vec<CrumbleState>) -> Vec<CrumbleState> {
    let progress = |c: &CrumbleState| (c.gone, std::cmp::Reverse(c.ticks));
    for c in b {
        match a.iter_mut().find(|x| x.index == c.index) {
            Some(x) if progress(x) < progress(&c) => *x = c,
            Some(_) => {}
            None => a.push(c),
        }
    }
    a
}

/// The same for buttons: whoever stands on one knows first.
fn all_plates(mut a: Vec<PlateState>, b: Vec<PlateState>) -> Vec<PlateState> {
    for p in b {
        match a.iter_mut().find(|x| x.index == p.index) {
            Some(x) if (x.down, x.open) < (p.down, p.open) => *x = p,
            Some(_) => {}
            None => a.push(p),
        }
    }
    a
}

/// One local player's connection.
pub struct Link {
    /// Their seat; see [`crate::couch`].
    pub slot: usize,
    net: Box<dyn Backend>,
    /// `None` until `Welcome`.
    pub you: Option<PlayerId>,
    /// Not in rooms that run in this process: those have nothing to predict.
    pub predictor: Option<Predictor>,
    /// Smoothed round trip in milliseconds.
    pub ping: Option<f32>,
    seq: u32,
    /// Plays instead of the person, if asked to.
    autoplay: bool,
    pilot: Option<Autopilot>,
    last_aim: Vec2,
    /// Events for this player only, until their moment is shown.
    private: VecDeque<(Tick, GameEvent)>,
    /// What the feed is expected to have reported, too. Not kept by the feed itself.
    recent: VecDeque<EventBatch>,
    latest: Option<Snapshot>,
    /// The newest moment heard of.
    tick: Tick,
}

pub struct Session {
    links: Vec<Link>,
    /// Seat of the link that the view is fed from.
    feed: Option<usize>,
    /// The last tick it was told about, and everything it was told about that one.
    fed: Option<EventBatch>,
    /// `None` until the first `Welcome`.
    pub view: Option<View>,
    /// Whether to use the predictors.
    pub predict: bool,
    /// The arena at the moment being shown.
    pub frame: Frame,
    /// Seconds since the first `Welcome`.
    pub age: f64,
}

#[expect(clippy::large_enum_variant, reason = "nearly all of them are snapshots")]
pub enum News {
    /// Somebody is in. May come again, if the server had to start over with them. `fresh`: so
    /// did the view.
    Joined { welcome: Box<Welcome>, fresh: bool },
    /// Only from the feed.
    Snapshot(Snapshot),
    /// A request was refused; nothing to worry about.
    Refused(String),
    /// The connection is about to close, for this reason.
    Error(ErrorCode, String),
    /// The link is gone.
    Closed(String),
}

fn is_private(event: &GameEvent) -> bool {
    matches!(event, GameEvent::CardOffered(_))
}

impl Link {
    fn new(slot: usize, net: Box<dyn Backend>, autoplay: bool) -> Self {
        Self {
            slot,
            net,
            you: None,
            predictor: None,
            ping: None,
            seq: 0,
            autoplay,
            pilot: None,
            last_aim: Vec2::ZERO,
            private: VecDeque::new(),
            recent: VecDeque::new(),
            latest: None,
            tick: 0,
        }
    }

    /// Whether something can be from that moment.
    fn believable(&mut self, tick: Tick) -> bool {
        let ok = tick <= self.tick.saturating_add(LEAP);
        if ok {
            self.tick = self.tick.max(tick);
        }
        ok
    }

    fn send(&mut self, msg: ClientMsg) {
        if let (ClientMsg::Input(input), Some(predictor)) = (&msg, &mut self.predictor) {
            predictor.input(*input);
        }
        if let ClientMsg::Input(input) = &msg {
            self.last_aim = input.aim.get();
        }
        self.net.send(msg);
    }
}

impl Session {
    /// With the link of the first player.
    pub fn new(slot: usize, net: Box<dyn Backend>, autoplay: bool) -> Self {
        Self {
            links: vec![Link::new(slot, net, autoplay)],
            feed: None,
            fed: None,
            view: None,
            predict: true,
            frame: Frame::default(),
            age: 0.0,
        }
    }

    // ---------------------------------------------------------------- links

    pub fn add(&mut self, slot: usize, net: Box<dyn Backend>, autoplay: bool) {
        self.remove(slot);
        self.links.push(Link::new(slot, net, autoplay));
        self.links.sort_by_key(|l| l.slot);
    }

    /// Hangs up for somebody. The others do not notice.
    pub fn remove(&mut self, slot: usize) {
        self.links.retain(|l| l.slot != slot);
        if self.feed == Some(slot) {
            self.promote();
        }
        self.list_locals();
    }

    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.iter()
    }
    fn link(&mut self, slot: usize) -> Option<&mut Link> {
        self.links.iter_mut().find(|l| l.slot == slot)
    }
    pub fn id_of(&self, slot: usize) -> Option<PlayerId> {
        self.links.iter().find(|l| l.slot == slot)?.you
    }
    /// Whether anybody is in the room.
    pub fn is_in(&self) -> bool {
        self.links.iter().any(|l| l.you.is_some())
    }

    fn list_locals(&mut self) {
        if let Some(view) = &mut self.view {
            view.locals = self.links.iter().filter_map(|l| l.you).collect();
        }
    }

    /// Lets another link feed the view, if there is one.
    fn promote(&mut self) {
        self.feed = None;
        let Some(link) = self.links.iter_mut().find(|l| l.you.is_some()) else { return };
        self.feed = Some(link.slot);
        let recent = std::mem::take(&mut link.recent);
        let latest = link.latest.take();
        for batch in recent {
            self.show_later(batch);
        }
        if let (Some(view), Some(latest)) = (&mut self.view, latest) {
            view.push_snapshot(latest);
        }
    }

    pub fn send(&mut self, slot: usize, msg: ClientMsg) {
        if let Some(link) = self.link(slot) {
            link.send(msg);
        }
    }
    pub fn shut_down(&mut self) {
        // All at once, since each of them may take a moment.
        self.links.iter_mut().for_each(|l| l.net.send(ClientMsg::Leave));
        self.links.iter_mut().for_each(|l| l.net.shut_down());
    }

    // ---------------------------------------------------------------- messages

    /// Fetches messages. Snapshots and events go into the view.
    pub fn poll(&mut self, dt: f64) -> Vec<(usize, News)> {
        let mut news = vec![];
        let slots: Vec<usize> = self.links.iter().map(|l| l.slot).collect();
        for slot in slots {
            let Some(link) = self.link(slot) else { continue };
            for event in link.net.poll(dt) {
                if self.link(slot).is_none() {
                    break;
                }
                match event {
                    NetEvent::Message(msg) => {
                        news.extend(self.hear(slot, msg).map(|n| (slot, n)));
                    }
                    NetEvent::Latency(ms) => {
                        let ping = &mut self.link(slot).expect("just polled").ping;
                        *ping = Some(ping.map_or(ms, |p| p + (ms - p) * 0.3));
                    }
                    NetEvent::Closed(reason) => {
                        self.remove(slot);
                        news.push((slot, News::Closed(reason)));
                        break;
                    }
                }
            }
        }
        news
    }

    fn hear(&mut self, slot: usize, msg: ServerMsg) -> Option<News> {
        let feeding = self.feed == Some(slot);
        if !msg.is_sane() {
            self.remove(slot);
            return Some(News::Closed(NONSENSE.into()));
        }
        let link = self.link(slot)?;
        if let Some(pilot) = &mut link.pilot {
            pilot.observe(&msg);
        }
        match msg {
            ServerMsg::Welcome(welcome) => {
                link.pilot = link.autoplay.then(|| {
                    let seed = welcome.tick as u64 ^ ((slot as u64) << 32);
                    Autopilot::new(&welcome, BotLevel::Medium, seed)
                });
                let remote = link.net.now().is_none();
                link.predictor = remote.then(|| {
                    let mut predictor = Predictor::new(&welcome);
                    predictor.shots.seat = slot;
                    predictor
                });
                link.you = Some(welcome.you);
                link.private.clear();
                link.recent.clear();
                link.latest = None;
                link.tick = welcome.tick;
                let fresh = feeding || self.feed.is_none();
                if fresh {
                    self.feed = Some(slot);
                    self.fed = None;
                    self.view = Some(View::new((*welcome).clone()));
                }
                self.list_locals();
                return Some(News::Joined { welcome, fresh });
            }
            ServerMsg::Snapshot(snapshot) => {
                if link.you.is_none() || !link.believable(snapshot.tick) {
                    return None;
                }
                if let Some(predictor) = &mut link.predictor {
                    predictor.snapshot(&snapshot);
                }
                if !feeding {
                    link.latest = Some(snapshot);
                    return None;
                }
                self.view.as_mut()?.push_snapshot(snapshot.clone());
                return Some(News::Snapshot(snapshot));
            }
            ServerMsg::Events(mut batch) => {
                if link.you.is_none() || !link.believable(batch.tick) {
                    return None;
                }
                if let Some(predictor) = &mut link.predictor {
                    predictor.observe(&batch);
                }
                let tick = batch.tick;
                let private = batch.events.extract_if(.., |e| is_private(e));
                link.private.extend(private.map(|e| (tick, e)));
                if batch.events.is_empty() {
                    return None;
                }
                if feeding {
                    self.show_later(batch);
                } else {
                    while link.recent.front().is_some_and(|b| b.tick + MEMORY < tick) {
                        link.recent.pop_front();
                    }
                    link.recent.push_back(batch);
                }
            }
            ServerMsg::Pong { .. } | ServerMsg::RoomList(_) => {}
            ServerMsg::Error { code: ErrorCode::BadRequest, message } => {
                return Some(News::Refused(message));
            }
            ServerMsg::Error { code, message } => return Some(News::Error(code, message)),
        }
        None
    }

    /// Hands events to the view, except for what the local players have already seen their blobs
    /// do, and what has been reported already: a new feed may be ahead of the old one, or behind.
    fn show_later(&mut self, mut batch: EventBatch) {
        match &mut self.fed {
            Some(fed) if batch.tick < fed.tick => return,
            Some(fed) if batch.tick == fed.tick => {
                batch.events.retain(|e| !fed.events.contains(e));
                fed.events.extend_from_slice(&batch.events);
            }
            fed => *fed = Some(batch.clone()),
        }
        for link in &mut self.links {
            if let Some(predictor) = &mut link.predictor {
                predictor.strip(&mut batch);
            }
        }
        if let Some(view) = &mut self.view {
            view.push_events(batch);
        }
    }

    // ---------------------------------------------------------------- picture

    /// Moves the shown moment forward. Returns the events it passed.
    pub fn advance(&mut self, dt: f64) -> Vec<GameEvent> {
        let Some(view) = &mut self.view else { return vec![] };
        self.age += dt;
        let feed = self.feed;
        let now = self.links.iter().find(|l| Some(l.slot) == feed).and_then(|l| l.net.now());
        let mut events = view.advance(dt, now);
        self.frame = view.frame();
        for link in &mut self.links {
            if let Some(predictor) = &mut link.predictor {
                predictor.enable(self.predict);
                predictor.advance(dt);
                if Some(link.slot) == feed {
                    predictor.set_present(&mut self.frame, view);
                }
            }
        }
        for link in &mut self.links {
            if let Some(predictor) = &mut link.predictor {
                predictor.apply(&mut self.frame, view, dt);
                events.extend(predictor.take_events());
            }
        }
        let crumbles = self.links.iter().filter_map(|l| l.predictor.as_ref()?.crumbles());
        if let Some(all) = crumbles.map(<[_]>::to_vec).reduce(all_crumbles) {
            self.frame.crumbles = all;
        }
        let plates = self.links.iter().filter_map(|l| l.predictor.as_ref()?.plates());
        if let Some(all) = plates.map(<[_]>::to_vec).reduce(all_plates) {
            self.frame.plates = all;
        }
        events
    }

    /// Events meant for one local player, by seat, whose moment has come. Call after
    /// [`Session::advance`], which has the public ones.
    pub fn take_private(&mut self) -> Vec<(usize, GameEvent)> {
        let Some(shown) = self.view.as_ref().map(View::shown_tick) else { return vec![] };
        let mut out = vec![];
        for link in &mut self.links {
            while let Some((_, event)) = link.private.pop_front_if(|e| e.0 as f64 <= shown) {
                out.push((link.slot, event));
            }
        }
        out
    }

    /// Lets the autopilots make their moves. Call at the simulation rate.
    pub fn autoplay(&mut self) {
        for link in &mut self.links {
            let messages = link.pilot.as_mut().map(|p| p.act());
            messages.into_iter().flatten().for_each(|msg| link.send(msg));
        }
    }

    /// The number for the next input frame.
    pub fn next_seq(&mut self, slot: usize) -> u32 {
        self.link(slot).map_or(0, |link| {
            link.seq += 1;
            link.seq
        })
    }
    /// Where somebody aimed last.
    pub fn last_aim(&self, slot: usize) -> Vec2 {
        self.links.iter().find(|l| l.slot == slot).map_or(Vec2::ZERO, |l| l.last_aim)
    }

    /// How connections and predictions are doing, in a few words.
    pub fn diagnosis(&self) -> String {
        let behind = self.view.as_ref().map_or(0.0, |v| v.behind()) * DT as f64 * 1000.0;
        let mut out = format!("others {behind:.0} ms behind the newest snapshot");
        for link in &self.links {
            let ping = link.ping.map_or("-".into(), |p| format!("{p:.0}"));
            let feed = if self.feed == Some(link.slot) { ", feeding" } else { "" };
            out += &format!("\nP{}{feed}: ping {ping} ms", link.slot + 1);
            let Some(p) = &link.predictor else { continue };
            let ahead = p.ahead().map_or("-".into(), |t| format!("{:.0}", t * DT as f64 * 1000.0));
            let d = p.stats;
            out += &format!(
                ", {ahead} ms ahead{}, corrected by {:.3} m (lately up to {:.2} m), \
                 {} ticks replayed in {:.2} ms",
                if p.trusted() { "" } else { " (NOT TRUSTED)" },
                d.correction,
                d.worst,
                d.replayed,
                d.micros / 1000.0,
            );
        }
        out
    }

    /// Where somebody's blob is shown (or was last).
    pub fn position(&self, slot: usize) -> Vec2 {
        let id = self.id_of(slot);
        self.frame.players.iter().find(|p| Some(p.state.id) == id).map_or(Vec2::ZERO, |p| p.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{Lag, Laggy};
    use std::cell::RefCell;
    use std::rc::Rc;
    use tumblefire_core::room::{Room, RoomConfig, Timing};

    /// A room behind some wires that need not be equally long.
    struct House {
        room: Room,
        /// Connections that the server has cut.
        cut: Vec<PlayerId>,
    }
    struct Guest {
        house: Rc<RefCell<House>>,
        me: PlayerId,
        out: Rc<RefCell<Vec<NetEvent>>>,
    }
    impl Backend for Guest {
        fn send(&mut self, msg: ClientMsg) {
            self.house.borrow_mut().room.handle_msg(self.me, msg);
        }
        fn poll(&mut self, _: f64) -> Vec<NetEvent> {
            std::mem::take(&mut self.out.borrow_mut())
        }
    }
    impl Drop for Guest {
        fn drop(&mut self) {
            let house = &mut *self.house.borrow_mut();
            house.room.leave(self.me);
            house.cut.push(self.me);
        }
    }

    struct Server {
        house: Rc<RefCell<House>>,
        guests: Vec<(PlayerId, Rc<RefCell<Vec<NetEvent>>>)>,
    }
    impl Server {
        fn new(timing: Timing) -> Self {
            let config = RoomConfig { bot_fill: 5, seed: 3, timing, ..Default::default() };
            let house = House { room: Room::new(config), cut: vec![] };
            Self { house: Rc::new(RefCell::new(house)), guests: vec![] }
        }
        fn join(&mut self, lag: &str) -> Box<dyn Backend> {
            let me = self.house.borrow_mut().room.join("X", PlayerLook::default()).unwrap();
            let out = Rc::default();
            self.guests.push((me, Rc::clone(&out)));
            let guest = Guest { house: self.house.clone(), me, out };
            Box::new(Laggy::new(Box::new(guest), Lag::parse(lag).unwrap()))
        }
        fn tick(&mut self) -> Vec<GameEvent> {
            let house = &mut *self.house.borrow_mut();
            self.guests.retain(|g| !house.cut.contains(&g.0));
            house.room.tick();
            for (id, out) in &self.guests {
                let mut out = out.borrow_mut();
                let messages = house.room.drain_outbox(*id);
                out.extend(messages.into_iter().map(NetEvent::Message));
                if house.room.snapshot_due() {
                    let s = house.room.snapshot_for(*id);
                    out.push(NetEvent::Message(ServerMsg::Snapshot(s)));
                }
            }
            house.room.last_events().to_vec()
        }
    }

    /// Everybody's deeds, without the ones that predictions time differently, plus who joined.
    fn told(events: &[GameEvent]) -> Vec<GameEvent> {
        let public = |e: &&GameEvent| {
            matches!(
                e,
                GameEvent::Died { .. }
                    | GameEvent::PlayerJoined(_)
                    | GameEvent::PlayerLeft { .. }
                    | GameEvent::CardPicked { .. }
                    | GameEvent::PhaseChanged(_)
                    | GameEvent::BulletHit { .. }
                    | GameEvent::ShotFired { .. }
            )
        };
        events.iter().filter(public).cloned().collect()
    }

    fn step(server: &mut Server, session: &mut Session) -> (Vec<GameEvent>, Vec<GameEvent>) {
        session.autoplay();
        let real = server.tick();
        session.poll(DT as f64);
        (told(&real), told(&session.advance(DT as f64)))
    }

    /// The first player leaves in the middle of everything: what is on screen goes on as if
    /// nothing had happened.
    #[test]
    fn a_new_feed_takes_over_without_a_hitch() {
        // The new one is told about things earlier, or later.
        for lags in [["60,10", "20,5", "30"], ["20", "90,20", "40"]] {
            let mut server = Server::new(Timing::default());
            let mut session = Session::new(0, server.join(lags[0]), true);
            session.predict = false;
            let (mut real, mut shown) = (vec![], vec![]);
            let mut last = 0.0;
            for tick in 0..2400 {
                match tick {
                    60 => session.add(1, server.join(lags[1]), true),
                    90 => session.add(2, server.join(lags[2]), true),
                    900 => session.remove(0),
                    _ => {}
                }
                if tick == 1500 {
                    session.remove(1);
                }
                let (r, s) = step(&mut server, &mut session);
                real.extend(r);
                shown.extend(s);
                if tick > 120 {
                    let now = session.view.as_ref().unwrap().shown_tick();
                    assert!((0.0..3.0).contains(&(now - last)), "{} at {tick}", now - last);
                }
                last = session.view.as_ref().map_or(0.0, View::shown_tick);
            }
            assert_eq!(session.feed, Some(2));
            // Compare what happened with what was shown, apart from both ends.
            let first = shown.iter().find(|e| !matches!(e, GameEvent::PlayerJoined(_)));
            let skip = real.iter().position(|e| first == Some(e)).unwrap();
            let shots = |v: &[GameEvent]| -> Vec<GameEvent> {
                let shot = |e: &&GameEvent| matches!(e, GameEvent::ShotFired { .. });
                v.iter().filter(shot).cloned().collect()
            };
            // The room does not list who came or left between two ticks.
            let came = |e: &&GameEvent| matches!(e, GameEvent::PlayerJoined(e) if !e.bot);
            let joined = |e: &&GameEvent| {
                matches!(e, GameEvent::PlayerJoined(_) | GameEvent::PlayerLeft { .. })
            };
            assert_eq!(shown.iter().filter(came).count(), 2);
            let rest = |v: &[GameEvent]| -> Vec<GameEvent> {
                let shot = |e: &&GameEvent| !matches!(e, GameEvent::ShotFired { .. });
                v.iter().filter(|e| shot(e) && !joined(e)).cloned().collect()
            };
            let (r, s) = (rest(&real[skip..]), rest(&shown));
            assert!(s.len() > 60, "{}", s.len());
            let same = r.iter().zip(&s).take_while(|(r, s)| r == s).count();
            assert!(same == s.len(), "{same}: {:?} {:?}", &r[same..][..4], &s[same..][..4]);
            // Those of the local players may have been shown ahead of time, but only once.
            let (r, s) = (shots(&real[skip..]).len(), shots(&shown).len());
            assert!(s > 50 && r >= s && r < s + 12, "{r} {s}");
        }
    }

    /// Three on one couch, on different wires: all blobs are predicted.
    #[test]
    fn everybody_is_predicted() {
        let timing = Timing { warmup_grace: 100_000.0, ..Default::default() };
        let mut server = Server::new(timing);
        let mut session = Session::new(0, server.join("80,20"), true);
        session.add(1, server.join("80,20"), true);
        session.add(3, server.join("50,10"), true);
        let (mut trusted, mut n) = (0, 0);
        let mut deeds = std::collections::BTreeMap::<_, i32>::new();
        for tick in 0..1200 {
            session.autoplay();
            let count = |deeds: &mut std::collections::BTreeMap<_, i32>, events, by| {
                for e in events {
                    if let GameEvent::ShotFired { id, .. } | GameEvent::PulseUsed { id, .. } = e {
                        *deeds.entry(id).or_default() += by;
                    }
                }
            };
            count(&mut deeds, server.tick(), 1);
            session.poll(DT as f64);
            count(&mut deeds, session.advance(DT as f64), -1);
            // Trails and the like go by the number.
            let mut ids: Vec<_> = session.frame.bullets.iter().map(|b| b.state.id).collect();
            ids.sort_unstable();
            assert!(ids.windows(2).all(|w| w[0] != w[1]), "{ids:?}");
            if tick > 120 {
                n += session.links.len();
                let good = |l: &&Link| l.predictor.as_ref().is_some_and(|p| p.trusted());
                trusted += session.links.iter().filter(good).count();
                assert!(
                    session.links.iter().all(|l| l.predictor.as_ref().unwrap().ahead() > Some(2.0))
                );
            }
        }
        assert!(trusted * 10 > n * 9, "{trusted} of {n}");
        assert_eq!(session.view.as_ref().unwrap().locals.len(), 3);
        // Nothing is shown twice, or missing (apart from the last moments).
        for (id, missing) in deeds {
            assert!((-3..=6).contains(&missing), "{missing} for {id}");
        }
    }

    #[test]
    fn everybodys_crumbling_platforms_count() {
        let c = |index, gone, ticks| CrumbleState { index, gone, ticks };
        let a = vec![c(1, false, 20), c(2, true, 50)];
        let b = vec![c(1, false, 9), c(2, false, 1), c(3, false, 30)];
        let all = vec![c(1, false, 9), c(2, true, 50), c(3, false, 30)];
        assert_eq!(all_crumbles(a, b), all);
    }

    /// Arenas that would break the simulation, or that there would be no end to drawing, are not
    /// let in, whichever way they come.
    #[test]
    fn impossible_arenas_end_the_connection() {
        let beam = BeamDef {
            from: Vec2 { x: -9.0, y: 0.0 },
            to: Vec2 { x: 9.0, y: f32::NAN },
            on: 1.0,
            off: 0.0,
            phase: 0.0,
            spin: 0.0,
            damage: 9.0,
        };
        let bad = |map: &MapInstance| {
            let mut map = map.clone();
            map.def.beams.push(beam);
            map
        };
        let mut crate_ = PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), Vec2::ZERO);
        crate_.pos.x = f32::INFINITY;
        // Its outline is too long for steps of a pixel to make a difference.
        let hill = HillZone { pos: Vec2::ZERO, half: Vec2 { x: 1e30, y: 1e30 } };
        for way in 0..8 {
            let mut server = Server::new(Timing::default());
            let mut session = Session::new(0, server.join("0"), true);
            let mut news = vec![];
            for tick in 0..60 {
                if tick == 30 {
                    let mut welcome = server.house.borrow().room.welcome_for(0);
                    let tick = welcome.tick;
                    let events = |e| ServerMsg::Events(EventBatch { tick, events: vec![e] });
                    let msg = match way {
                        0 => {
                            welcome.map = bad(&welcome.map);
                            ServerMsg::Welcome(Box::new(welcome))
                        }
                        1 => {
                            welcome.extra_props.push((900, crate_.clone()));
                            ServerMsg::Welcome(Box::new(welcome))
                        }
                        2 => events(GameEvent::MapChanged(Box::new(bad(&welcome.map)))),
                        3 => events(GameEvent::PropSpawned { id: 900, def: crate_.clone() }),
                        4 => {
                            welcome.setup.hill = Some(hill);
                            ServerMsg::Welcome(Box::new(welcome))
                        }
                        5 => {
                            let setup = RoundSetup { hill: Some(hill), ..welcome.setup };
                            events(GameEvent::RoundSetup(Box::new(setup)))
                        }
                        6 => {
                            welcome.settings.custom_maps.push(bad(&welcome.map).def);
                            ServerMsg::Welcome(Box::new(welcome))
                        }
                        _ => {
                            welcome.settings.custom_maps.push(bad(&welcome.map).def);
                            events(GameEvent::SettingsChanged(welcome.settings))
                        }
                    };
                    server.guests[0].1.borrow_mut().push(NetEvent::Message(msg));
                }
                session.autoplay();
                server.tick();
                news.extend(session.poll(DT as f64));
                session.advance(DT as f64);
                assert_eq!(session.links.len(), (tick < 30) as usize, "{way} at {tick}");
            }
            let closed = news.iter().filter(|n| matches!(n, (0, News::Closed(_)))).count();
            assert_eq!(closed, 1, "{way}");
        }
    }

    /// Nonsense from the server must not end the game.
    #[test]
    fn impossible_ticks_are_ignored() {
        let mut server = Server::new(Timing::default());
        let mut session = Session::new(0, server.join("0"), true);
        for tick in 0..200 {
            if tick == 100 {
                let snapshot = Snapshot { tick: u32::MAX - 3, ack_seq: 1, ..Default::default() };
                let batch = EventBatch { tick: u32::MAX, events: vec![GameEvent::SuddenDeath] };
                let mut out = server.guests[0].1.borrow_mut();
                out.push(NetEvent::Message(ServerMsg::Snapshot(snapshot.clone())));
                out.push(NetEvent::Message(ServerMsg::Events(batch)));
                drop(out);
                // Even if it gets through.
                let predictor = session.links[0].predictor.as_mut().unwrap();
                let mut lost = Predictor::new(&server.house.borrow().room.welcome_for(0));
                lost.snapshot(&snapshot);
                lost.input(InputFrame::default());
                lost.advance(0.1);
                assert!(predictor.trusted());
            }
            step(&mut server, &mut session);
        }
        assert!(session.view.as_ref().unwrap().shown_tick() < 300.0);
        assert!(session.links[0].predictor.as_ref().unwrap().trusted());
    }

    /// Offers reach whom they are for, and not before the picks begin on screen.
    #[test]
    fn offers_are_private() {
        let timing = Timing { sudden_death_after: 2.0, closing: 4.0, ..Default::default() };
        let mut server = Server::new(timing);
        let mut session = Session::new(0, server.join("40,10"), true);
        session.add(1, server.join("90,10"), true);
        session.add(2, server.join("0"), true);
        let mut offers = [0; 3];
        for _ in 0..60 * 60 {
            step(&mut server, &mut session);
            for (slot, event) in session.take_private() {
                let GameEvent::CardOffered(offer) = event else { panic!("{event:?}") };
                offers[slot] += 1;
                let phase = session.view.as_ref().unwrap().phase.phase;
                assert!(offer.catch_up || phase == Phase::CardPick, "{phase:?}");
            }
        }
        assert!(offers.iter().all(|n| *n > 0), "{offers:?}");
        let view = session.view.as_ref().unwrap();
        assert!(view.locals.iter().any(|id| !view.roster[id].cards.is_empty()));
    }
}
