//! How the game feels, in numbers: a real room behind a pretended link, a real [`Session`] in
//! front of it, scripted players, and a comparison of what is shown with what was true.
//!
//! `cargo test -p tumblefire-client feel_report -- --ignored --nocapture` prints everything.

use crate::net::{Backend, Lag, Laggy, NetEvent};
use crate::predict::Predictor;
use crate::session::Session;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use tumblefire_core::cards::CARDS;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig, Timing};
use tumblefire_core::{DT, Vec2, maps};

/// What a scripted player does on a tick.
#[derive(Clone, Copy, Default)]
struct Move {
    axis: f32,
    buttons: Buttons,
    aim: Vec2,
}

fn roll(axis: f32) -> Move {
    Move { axis, aim: vec2(0.0, -8.0), ..Default::default() }
}
impl Move {
    fn press(mut self, buttons: Buttons, when: bool) -> Self {
        self.buttons.set(buttons, when);
        self
    }
    fn aim(mut self, at: Vec2) -> Self {
        self.aim = at;
        self
    }
    fn input(self, seq: u32) -> InputFrame {
        InputFrame::new(seq, self.axis, self.aim, self.buttons)
    }
}

type Script = fn(Tick) -> Move;

struct World {
    room: Room,
    me: PlayerId,
    other: Option<(PlayerId, Script)>,
    backlog: f64,
    /// Ticks between snapshots.
    every: u32,
    /// Where the player really was after each tick (`None`: dead), and the input used for it.
    truth: BTreeMap<Tick, (Option<Vec2>, u32)>,
    /// When somebody else interfered: hits, blasts, pulses.
    knocks: Vec<Tick>,
    /// What the player's blob did.
    deeds: Vec<GameEvent>,
    bytes: usize,
}

/// Things that follow from the player's own input.
fn is_deed(event: &GameEvent, me: PlayerId) -> bool {
    match *event {
        GameEvent::ShotFired { id, .. }
        | GameEvent::Jumped { id, .. }
        | GameEvent::PulseUsed { id, .. }
        | GameEvent::DryFire { id }
        | GameEvent::ReloadStarted { id, .. } => id == me,
        _ => false,
    }
}

struct Server(Rc<RefCell<World>>);

impl Backend for Server {
    fn send(&mut self, msg: ClientMsg) {
        let w = &mut *self.0.borrow_mut();
        w.room.handle_msg(w.me, msg);
    }
    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        let w = &mut *self.0.borrow_mut();
        let mut out = vec![];
        w.backlog += dt;
        while w.backlog >= DT as f64 {
            w.backlog -= DT as f64;
            let tick = w.room.sim().tick() + 1;
            if let Some((id, script)) = w.other {
                w.room.handle_msg(id, ClientMsg::Input(script(tick).input(tick)));
            }
            w.room.tick();
            let snapshot = w.room.snapshot_for(w.me);
            let alive = w.room.sim().blobs()[&w.me].alive();
            let pos = w.room.sim().blob_pos(w.me).filter(|_| alive);
            w.truth.insert(tick, (pos, snapshot.ack_seq));
            let near = |at: QVec, r: f32| pos.is_some_and(|p| p.distance(at.get()) < r);
            let knocked = |e: &GameEvent| match *e {
                GameEvent::Damaged { id, .. } | GameEvent::ShieldHit { id, .. } => id == w.me,
                GameEvent::BulletHit { target: HitTarget::Player(id), .. } => id == w.me,
                GameEvent::Explosion { pos, .. } => near(pos, 5.0),
                GameEvent::PulseUsed { id, pos, .. } => id != w.me && near(pos, 4.0),
                // Nobody can know in advance where that will be.
                GameEvent::Spawned { id, .. } => id == w.me,
                GameEvent::Yanked { id, .. } => id == w.me,
                GameEvent::Swapped { a, b, .. } => a == w.me || b == w.me,
                _ => false,
            };
            if w.room.last_events().iter().any(knocked) {
                w.knocks.push(tick);
            }
            let me = w.me;
            let deeds = w.room.last_events().iter().filter(|e| is_deed(e, me));
            w.deeds.extend(deeds.cloned());
            out.extend(w.room.drain_outbox(w.me));
            if tick.is_multiple_of(w.every) {
                out.push(ServerMsg::Snapshot(snapshot));
            }
        }
        w.bytes += out.iter().map(|m| encode(m).len()).sum::<usize>();
        out.into_iter().map(NetEvent::Message).collect()
    }
}

#[derive(Clone)]
struct Case {
    name: String,
    map: MapDef,
    /// `None`: a bot plays.
    script: Option<Script>,
    other: Option<Script>,
    bots: u8,
    cards: Vec<&'static str>,
    /// Those of the other player.
    their_cards: Vec<&'static str>,
    /// In a team game, with the other player on the same side. Somebody idle is on the other one.
    allies: bool,
    seconds: f64,
}

/// One rendered frame.
struct Shown {
    pos: Vec2,
    /// The tick that position claims to be from.
    tick: f64,
    /// Newest input sent, and the time since.
    seq: u32,
    since: f64,
    predicted: bool,
    /// The player's own, and how fast they are.
    bullets: Vec<(Vec2, f32)>,
    /// Somebody else.
    other: Option<Vec2>,
}

