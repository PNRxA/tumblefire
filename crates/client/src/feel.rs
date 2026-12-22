//! How the game feels, in numbers: a real room behind a pretended link, a real [`Session`] in
//! front of it, scripted players, and a comparison of what is shown with what was true.
//!
//! `cargo test -p tumblefire-client feel_report -- --ignored --nocapture` prints everything.

use crate::net::{Backend, Lag, Laggy, NetEvent};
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
    bytes: usize,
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
                _ => false,
            };
            if w.room.last_events().iter().any(knocked) {
                w.knocks.push(tick);
            }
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
}

struct Played {
    /// Mean time to digest a snapshot, microseconds.
    micros: f32,
    shown: Vec<Option<Shown>>,
    truth: BTreeMap<Tick, (Option<Vec2>, u32)>,
    knocks: Vec<Tick>,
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

fn play(case: &Case, link: Link) -> Played {
    let timing = Timing { warmup_grace: 100_000.0, ..Default::default() };
    let config = RoomConfig {
        bot_fill: case.bots,
        maps: vec![case.map.clone()],
        timing,
        seed: 7,
        ..Default::default()
    };
    let mut room = Room::new(config);
    let me = room.join("Me", PlayerLook::default()).unwrap();
    let other =
        case.other.map(|script| (room.join("Other", PlayerLook::default()).unwrap(), script));
    for name in &case.cards {
        let card = CARDS.iter().find(|c| c.name == *name).expect("card name").id;
        room.grant_card(me, card, false);
    }
    let world = Rc::new(RefCell::new(World {
        room,
        me,
        other,
        backlog: 0.0,
        every: link.every,
        truth: BTreeMap::new(),
        knocks: vec![],
        bytes: 0,
    }));
    let net = Laggy::new(Box::new(Server(world.clone())), link.lag);
    let mut session = Session::new(Box::new(net), case.script.is_none());
    session.predict = link.predict;

    // The frames do not line up with the server's ticks.
    let dt = 1.0 / link.fps;
    let mut physics = 0.4 * DT as f64;
    let mut shown = vec![];
    let mut seq = 0;
    let mut micros = 0.0;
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
                Some(script) => session.send(ClientMsg::Input(script(seq).input(seq))),
            }
        }
        session.poll(dt);
        session.advance(dt);
        let mine = session.frame.players.iter().find(|p| p.state.id == me && p.state.alive());
        shown.push(mine.map(|p| Shown {
            pos: p.pos,
            tick: session.frame.own_tick,
            seq,
            since: physics / DT as f64,
            predicted: session.predictor.as_ref().is_some_and(|p| p.trusted()),
        }));
        micros += session.predictor.as_ref().map_or(0.0, |p| p.stats.micros);
    }
    let mut w = world.borrow_mut();
    Played {
        micros: micros / shown.len() as f32,
        shown,
        truth: std::mem::take(&mut w.truth),
        knocks: std::mem::take(&mut w.knocks),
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
    shot.spawns = vec![vec2(-3.0, 5.4), vec2(8.0, 5.4)];
    let mut shot = case("being shot", shot, |t| roll(swing(t, 60) * 0.5));
    shot.other = Some(|t| roll(0.0).press(Buttons::FIRE, t % 60 < 3).aim(vec2(-3.0, 5.2)));
    out.push(shot);
    let mut company = case("bumping into someone", flat(), |t| roll(swing(t, 80)));
    company.map.spawns = vec![vec2(-3.0, 5.4), vec2(3.0, 5.4)];
    company.other = Some(|t| roll(swing(t + 40, 110) * 0.6));
    out.push(company);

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

const LINKS: [&str; 4] = ["0", "30,8", "80,20,120", "150,30"];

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
        print(&cases(), link);
        print(&matches(), link);
    }
}
