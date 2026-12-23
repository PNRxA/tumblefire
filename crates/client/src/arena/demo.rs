//! `--fx-demo[=option,...]`: a local match on a map with one of everything, with extra events and
//! states mixed in. For looking at effects without waiting for them to happen.
//!
//! Options: a theme name (`dusk`, `neon`, ... all of `Theme`), `calm` (no extra events), `closing` (sudden death from the start)
//! `astray` (most players are off the sides), and `tall`, `wide` or `flat` (an arena as narrow and
//! high, as large, or as wide and low as the rules allow).
//!
//! With the name of a real map (`siege-works`, ...) it plays that one, unadorned. `cards` then hands
//! out some cards at the start of each match, `fresh` the newest ones; `absurd` hands out the piles that fill the arena with
//! bullets and explosions, to see whether everything keeps up.

use crate::net::{Backend, NetEvent};
use godot::classes::Os;
use godot::obj::Singleton;
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use tumblefire_core::cards::{CARDS, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::{DT, Vec2};

pub struct Demo {
    room: Room,
    me: PlayerId,
    backlog: f64,
    tick: u32,
    calm: bool,
    closing: bool,
    /// Half the size of the arena, if players are to be shown off its sides.
    astray: Option<Vec2>,
    /// Who gets which cards when a match starts.
    piles: Vec<(PlayerId, Vec<CardId>)>,
    /// Explosive bullets seen, so that their hits can blow up.
    bullets: BTreeMap<BulletId, BulletFlags>,
}

/// The card with the highest id, second highest, ...
fn newest(i: usize) -> CardId {
    let mut ids: Vec<_> = CARDS.iter().map(|c| c.id).collect();
    ids.sort_by_key(|id| std::cmp::Reverse(id.0));
    ids[i % 20]
}

impl Demo {
    pub fn from_args() -> Option<Self> {
        let args = Os::singleton().get_cmdline_user_args();
        let arg =
            args.as_slice().iter().map(|a| a.to_string()).find(|a| a.starts_with("--fx-demo"))?;
        let options: Vec<&str> = arg.split_once('=').map_or("", |a| a.1).split(',').collect();
        Some(Self::new(&options))
    }

    fn new(options: &[&str]) -> Self {
        let has = |name: &str| options.contains(&name);
        let themes = [
            ("dusk", Theme::Dusk),
            ("foundry", Theme::Foundry),
            ("glacier", Theme::Glacier),
            ("meadow", Theme::Meadow),
            ("neon", Theme::Neon),
            ("desert", Theme::Desert),
            ("lagoon", Theme::Lagoon),
            ("orbit", Theme::Orbit),
            ("cloudtop", Theme::Cloudtop),
            ("carnival", Theme::Carnival),
            ("candy", Theme::Candy),
            ("fungus", Theme::Fungus),
            ("playroom", Theme::Playroom),
        ];
        let theme = themes.iter().find(|t| has(t.0)).map_or(Theme::Dusk, |t| t.1);
        let real = tumblefire_core::maps::all()
            .into_iter()
            .find(|m| has(&m.name.to_lowercase().replace(' ', "-")));
        let calm = has("calm") || real.is_some();
        let mut level = real.unwrap_or_else(|| map(theme));
        use tumblefire_core::maps::limits::{HALF_HEIGHT, HALF_WIDTH};
        let ((x0, x1), (y0, y1)) =
            ((*HALF_WIDTH.start(), *HALF_WIDTH.end()), (*HALF_HEIGHT.start(), *HALF_HEIGHT.end()));
        let sizes = [("tall", vec2(x0, y1)), ("wide", vec2(x1, y1)), ("flat", vec2(x1, y0))];
        if let Some((_, half)) = sizes.into_iter().find(|s| has(s.0)) {
            level.half_size = half;
            level.spawns.retain(|s| s.x.abs() < half.x && s.y.abs() < half.y);
        }
        let half = level.half_size;
        let bot_fill = if has("absurd") { 8 } else { 6 };
        let config = RoomConfig { bot_fill, maps: vec![level], seed: 5, ..Default::default() };
        let mut room = Room::new(config);
        let look = PlayerLook { hat: 2, ..Default::default() };
        let me = room.join("Ada", look).expect("a new room has space");
        let players: Vec<PlayerId> = room.roster().map(|r| r.id).collect();
        let pile = |i: usize| -> Vec<CardId> {
            // Garden Hose with: Mitosis, Rubber Rounds, Popcorn / Gravel Mouth, Hiccups, Skewer /
            // Gravel Mouth, Chewed Gum, Parting Gift.
            const ABSURD: [&[u16]; 3] = [
                &[40, 24, 24, 2, 2, 2, 2, 21, 21, 21],
                &[40, 3, 20, 20, 23, 23, 24, 24],
                &[40, 3, 25, 25, 35, 35, 5, 5, 5],
            ];
            if has("absurd") {
                ABSURD[i % 3].iter().map(|&c| CardId(c)).collect()
            } else if has("fresh") {
                (0..4).map(|k| newest(i * 4 + k)).collect()
            } else if !calm || has("cards") {
                (0..4).map(|k| CARDS[(i * 11 + k * 7) % CARDS.len()].id).collect()
            } else {
                vec![]
            }
        };
        let piles = players.into_iter().enumerate().map(|(i, id)| (id, pile(i))).collect();
        Self {
            room,
            me,
            backlog: 0.0,
            tick: 0,
            calm,
            closing: has("closing"),
            astray: has("astray").then_some(half),
            piles,
            bullets: BTreeMap::new(),
        }
    }

    fn kind(owner: PlayerId) -> BulletFlags {
        [
            BulletFlags::empty(),
            BulletFlags::EXPLOSIVE,
            BulletFlags::POISON,
            BulletFlags::FIRE,
            BulletFlags::ICE | BulletFlags::BOUNCY,
            BulletFlags::HOMING,
            BulletFlags::PIERCING | BulletFlags::LEECH,
            BulletFlags::SHOCK | BulletFlags::BOOMERANG,
        ][owner as usize % 8]
    }

    fn dress_event(&self, event: GameEvent, out: &mut Vec<GameEvent>) {
        let extra = match event {
            GameEvent::BulletHit { bullet, pos, .. }
                if self
                    .bullets
                    .get(&bullet)
                    .is_some_and(|k| k.contains(BulletFlags::EXPLOSIVE)) =>
            {
                Some(GameEvent::Explosion { pos, radius: 1.4.into(), owner: None })
            }
            GameEvent::PropDestroyed { pos, .. } => {
                Some(GameEvent::Explosion { pos, radius: 2.5.into(), owner: None })
            }
            _ => None,
        };
        out.push(match event {
            GameEvent::ShotFired { id, pos, dir, pellets, .. } => {
                GameEvent::ShotFired { id, pos, dir, kind: Self::kind(id), pellets }
            }
            event => event,
        });
        out.extend(extra);
    }

    fn extra_events(&self, players: &[PlayerState]) -> Vec<GameEvent> {
        let t = self.tick;
        let mut out = vec![];
        if t.is_multiple_of(67) {
            out.push(GameEvent::BouncePadUsed { pad: (t / 67 % 2) as u8, id: None });
        }
        let alive: Vec<_> = players.iter().filter(|p| p.alive()).collect();
        if alive.is_empty() {
            return out;
        }
        let someone = alive[(t / 7) as usize % alive.len()];
        if t.is_multiple_of(53) {
            out.push(GameEvent::Emote { id: someone.id, emote: (t / 53) as u8 });
        }
        if t.is_multiple_of(110) {
            out.push(GameEvent::Healed { id: someone.id, amount: 20 });
        }
        if t.is_multiple_of(90) {
            let at = vec2((t as f32 * 0.37).sin() * 11.0, (t as f32 * 0.23).cos() * 5.0);
            out.push(GameEvent::Explosion { pos: at.into(), radius: 2.0.into(), owner: None });
        }
        out
    }

    fn dress_snapshot(&mut self, s: &mut Snapshot) {
        const STATUS: [StatusFlags; 9] = [
            StatusFlags::empty(),
            StatusFlags::POISONED,
            StatusFlags::BURNING,
            StatusFlags::SLOWED,
            StatusFlags::STUNNED,
            StatusFlags::ENRAGED,
            StatusFlags::SHIELDED,
            StatusFlags::MARKED,
            StatusFlags::LOW_GRAVITY.union(StatusFlags::REGENERATING),
        ];
        if !self.calm {
            for b in &mut s.bullets {
                b.kind |= Self::kind(b.owner);
                self.bullets.insert(b.id, b.kind);
            }
            for p in &mut s.players {
                p.status = STATUS[(p.id as u32 + self.tick / 240) as usize % 9];
            }
        }
        if let Some(half) = self.astray {
            // Side, height, how far out, and when they get there; one of them goes up instead.
            const TRIPS: [(f32, f32, f32, f32); 5] = [
                (1.0, 1.5, 5.0, 0.0),
                (-1.0, -3.0, 7.0, 0.5),
                (1.0, 2.0, 2.6, 0.9),
                (0.0, -14.0, 0.0, 0.0),
                (1.0, 6.5, 8.0, 0.3),
            ];
            for (p, (side, y, far, at)) in s.players.iter_mut().zip(TRIPS) {
                let t = (self.tick as f32 * DT + at) % 3.2 / 3.2 * PI;
                let x = half.x + 0.2 + far * t.sin();
                let y = y * half.y / 9.0 - t.cos();
                p.pos = vec2(side * x - (side == 0.0) as u8 as f32 * 4.0, y).into();
                p.flags -= PlayerFlags::GROUNDED;
            }
        }
        if self.closing {
            s.closing = (self.tick as f32 / 1500.0).min(0.45).into();
        }
    }
}

impl Backend for Demo {
    fn send(&mut self, msg: ClientMsg) {
        self.room.handle_msg(self.me, msg);
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        self.backlog = (self.backlog + dt).min(8.0 * DT as f64);
        let mut out = vec![];
        while self.backlog >= DT as f64 {
            self.backlog -= DT as f64;
            self.tick += 1;
            self.room.tick();
            if self.room.last_events().contains(&GameEvent::MatchReset) {
                for (id, pile) in &self.piles {
                    pile.iter().for_each(|&card| self.room.grant_card(*id, card, true));
                }
            }
            let mut events = vec![];
            let mut tick = 0;
            let mut snapshot = self.room.snapshot_for(self.me);
            if !self.calm {
                tick = snapshot.tick;
                events.extend(self.extra_events(&snapshot.players));
            }
            for msg in self.room.drain_outbox(self.me) {
                match msg {
                    ServerMsg::Events(batch) if !self.calm => {
                        for e in batch.events {
                            self.dress_event(e, &mut events);
                        }
                    }
                    msg => out.push(NetEvent::Message(msg)),
                }
            }
            if !events.is_empty() {
                out.push(NetEvent::Message(ServerMsg::Events(EventBatch { tick, events })));
            }
            self.dress_snapshot(&mut snapshot);
            out.push(NetEvent::Message(ServerMsg::Snapshot(snapshot)));
        }
        out
    }

    fn now(&self) -> Option<f64> {
        Some(self.room.sim().tick() as f64 - 1.0 + self.backlog / DT as f64)
    }
}

/// Every kind of element.
fn map(theme: Theme) -> MapDef {
    use PropKind::*;
    let prop = |kind, shape, x: f32, y: f32| PropDef::new(kind, shape, vec2(x, y));
    let ball = |radius| Shape::Ball { radius };
    let slide =
        |x: f32, y: f32, period| MotionDef { offset: vec2(x, y), period, phase: 0.0, spin: 0.0 };
    let statics = vec![
        StaticDef::block(-7.6, 8.2, 11.0, 1.8),
        StaticDef::block(7.0, 8.2, 9.4, 1.8),
        StaticDef::block(-15.6, 1.0, 0.9, 8.0),
        StaticDef::block(-10.5, 3.6, 4.6, 0.55).surface(Surface::Ice),
        StaticDef::block(9.6, 3.4, 4.2, 0.6).surface(Surface::Rubber),
        StaticDef::block(-4.6, 0.6, 4.0, 0.4).one_way(),
        StaticDef::block(4.6, 0.6, 4.0, 0.4).one_way(),
        StaticDef::block(0.0, -3.4, 5.0, 0.9),
        StaticDef::new(ball(0.8), vec2(14.2, 0.2)),
        StaticDef::new(
            Shape::Poly { points: vec![vec2(-1.6, 1.0), vec2(1.6, -0.9), vec2(1.6, 1.0)] },
            vec2(10.0, 6.3),
        ),
        StaticDef::block(-11.6, -2.4, 3.0, 0.5).moving(slide(3.6, 0.0, 6.0)),
        StaticDef::block(12.6, -2.6, 2.6, 0.5).moving(slide(0.0, -3.0, 5.0)),
        StaticDef::block(0.0, 3.7, 2.4, 0.4)
            .moving(MotionDef { spin: 0.8, ..slide(0.0, 0.0, 0.0) }),
        StaticDef::block(-13.8, 7.1, 1.4, 0.4).rotated(FRAC_PI_4 / 2.0),
        StaticDef::block(-5.6, -3.4, 3.0, 0.5).one_way().crumbling(0.7, 3.0),
        StaticDef::block(6.0, -2.0, 4.0, 0.6).belt(2.5),
        StaticDef::block(3.4, 6.7, 1.2, 1.2).brick(60.0, 5.0),
        StaticDef::block(3.4, 5.5, 1.2, 1.2).brick(60.0, 5.0),
        StaticDef::block(9.6, -6.6, 3.0, 0.5),
    ];
    let boulder: Vec<Vec2> = (0..8)
        .map(|i| Vec2::from_angle(i as f32 * TAU / 8.0) * (0.62 + 0.12 * (i as f32 * 2.3).sin()))
        .collect();
    let mut props = vec![
        prop(Crate, Shape::rect(1.1, 1.1), -9.6, 6.7).hp(80.0).density(0.6),
        prop(Crate, Shape::rect(1.1, 1.1), -8.4, 6.7).hp(80.0).density(0.6),
        prop(Crate, Shape::rect(1.4, 0.9), -9.0, 5.6).hp(50.0).density(0.6),
        prop(ExplosiveBarrel, Shape::rect(0.8, 1.1), 5.4, 6.7).hp(60.0),
        prop(ExplosiveBarrel, Shape::rect(0.8, 1.1), -11.0, 2.7).hp(40.0),
        prop(Barrel, Shape::rect(0.8, 1.1), 6.6, 6.7).hp(200.0),
        prop(Barrel, ball(0.45), 7.8, 6.8),
        prop(Boulder, Shape::Poly { points: boulder }, 9.2, 2.3).hp(300.0),
        prop(Boulder, ball(0.6), 1.2, -4.6).hp(300.0),
        prop(Plank, Shape::rect(4.0, 0.3), -4.6, 5.0),
        prop(Spinner, Shape::rect(3.6, 0.36), 7.6, -4.6),
        prop(Crate, Shape::rect(1.0, 1.0), -5.0, -5.6).hp(80.0).density(0.5),
        prop(Plank, Shape::rect(1.6, 0.28), 1.6, -7.3),
        prop(ExplosiveBarrel, ball(0.45), 1.6, -6.9).hp(60.0),
    ];
    let hinge = |motor| JointKind::Hinge { limits: None, motor };
    let joint = |a, b, anchor_a, anchor_b, kind| JointDef {
        a,
        b,
        anchor_a,
        anchor_b,
        kind,
        collide: false,
    };
    let (world, at) = (BodyRef::World, BodyRef::Prop);
    let mut joints = vec![
        joint(world, at(9), vec2(-4.6, 5.0), Vec2::ZERO, hinge(None)),
        joint(
            world,
            at(10),
            vec2(7.6, -4.6),
            Vec2::ZERO,
            hinge(Some(MotorDef { speed: 2.4, max_torque: 60.0 })),
        ),
        joint(world, at(11), vec2(-5.0, -9.0), vec2(0.0, -0.5), JointKind::Rope { length: 3.2 }),
        joint(world, at(12), vec2(1.0, -9.0), vec2(-0.7, 0.0), JointKind::Rope { length: 1.9 }),
        joint(world, at(12), vec2(2.2, -9.0), vec2(0.7, 0.0), JointKind::Rope { length: 1.9 }),
        joint(at(12), at(13), Vec2::ZERO, vec2(0.0, -0.4), JointKind::Weld),
    ];
    // a chain with a weight on it
    let first = props.len() as u16;
    for i in 0..6 {
        let y = -8.6 + i as f32 * 0.42;
        props.push(prop(ChainLink, Shape::rect(0.26, 0.5), 11.5, y).density(3.0));
        let (a, anchor) =
            if i == 0 { (world, vec2(11.5, -8.8)) } else { (at(first + i - 1), vec2(0.0, 0.21)) };
        joints.push(joint(a, at(first + i), anchor, vec2(0.0, -0.21), hinge(None)));
    }
    props.push(prop(Boulder, ball(0.5), 11.5, -5.8).density(2.0));
    joints.push(joint(
        at(first + 5),
        at(first + 6),
        vec2(0.0, 0.21),
        vec2(0.0, -0.45),
        hinge(None),
    ));

    let hazard = |kind, shape, x, y| HazardDef {
        kind,
        shape,
        pos: vec2(x, y),
        rot: 0.0,
        damage_per_second: 40.0,
        knockback: 12.0,
        motion: None,
    };
    let hazards = vec![
        hazard(HazardKind::Lava, Shape::rect(4.4, 1.3), 0.1, 8.5),
        HazardDef {
            motion: Some(slide(2.6, 0.0, 3.5)),
            ..hazard(HazardKind::Saw, ball(0.75), -1.3, -2.9)
        },
        hazard(HazardKind::Spikes, Shape::rect(1.8, 0.5), -4.0, 7.06),
        HazardDef {
            rot: PI / 2.0,
            ..hazard(HazardKind::Spikes, Shape::rect(2.4, 0.5), -14.9, -1.0)
        },
        hazard(HazardKind::Spikes, ball(0.5), 15.0, -6.4),
    ];
    let bounce_pads = vec![
        BouncePadDef {
            pos: vec2(-6.2, 7.1),
            half: vec2(0.8, 0.22),
            rot: 0.0,
            launch: vec2(0.0, -20.0),
        },
        BouncePadDef {
            pos: vec2(-14.9, 3.4),
            half: vec2(0.22, 0.8),
            rot: 0.0,
            launch: vec2(18.0, -8.0),
        },
    ];
    MapDef {
        name: "Effects Demo".into(),
        theme,
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        statics,
        props,
        joints,
        bounce_pads,
        hazards,
        zones: vec![
            ZoneDef {
                kind: ZoneKind::Wind { push: vec2(0.0, -34.0), gust: 5.0 },
                pos: vec2(-13.2, -5.6),
                half: vec2(1.6, 3.0),
            },
            ZoneDef {
                kind: ZoneKind::Gravity { scale: -1.0 },
                pos: vec2(3.2, -6.6),
                half: vec2(1.2, 2.4),
            },
            ZoneDef { kind: ZoneKind::Water, pos: vec2(13.8, 7.6), half: vec2(2.1, 1.4) },
        ],
        portals: vec![PortalDef {
            ends: [
                PortalEnd { pos: vec2(-2.9, 6.2), facing: PI },
                PortalEnd { pos: vec2(14.6, -4.4), facing: PI },
            ],
            half: 1.1,
        }],
        cannons: vec![CannonDef {
            pos: vec2(-12.4, 5.4),
            facing: -1.0,
            swing: 0.4,
            period: 1.6,
            phase: 0.0,
            power: 22.0,
        }],
        beams: vec![BeamDef {
            from: vec2(-9.4, 7.2),
            to: vec2(-9.4, -8.0),
            on: 1.2,
            off: 2.4,
            phase: 0.0,
            spin: 0.0,
            damage: 20.0,
        }],
        magnets: vec![MagnetDef {
            pos: vec2(-2.0, -6.4),
            radius: 2.6,
            pull: 26.0,
            flip: 3.0,
            phase: 0.0,
        }],
        plates: vec![PlateDef {
            pos: vec2(8.0, 7.18),
            half: vec2(0.8, 0.12),
            rot: 0.0,
            hold: 1.0,
            travel: 0.8,
            doors: vec![DoorDef { piece: 18, offset: vec2(0.0, 3.0) }],
        }],
        spawns: [
            (-7.0, 6.0),
            (6.0, 5.0),
            (-4.6, -0.4),
            (4.6, -0.4),
            (0.0, -5.0),
            (-10.5, 2.4),
            (9.6, 1.6),
            (9.0, 6.0),
        ]
        .map(|(x, y)| vec2(x, y))
        .to_vec(),
    }
}