struct Played {
    /// Median time to digest a snapshot, microseconds. (Not the mean, which says more about what
    /// else the machine is doing.)
    micros: f32,
    /// Ticks simulated again per snapshot: 95%, max.
    replayed: [f32; 2],
    /// Ticks simulated by the client per tick of the game, all in all.
    steps: f32,
    /// How far behind the newest snapshot the rest of the arena is, in ticks, per frame.
    behind: Vec<f64>,
    shown: Vec<Option<Shown>>,
    truth: BTreeMap<Tick, (Option<Vec2>, u32)>,
    knocks: Vec<Tick>,
    /// What the player's blob did, as shown and in truth.
    deeds: [Vec<GameEvent>; 2],
    /// Ticks for which the consequences of a knock are unknown or being smoothed over.
    shock: f64,
    dt: f64,
    bytes_per_second: f64,
}

#[derive(Clone, Copy)]
struct Link {
    lag: Lag,
    every: u32,
    fps: f64,
    predict: bool,
}

fn link(lag: &str) -> Link {
    Link { lag: Lag::parse(lag).unwrap(), every: 2, fps: 60.0, predict: true }
}

fn predictor(session: &Session) -> Option<&Predictor> {
    session.links().next()?.predictor.as_ref()
}

fn play(case: &Case, link: Link) -> Played {
    let timing = Timing { warmup_grace: 100_000.0, ..Default::default() };
    let config = RoomConfig {
        bot_fill: case.bots,
        maps: vec![case.map.clone()],
        timing,
        seed: 7,
        teams: if case.allies { 2 } else { 0 },
        ..Default::default()
    };
    let mut room = Room::new(config);
    let me = room.join("Me", PlayerLook::default()).unwrap();
    if case.allies {
        room.join("Idle", PlayerLook::default()).unwrap();
    }
    let other =
        case.other.map(|script| (room.join("Other", PlayerLook::default()).unwrap(), script));
    if let Some((other, _)) = other.filter(|_| case.allies) {
        assert!(room.sim().truce.allies(me, other));
    }
    let mine = case.cards.iter().map(|name| (me, name));
    let theirs = other.iter().flat_map(|o| case.their_cards.iter().map(|name| (o.0, name)));
    for (id, name) in mine.chain(theirs) {
        let card = CARDS.iter().find(|c| c.name == *name).expect("card name").id;
        room.grant_card(id, card, false);
    }
    let world = Rc::new(RefCell::new(World {
        room,
        me,
        other,
        backlog: 0.0,
        every: link.every,
        truth: BTreeMap::new(),
        knocks: vec![],
        deeds: vec![],
        bytes: 0,
    }));
    let net = Laggy::new(Box::new(Server(world.clone())), link.lag);
    let mut session = Session::new(0, Box::new(net), case.script.is_none());
    session.predict = link.predict;

    // The frames do not line up with the server's ticks.
    let dt = 1.0 / link.fps;
    let mut physics = 0.4 * DT as f64;
    let mut shown = vec![];
    let mut seq = 0;
    let (mut micros, mut replayed, mut steps) = (vec![], vec![], 0);
    let mut behind = vec![];
    let mut deeds = vec![];
    for _ in 0..(case.seconds * link.fps) as u32 {
        physics += dt;
        while physics >= DT as f64 {
            physics -= DT as f64;
            if session.view.is_none() {
                continue;
            }
            seq += 1;
            match case.script {
                None => session.autoplay(),
                Some(script) => session.send(0, ClientMsg::Input(script(seq).input(seq))),
            }
        }
        session.poll(dt);
        deeds.extend(session.advance(dt).into_iter().filter(|e| is_deed(e, me)));
        let alive = || session.frame.players.iter().filter(|p| p.state.alive());
        let mine = alive().find(|p| p.state.id == me);
        let other = alive().find(|p| p.state.id != me).map(|p| p.pos);
        shown.push(mine.map(|p| {
            Shown {
                pos: p.pos,
                tick: session.frame.own_tick,
                seq,
                since: physics / DT as f64,
                other,
                predicted: predictor(&session).is_some_and(|p| p.trusted()),
                bullets: session
                    .frame
                    .bullets
                    .iter()
                    .filter(|b| b.state.owner == me)
                    .map(|b| (b.pos, b.state.vel.get().length()))
                    .collect(),
            }
        }));
        behind.extend(session.view.as_ref().map(|v| v.behind()));
        if let Some(p) = predictor(&session) {
            micros.push(p.stats.micros);
            replayed.push(p.stats.replayed as f32);
            steps = p.stats.steps;
        }
    }
    micros.sort_by(f32::total_cmp);
    let [_, often, _, most] = percentiles(replayed);
    let mut w = world.borrow_mut();
    Played {
        micros: micros.get(micros.len() / 2).copied().unwrap_or(0.0),
        replayed: [often, most],
        steps: steps as f32 / w.truth.len().max(1) as f32,
        behind,
        shown,
        truth: std::mem::take(&mut w.truth),
        knocks: std::mem::take(&mut w.knocks),
        deeds: [deeds, std::mem::take(&mut w.deeds)],
        shock: (2.0 * link.lag.one_way + 2.0 * link.lag.jitter + 200.0) * 0.06,
        dt,
        bytes_per_second: w.bytes as f64 / case.seconds,
    }
}

/// Distances in metres.
#[derive(Clone, Copy, Debug, Default)]
struct Feel {
    /// Between the blob shown and the true one at the tick it claims to show: mean, 95%, max.
    error: [f32; 3],
    /// The same, except while recovering from a knock.
    calm: [f32; 3],
    /// Between the blob shown and what the latest input will have made of it: how far the
    /// picture trails behind the player's hands.
    trail: [f32; 3],
    /// Movement in one frame that did not really happen: 99%, max.
    jerk: [f32; 2],
}

fn percentiles(mut v: Vec<f32>) -> [f32; 4] {
    v.sort_by(f32::total_cmp);
    let at = |p: f32| v.get(((v.len() as f32 - 1.0).max(0.0) * p) as usize).copied().unwrap_or(0.0);
    [v.iter().sum::<f32>() / v.len().max(1) as f32, at(0.95), at(0.99), at(1.0)]
}

impl Played {
    fn true_at(&self, tick: f64) -> Option<Vec2> {
        let at = |t: f64| self.truth.get(&(t as Tick))?.0;
        let (a, b) = (at(tick.floor())?, at(tick.floor() + 1.0)?);
        (a.distance(b) < 2.0).then(|| a.lerp(b, tick.fract() as f32))
    }

    fn feel(&self) -> Feel {
        let mut applied = BTreeMap::new();
        for (&tick, &(_, seq)) in &self.truth {
            applied.entry(seq).or_insert(tick);
        }
        let [mut error, mut calm, mut trail, mut jerk] = [(); 4].map(|_| vec![]);
        let mut last: Option<(Vec2, usize)> = None;
        // The first two seconds are for finding the rhythm.
        for (i, s) in self.shown.iter().enumerate().skip((2.0 / self.dt) as usize) {
            let Some(s) = s else { continue };
            if let Some(truth) = self.true_at(s.tick) {
                let off = s.pos - truth;
                error.push(off.length());
                let since = |k: &Tick| s.tick - *k as f64;
                if !self.knocks.iter().any(|k| (-1.0..self.shock).contains(&since(k))) {
                    calm.push(off.length());
                }
                if let Some((before, at)) = last
                    && at + 1 == i
                {
                    jerk.push(off.distance(before));
                }
                last = Some((off, i));
            }
            let tick = applied.range(s.seq..).next().map(|a| *a.1 as f64);
            if let Some(truth) = tick.and_then(|t| self.true_at(t - 1.0 + s.since)) {
                trail.push(s.pos.distance(truth));
            }
        }
        let [e, c, t, j] = [error, calm, trail, jerk].map(percentiles);
        Feel {
            error: [e[0], e[1], e[3]],
            calm: [c[0], c[1], c[3]],
            trail: [t[0], t[1], t[3]],
            jerk: [j[2], j[3]],
        }
    }

    /// Share of the frames in which the blob is there.
    fn share(&self, f: impl Fn(&Shown) -> bool) -> f32 {
        let there = self.shown.iter().flatten().count().max(1);
        self.shown.iter().flatten().filter(|s| f(s)).count() as f32 / there as f32
    }

    /// Milliseconds from the frame that read input number `seq` to the first one that shows the
    /// blob somewhere else.
    fn reaction(&self, seq: u32) -> f64 {
        let at = self.shown.iter().position(|s| s.as_ref().is_some_and(|s| s.seq >= seq)).unwrap();
        let rest = self.shown[at - 1].as_ref().unwrap().pos;
        let moved = |s: &Option<Shown>| s.as_ref().is_some_and(|s| s.pos.distance(rest) > 0.004);
        let after = self.shown[at..].iter().position(moved).expect("never moved");
        after as f64 * self.dt * 1000.0
    }
}

// ---------------------------------------------------------------- situations

fn flat() -> MapDef {
    MapDef {
        name: "Flat".into(),
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics: vec![
            StaticDef::block(0.0, 7.0, 32.0, 2.0),
            StaticDef::block(-16.0, 0.0, 1.0, 18.0),
            StaticDef::block(16.0, 0.0, 1.0, 18.0),
        ],
        spawns: vec![vec2(0.0, 5.4)],
        ..Default::default()
    }
}

/// A built-in map with only one place to start.
fn real(name: &str, spawn: Vec2) -> MapDef {
    let map = maps::all().into_iter().find(|m| m.name == name).expect("map name");
    MapDef { spawns: vec![spawn], ..map }
}

fn case(name: &str, map: MapDef, script: Script) -> Case {
    Case {
        name: name.into(),
        map,
        script: Some(script),
        other: None,
        bots: 0,
        cards: vec![],
        their_cards: vec![],
        allies: false,
        seconds: 14.0,
    }
}

/// -1 and 1, switching every `n` ticks.
fn swing(t: Tick, n: u32) -> f32 {
    if (t / n).is_multiple_of(2) { 1.0 } else { -1.0 }
}

fn cases() -> Vec<Case> {
    let mut out = vec![
        case("run and turn", flat(), |t| roll(swing(t, 47))),
        case("run, stop, run", flat(), |t| roll(if t % 60 < 30 { swing(t, 60) } else { 0.0 })),
        case("jump around", flat(), |t| roll(swing(t, 70)).press(Buttons::JUMP, t % 50 < 12)),
    ];

    let mut shaft = flat();
    shaft.statics.push(StaticDef::block(-2.0, 0.0, 1.0, 9.0));
    shaft.statics.push(StaticDef::block(2.0, 0.0, 1.0, 9.0));
    out.push(case("wall jumps", shaft, |t| roll(swing(t, 26)).press(Buttons::JUMP, t % 26 < 5)));

    let mut lift = flat();
    let motion = |x, y, period| MotionDef { offset: vec2(x, y), period, phase: 0.0, spin: 0.0 };
    lift.statics.push(StaticDef::block(-6.0, 4.0, 5.0, 0.5).moving(motion(9.0, 0.0, 6.0)));
    lift.statics
        .push(StaticDef::block(9.0, 4.0, 4.0, 0.5).one_way().moving(motion(0.0, -6.0, 5.0)));
    lift.spawns = vec![vec2(-6.0, 3.2)];
    out.push(case("moving platform", lift.clone(), |t| {
        roll(if t % 120 < 14 { swing(t, 120) } else { 0.0 })
    }));
    lift.spawns = vec![vec2(9.0, 3.2)];
    out.push(case("lift", lift, |t| roll(if t % 90 < 8 { swing(t, 90) } else { 0.0 })));

    let mut pads = flat();
    pads.bounce_pads.push(BouncePadDef {
        pos: vec2(3.0, 5.9),
        half: vec2(0.8, 0.15),
        rot: 0.0,
        launch: vec2(-4.0, -18.0),
    });
    out.push(case("bounce pad", pads, |t| roll(if t % 150 < 90 { 0.6 } else { -0.3 })));

    let mut crates = flat();
    for x in [3.0, 6.0, -4.0] {
        let shape = Shape::rect(1.0, 1.0);
        crates.props.push(PropDef::new(PropKind::Crate, shape, vec2(x, 5.5)).density(0.7));
    }
    out.push(case("push crates", crates, |t| roll(swing(t, 130)).press(Buttons::JUMP, t % 97 < 5)));

    out.push(case("own recoil", flat(), |t| {
        let aim = vec2(if t % 200 < 100 { 14.0 } else { -14.0 }, 5.0);
        roll(0.4 * swing(t, 80)).press(Buttons::FIRE, t % 90 < 70).aim(aim)
    }));
    let mut dash = case("pulse dash", flat(), |t| {
        roll(swing(t, 90)).press(Buttons::PULSE, t % 30 == 0).aim(vec2(4.0 * swing(t, 240), -2.0))
    });
    dash.cards = vec!["Exhaust Pipe"];
    out.push(dash);

    let mut shot = flat();
    shot.spawns = vec![vec2(-3.0, 5.4), vec2(8.0, 5.4)]; // I get the last one
    let mut shot = case("being shot", shot, |t| roll(swing(t, 60) * 0.5));
    shot.other = Some(|t| roll(0.0).press(Buttons::FIRE, t % 60 < 3).aim(vec2(8.0, 5.2)));
    out.push(shot);
    let mut company = case("bumping into someone", flat(), |t| roll(swing(t, 80)));
    company.map.spawns = vec![vec2(-3.0, 5.4), vec2(3.0, 5.4)];
    company.other = Some(|t| roll(swing(t + 40, 110) * 0.6));
    out.push(company);

    // Over the side line and back, all the time.
    let mut pier = flat();
    pier.statics = vec![StaticDef::block(10.0, 7.0, 32.0, 2.0)];
    pier.spawns = vec![vec2(17.0, 5.4)];
    out.push(case("off the side", pier, |t| roll(swing(t, 60)).press(Buttons::JUMP, t % 50 < 12)));

    let zone = |kind, x: f32, y: f32, w: f32, h: f32| {
        let (pos, half) = (vec2(x, y), vec2(w / 2.0, h / 2.0));
        MapDef { zones: vec![ZoneDef { kind, pos, half }], ..flat() }
    };
    let jumpy: Script = |t| roll(swing(t, 80)).press(Buttons::JUMP, t % 50 < 12);
    let wind = ZoneKind::Wind { push: vec2(14.0, -20.0), gust: 3.0 };
    out.push(case("wind", zone(wind, 0.0, 0.0, 12.0, 18.0), jumpy));
    let mut ceiling = zone(ZoneKind::Gravity { scale: -1.0 }, 4.0, 0.0, 8.0, 18.0);
    ceiling.statics.push(StaticDef::block(4.0, -5.0, 8.0, 1.0));
    out.push(case("ceiling", ceiling, jumpy));
    out.push(case("swimming", zone(ZoneKind::Water, 3.0, 3.5, 14.0, 7.0), jumpy));
    let mut belts = flat();
    belts.statics[0].belt = 3.0;
    out.push(case("belts", belts, jumpy));
    let mut holes = flat();
    for x in [-5.0, 0.0, 5.0] {
        holes.statics.push(StaticDef::block(x, 3.0, 4.0, 0.4).one_way().crumbling(0.5, 1.5));
    }
    out.push(case("crumbling", holes, jumpy));
    let mut portals = flat();
    let end = |x: f32, y: f32, facing: f32| PortalEnd { pos: vec2(x, y), facing };
    let half = 1.1;
    portals.portals = vec![
        PortalDef { ends: [end(-15.4, 4.9, 0.0), end(15.4, -3.0, std::f32::consts::PI)], half },
        PortalDef {
            ends: [
                end(15.4, 4.9, std::f32::consts::PI),
                end(0.0, -8.0, std::f32::consts::FRAC_PI_2),
            ],
            half,
        },
    ];
    out.push(case("portals", portals, |t| roll(swing(t, 220))));

    out.push(case("seesaw", real("Proving Ground", vec2(1.5, 1.4)), |t| {
        roll(if t % 70 < 22 { swing(t, 140) } else { 0.0 })
    }));
    out.push(case("rope bridge", real("Hot Crossing", vec2(-6.8, 1.8)), |t| {
        roll(if t % 80 < 16 { swing(t, 160) } else { 0.0 }).press(Buttons::JUMP, t % 200 == 100)
    }));
    out.push(case("rope swing", real("Loose Moorings", vec2(-6.8, 0.8)), |t| {
        roll(if t % 90 < 14 { swing(t, 180) } else { 0.0 })
    }));
    out.push(case("windmill", real("Old Mill", vec2(1.2, 1.5)), |t| {
        roll(0.7 * swing(t, 60)).press(Buttons::JUMP, t % 75 < 8)
    }));
    out.push(case("ice", real("Cold Storage", vec2(-0.6, 5.4)), |t| {
        roll(swing(t, 50)).press(Buttons::JUMP, t % 130 < 5)
    }));
    out
}

/// A bot playing against other bots, on every map.
fn matches() -> Vec<Case> {
    let bots = |map: MapDef| Case {
        name: map.name.clone(),
        map,
        script: None,
        other: None,
        bots: 4,
        cards: vec![],
        their_cards: vec![],
        allies: false,
        seconds: 40.0,
    };
    maps::all().into_iter().map(bots).collect()
}

fn print(cases: &[Case], link: Link) {
    println!(
        "{:>22} | error mean  p95  max | calm mean p95  max | trail mean  p95  max | jerk p99  max | kB/s | past%  us knocks",
        ""
    );
    for case in cases {
        let played = play(case, link);
        let Feel { error: e, calm: c, trail: t, jerk: j } = played.feel();
        println!(
            "{:>22} |    {:5.3} {:5.3} {:4.2} |  {:5.3} {:5.3} {:4.2} |    {:5.3} {:5.3} {:4.2} |  {:5.3} {:4.2} | {:4.1} | {:4.1} {:4.0} {}",
            case.name,
            e[0],
            e[1],
            e[2],
            c[0],
            c[1],
            c[2],
            t[0],
            t[1],
            t[2],
            j[0],
            j[1],
            played.bytes_per_second / 1000.0,
            100.0 * played.share(|s| !s.predicted),
            played.micros,
            played.knocks.len(),
        );
    }
}

/// Seconds after which the player first touches the controls.
const REST: u32 = 180;

fn taps() -> [Case; 2] {
    [
        case("roll", flat(), |t| roll(if t >= REST { 1.0 } else { 0.0 })),
        case("jump", flat(), |t| roll(0.0).press(Buttons::JUMP, t >= REST)),
    ]
}

/// Bullets that were not where one could have flown from in the previous frame, neither from the
/// blob nor from the place of another one: how many, of how many shown.
fn bullet_jumps(played: &Played) -> (usize, usize) {
    let (mut jumps, mut all) = (0, 0);
    for pair in played.shown.windows(2) {
        let [Some(a), Some(b)] = pair else { continue };
        for (at, speed) in &b.bullets {
            all += 1;
            let step = 0.3 + 1.05 * speed * played.dt as f32;
            let near = |from: &(Vec2, f32)| from.0.distance(*at) < step;
            jumps += !(a.bullets.iter().any(near) || a.pos.distance(*at) < step + 0.8) as usize;
        }
    }
    (jumps, all)
}

const LINKS: [&str; 4] = ["0", "30,8", "80,20,120", "150,30"];

/// One of [`cases`].
fn situation(name: &str) -> Case {
    cases().into_iter().find(|c| c.name == name).expect("case name")
}

#[test]
fn online_there_is_no_delay_either() {
    for lag in LINKS {
        for tap in taps() {
            let ms = play(&tap, link(lag)).reaction(REST);
            assert!(ms < 17.0, "{} at {lag}: {ms} ms", tap.name);
        }
    }
    let tap = &taps()[0];
    let without = play(tap, Link { predict: false, ..link("80,20") }).reaction(REST);
    assert!(without > 160.0, "{without} ms without prediction");
}

/// Nobody else is involved, so the client can know exactly what will happen.
#[test]
fn own_movement_is_predicted_exactly() {
    for lag in ["0", "30,8", "80,20", "150,30"] {
        for name in [
            "run and turn",
            "run, stop, run",
            "jump around",
            "wall jumps",
            "moving platform",
            "lift",
            "bounce pad",
            "own recoil",
            "pulse dash",
            "off the side",
            "wind",
            "ceiling",
            "swimming",
            "belts",
            "crumbling",
            "portals",
        ] {
            let Feel { error, jerk, .. } = play(&situation(name), link(lag)).feel();
            assert!(error[1] < 0.02, "{name} at {lag}: {error:?}");
            assert!(jerk[0] < 0.05, "{name} at {lag}: {jerk:?}");
        }
    }
}

#[test]
fn wobbly_things_are_predicted_well() {
    for name in
        ["push crates", "seesaw", "rope bridge", "rope swing", "ice", "bumping into someone"]
    {
        let played = play(&situation(name), link("80,20"));
        let Feel { error, jerk, .. } = played.feel();
        assert!(error[0] < 0.05 && error[1] < 0.2, "{name}: {error:?}");
        assert!(jerk[0] < 0.15, "{name}: {jerk:?}");
        assert_eq!(played.share(|s| !s.predicted), 0.0, "{name}");
    }
}

/// Falling out of the arena ends beyond its edge, not with a slide back.
#[test]
fn ring_outs_do_not_slide_back() {
    let mut map = flat();
    map.statics = vec![StaticDef::block(0.0, 7.0, 20.0, 2.0)];
    let mut case = case("ring out", map, |_| roll(1.0));
    case.seconds = 9.0;
    let played = play(&case, link("80,20"));
    let mut falls = 0;
    for pair in played.shown.windows(2) {
        match pair {
            [Some(a), Some(b)] if a.pos.y > 8.0 && b.pos.y > -4.0 => {
                assert!(b.pos.y > a.pos.y - 0.05, "{:?} to {:?}", a.pos, b.pos);
            }
            [Some(a), None] => falls += (a.pos.y > 9.0) as u32,
            _ => {}
        }
    }
    assert!(falls >= 2, "{falls}");
}

#[test]
fn knocks_are_absorbed() {
    let played = play(&situation("being shot"), link("80,20"));
    assert!(played.knocks.len() >= 5);
    let Feel { error, calm, jerk, .. } = played.feel();
    assert!(error[1] > 0.1, "nobody can know that in advance: {error:?}");
    assert!(calm[1] < 0.02, "no trace of it later: {calm:?}");
    assert!(jerk[0] < 0.25, "{jerk:?}");
}

#[test]
fn predictions_do_not_drift() {
    let case = Case { seconds: 180.0, ..situation("jump around") };
    let played = play(&case, link("80,20"));
    let Feel { error, .. } = played.feel();
    assert!(error[2] < 0.05, "{error:?}");
    let ticks = played.truth.keys().last().unwrap();
    let used = played.truth[ticks].1;
    assert!(ticks - used < 20, "inputs pile up: {used} at {ticks}");
}

/// The connection stalls for 120 ms every few seconds. Nothing can be right during that.
#[test]
fn hiccups_pass() {
    let Feel { error, trail, .. } = play(&situation("run and turn"), link("80,20,120")).feel();
    assert!(error[0] < 0.1 && error[2] < 1.6, "{error:?}");
    assert!(trail[0] < 0.3, "{trail:?}");
}

#[test]
fn every_map_is_fine() {
    for case in matches() {
        let played = play(&case, link("80,20"));
        let Feel { error, calm, .. } = played.feel();
        assert!(error[0] < 0.3, "{}: {error:?}", case.name);
        assert!(calm[0] < 0.08, "{}: {calm:?}", case.name);
        assert!(played.share(|s| !s.predicted) < 0.1, "{}", case.name);
        // What it costs, counted in ticks, as the time depends on what else the machine does. A
        // snapshot is as old as the way there and back, and not simulated more than once.
        let Played { micros, replayed, steps, .. } = played;
        println!("{}: {micros} us per snapshot, {replayed:?} ticks, {steps} in all", case.name);
        assert!(replayed[1] <= 14.0, "{}: {replayed:?} ticks per snapshot", case.name);
        assert!(steps < 8.0, "{}: {steps} ticks simulated per tick", case.name);
        if std::env::var_os("TIMED").is_some() {
            assert!(micros < 3000.0, "{}: {micros} us per snapshot", case.name);
        }
    }
}

#[test]
fn bullets_leave_at_once_and_fly_on() {
    let case = situation("own recoil");
    let played = play(&case, link("80,20"));
    assert!(played.shown.iter().flatten().any(|s| !s.bullets.is_empty()));
    let first = |f: &dyn Fn(&Shown) -> bool| {
        played.shown.iter().position(|s| s.as_ref().is_some_and(f)).unwrap()
    };
    // The trigger is pulled from the start, but there is no arena in the first moments.
    let second = first(&|s| s.seq >= 180);
    let frames =
        played.shown[second..].iter().position(|s| !s.as_ref().unwrap().bullets.is_empty());
    assert!(frames.unwrap() <= 1, "{frames:?}");
    let (jumps, all) = bullet_jumps(&played);
    assert!(all > 500 && jumps * 200 < all, "{jumps} of {all}");
}

/// A bullet that hits somebody is gone; it does not come out on the other side.
#[test]
fn bullets_do_not_fly_through_people() {
    let shoot: Script = |t| roll(0.0).press(Buttons::FIRE, t == 180).aim(vec2(20.0, 5.4));
    let spawns = vec![vec2(6.0, 5.4), vec2(2.7, 5.4)];
    let mut case = case("target practice", MapDef { spawns, ..flat() }, shoot);
    case.other = Some(|_| roll(0.0));
    case.seconds = 5.0;
    for lag in LINKS {
        let played = play(&case, link(lag));
        let (mut all, mut beyond) = (0, 0);
        for s in played.shown.iter().flatten() {
            all += s.bullets.len();
            let target = s.other.expect("one hit is not enough");
            beyond += s.bullets.iter().filter(|b| b.0.x > target.x + 0.8).count();
        }
        assert!(all > 1, "{lag}: {all}");
        assert!(beyond == 0, "{lag}: {beyond} of {all}");
    }
}

/// Everything there is to do for twelve seconds, then nothing.
fn busy(t: Tick) -> Move {
    if t >= 720 {
        return roll(0.0);
    }
    roll(swing(t, 55))
        .press(Buttons::JUMP, t % 41 < 16)
        .press(Buttons::DOWN, t % 97 > 80)
        .press(Buttons::PULSE, t.is_multiple_of(53))
        .press(Buttons::FIRE, t % 100 < 80 && ((t / 200).is_multiple_of(2) || t % 9 < 2))
        .aim(vec2(12.0 * swing(t, 170), if t % 340 < 200 { 4.0 } else { -3.0 }))
}

/// What is wrong with how a case looks, if anything: the blob moves as predicted (knocks aside),
/// everything it does happens once, and none of its bullets jumps around or stays behind.
fn trouble(case: &Case, link: Link) -> Vec<String> {
    let mut out = vec![];
    let played = play(case, link);
    let Feel { calm, .. } = played.feel();
    if calm[1] > if case.other.is_some() { 0.25 } else { 0.04 } {
        out.push(format!("off by {calm:?}"));
    }
    type Kind = fn(&GameEvent) -> bool;
    let kinds: [(&str, Kind); 5] = [
        ("shots", |e| matches!(e, GameEvent::ShotFired { .. })),
        ("jumps", |e| matches!(e, GameEvent::Jumped { .. })),
        ("pulses", |e| matches!(e, GameEvent::PulseUsed { .. })),
        ("clicks", |e| matches!(e, GameEvent::DryFire { .. })),
        ("reloads", |e| matches!(e, GameEvent::ReloadStarted { .. })),
    ];
    for (name, f) in kinds {
        let [shown, real] = [0, 1].map(|i| played.deeds[i].iter().filter(|e| f(e)).count() as i32);
        // Being stunned, shoved or pulled along by one's own tongue is news to the client.
        let calm = case.their_cards.is_empty();
        let slack = if calm { 1 + real / 25 } else { 2 + real / 8 };
        if (shown - real).abs() > slack {
            out.push(format!("{shown} {name} instead of {real}"));
        }
    }
    let left = played.shown.last().unwrap().as_ref().map_or(0, |s| s.bullets.len());
    if left > 0 {
        out.push(format!("{left} bullets left behind"));
    }
    let (jumps, all) = bullet_jumps(&played);
    if jumps * 25 > all && jumps > 20 {
        out.push(format!("{jumps} jumps in {all} sightings of bullets"));
    }
    let who = if case.allies {
        "with an ally"
    } else if case.other.is_some() {
        "duel"
    } else {
        "alone"
    };
    let (lag, fps) = (link.lag.one_way, link.fps);
    out.iter().map(|o| format!("{} ({who}, {lag} ms, {fps} fps): {o}", case.name)).collect()
}

fn busy_with(name: &str, cards: Vec<&'static str>) -> Case {
    Case { cards, seconds: 20.0, ..case(name, flat(), busy) }
}
fn duel(case: Case) -> Case {
    let spawns = vec![vec2(-6.0, 5.4), vec2(3.0, 5.4)];
    let other: Script = |t| {
        let aim = vec2(5.0 * swing(t, 100), 5.0);
        roll(0.3 * swing(t, 90)).press(Buttons::FIRE, t < 720 && t % 80 < 20).aim(aim)
    };
    Case { map: MapDef { spawns, ..case.map }, other: Some(other), ..case }
}

/// The same with an ally, and an enemy who only watches.
fn team(case: Case) -> Case {
    let mut case = duel(case);
    case.map.spawns.push(vec2(14.0, 5.4));
    Case { allies: true, ..case }
}

/// Cards about running into people and things.
fn encounters() -> Vec<Case> {
    let still: Script = |_| roll(0.0);
    let meet = |name: &str, cards: &[&'static str], script: Script| Case {
        other: Some(still),
        cards: cards.to_vec(),
        script: Some(script),
        ..busy_with(name, vec![])
    };
    let hop: Script = |t| roll(0.0).press(Buttons::JUMP, t % 60 < 20);
    let mut out = vec![];

    // Up and down on somebody's head.
    let mut stomp = meet("stomping", &["Bad Landing"], hop);
    stomp.map.spawns = vec![vec2(0.0, 5.4), vec2(0.0, 2.0)];
    // They stay where they are.
    stomp.map.statics.push(StaticDef::block(-1.1, 5.7, 1.0, 0.6));
    stomp.map.statics.push(StaticDef::block(1.1, 5.7, 1.0, 0.6));
    out.push(stomp);

    let mut pads = meet("frequent flying", &["Frequent Flyer"], |t| {
        roll(0.5 * swing(t, 90)).press(Buttons::FIRE, true).aim(vec2(12.0 * swing(t, 170), 3.0))
    });
    pads.other = None;
    for x in [-5.0, 0.0, 5.0] {
        pads.map.bounce_pads.push(BouncePadDef {
            pos: vec2(x, 5.9),
            half: vec2(1.2, 0.15),
            rot: 0.0,
            launch: vec2(0.0, -14.0),
        });
    }
    out.push(pads);

    for allies in [true, false] {
        let spawns = vec![vec2(-3.0, 5.4), vec2(3.0, 5.4), vec2(14.0, 5.4)];
        let mut tow = meet("being towed", &["Tow Rope"], |t| {
            roll(swing(t, 70) * 0.6).press(Buttons::PULSE, t % 80 == 0)
        });
        let mut hug = meet("hugging", &["Cactus Hug"], |t| roll(swing(t, 50)));
        for case in [&mut tow, &mut hug] {
            (case.map.spawns, case.allies) = (spawns.clone(), allies);
            case.name += if allies { " an ally" } else { " an enemy" };
        }
        // Something else to hold on to, further away.
        let crate_ = PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(-13.0, 5.5));
        tow.map.props.push(crate_.density(0.7));
        out.extend([tow, hug]);
    }
    out
}

#[test]
fn encounters_are_predicted() {
    let mut all = vec![];
    for case in encounters() {
        for lag in ["30,8", "80,20"] {
            let played = play(&case, link(lag));
            // Nobody else does anything, so there is no excuse for being knocked about.
            let Feel { error, .. } = played.feel();
            if error[1] > 0.04 {
                all.push(format!("{} at {lag}: {error:?}", case.name));
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

#[test]
fn every_card_is_predicted_among_allies() {
    let mut all = vec![];
    for card in CARDS {
        let case = team(busy_with(card.name, vec![card.name; card.max_stacks as usize]));
        all.extend(trouble(&case, link("80,20")));
        all.extend(trouble(&case, link("0")));
    }
    assert!(all.is_empty(), "{all:#?}");
}

#[test]
fn every_card_is_predicted() {
    let mut all = vec![];
    for card in CARDS {
        let case = busy_with(card.name, vec![card.name; card.max_stacks as usize]);
        all.extend(trouble(&case, link("80,20")));
        let case = duel(case);
        all.extend(trouble(&case, link("80,20")));
        all.extend(trouble(&case, link("0")));
    }
    assert!(all.is_empty(), "{all:#?}");
}

#[test]
fn piles_of_cards_are_predicted() {
    let piles = [
        vec!["Garden Hose", "Hiccups", "Hiccups", "Nosy Bullets"],
        vec!["Garden Hose", "Mitosis", "Rubber Rounds", "Rubber Rounds", "Homesick"],
        vec!["Gravel Mouth", "Chewed Gum", "Kickback"],
        vec!["Moon Boots", "Dandelion", "Spring Loaded", "Exhaust Pipe", "Meteor Habit"],
        vec!["Pocket Edition", "Anvil Genes", "Roller Skates", "Exhaust Pipe", "Kickback"],
        vec!["The Big One", "Last Word", "Homesick", "Espresso Shot"],
    ];
    let mut all = vec![];
    for pile in piles {
        let mut case = busy_with(&pile.join(" + "), pile);
        // Slowed, stunned and shoved.
        case.their_cards = vec!["Brain Freeze", "Doorknob Zap", "Shove Off"];
        all.extend(trouble(&case, link("80,20")));
        all.extend(trouble(&duel(case), link("80,20")));
    }
    assert!(all.is_empty(), "{all:#?}");
}

/// Slow machines send their inputs in bursts. They must neither pile up nor go missing.
#[test]
fn low_frame_rates_are_fine() {
    for (fps, limit) in [(48.0, 12), (30.0, 14), (15.0, 18), (10.0, 22)] {
        let case = Case { seconds: 60.0, ..situation("run and turn") };
        let played = play(&case, Link { fps, ..link("80,20") });
        let (&tick, &(_, used)) = played.truth.last_key_value().unwrap();
        let sent = played.shown.last().unwrap().as_ref().unwrap().seq;
        // On the way, plus waiting on the server.
        assert!(sent - used < limit, "{fps} fps: {used} of {sent} used on tick {tick}");
        let Feel { error, trail, .. } = played.feel();
        assert!(error[1] < 0.05 && trail[1] < 1.0, "{fps} fps: {error:?} {trail:?}");
    }
}

#[test]
fn others_are_hardly_late() {
    for (lag, limit) in [("0", 30.0), ("30,8", 40.0), ("80,20", 50.0)] {
        let behind = play(&situation("run and turn"), link(lag)).behind;
        let settled = &behind[120..];
        let mean = settled.iter().sum::<f64>() / settled.len() as f64 / 0.06;
        assert!(mean < limit, "{mean} ms at {lag}");
        let late = settled.iter().filter(|b| **b < 0.0).count();
        assert!(late * 40 < settled.len(), "{late} at {lag}");
    }
}

#[test]
fn offline_there_is_no_delay() {
    let hello = Hello {
        version: PROTOCOL_VERSION,
        name: "Me".into(),
        look: PlayerLook::default(),
        room: RoomSelector::Quick,
        rejoin: None,
        spectate: false,
    };
    let config = RoomConfig { bot_fill: 0, maps: vec![flat()], ..Default::default() };
    let mut session = Session::new(0, Box::new(crate::net::Local::new(hello, config)), false);
    let frame = |session: &mut Session, axis: f32| {
        let seq = session.next_seq(0);
        session.send(0, ClientMsg::Input(roll(axis).input(seq)));
        session.poll(DT as f64);
        session.advance(DT as f64);
        session.position(0)
    };
    session.poll(0.0);
    for _ in 0..REST {
        frame(&mut session, 0.0);
    }
    let rest = session.position(0);
    assert!(frame(&mut session, 1.0).x > rest.x + 0.01, "moves in the frame of the key press");
}

#[test]
#[ignore = "prints a report"]
fn feel_report() {
    let only = std::env::var("LAG").ok();
    for lag in only.as_deref().map_or(LINKS.to_vec(), |l| vec![l]) {
        let link = link(lag);
        println!("\n==== {lag} ms one way");
        for tap in taps() {
            println!("{}: moves after {:.0} ms", tap.name, play(&tap, link).reaction(REST));
        }
        let shooting = cases().into_iter().find(|c| c.name == "own recoil").unwrap();
        let played = play(&shooting, link);
        let (jumps, all) = bullet_jumps(&played);
        println!("{jumps} jumps in {all} sightings of own bullets");
        for (every, fps) in [(2, 60.0), (1, 60.0), (2, 144.0), (2, 30.0)] {
            let p = play(&shooting, Link { every, fps, ..link });
            let (settled, n) = (&p.behind[(2.0 * fps) as usize..], p.behind.len() as f64);
            let mean = settled.iter().sum::<f64>() / settled.len() as f64 / 0.06;
            let late = settled.iter().filter(|b| **b < 0.0).count() as f64 / n * 100.0;
            println!(
                "{} snapshots/s, {fps} fps: others {mean:.0} ms behind the newest, late {late:.1}% of the time, {:.1} kB/s",
                60 / every,
                p.bytes_per_second / 1000.0
            );
        }
        print(&cases(), link);
        print(&matches(), link);
    }
}
