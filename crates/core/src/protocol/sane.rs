//! Whether the numbers in what a server says are numbers, and how much there is of everything.
//! Servers check maps thoroughly before they play them (see [`crate::maps::validate`]), but clients
//! should not have to trust servers with that: one NaN is enough to end the game, and a platform
//! or a hill of a million metres keeps it busy for ever. Rather than repeating the rules of today's
//! servers, this only turns down what no server would ever send.
//!
//! Everything is taken apart field by field, so that nothing new can be forgotten. What fits into
//! a byte or two is not looked at: whoever uses it has to cope with all of its values.

use super::*;
use crate::maps::limits;

/// Little enough to calculate with, for whatever is neither a place nor a size.
const HUGE: f32 = 1e6;
/// Snapshots cannot tell of anything that is further from the middle, m. See [`QVec`].
const FAR: f32 = 128.0;
/// Half the size of anything that is drawn or bumped into, m. Maps have at most 38.
const WIDE: f32 = 64.0;
/// Anything that repeats and takes less time than this is a mistake, s.
const BRIEF: f32 = 1e-3;

/// Entries in lists that have no limit of their own.
const MANY: usize = 1000;
/// People and bots, playing or not. There are 16 at most, and as many may return.
const CROWD: usize = 64;
/// Cards of one player: some five per round, in a match that does not want to end.
const HAND: usize = 4000;
/// Things that happen in one tick.
const EVENTS: usize = 4000;
/// Bytes of a name, or of something that is said.
const WORDS: usize = 1000;

fn num(v: f32) -> bool {
    v.abs() <= HUGE
}
fn size(v: f32) -> bool {
    (0.0..=WIDE).contains(&v)
}
/// A place, a distance or a speed.
fn vec(v: Vec2) -> bool {
    v.x.abs() <= FAR && v.y.abs() <= FAR
}
fn half(v: Vec2) -> bool {
    size(v.x) && size(v.y)
}
fn all(numbers: &[f32]) -> bool {
    numbers.iter().all(|&v| num(v))
}
/// How long something takes that goes on and on; not at all if it is 0 or less.
fn cycle(v: f32) -> bool {
    num(v) && (v <= 0.0 || v >= BRIEF)
}
/// Servers may become more generous than they are today, but not by that much.
fn few<T>(list: &[T], limit: usize) -> bool {
    list.len() <= 2 * limit
}
fn words(s: &str) -> bool {
    s.len() <= WORDS
}

impl Shape {
    fn is_sane(&self) -> bool {
        match self {
            Self::Ball { radius } => size(*radius),
            Self::Box { half: h } => half(*h),
            Self::Poly { points } => {
                let wide = |p: &Vec2| p.x.abs() <= WIDE && p.y.abs() <= WIDE;
                points.len() >= 3 && few(points, limits::POLY_POINTS) && points.iter().all(wide)
            }
        }
    }
}

impl MotionDef {
    fn is_sane(&self) -> bool {
        let Self { offset, period, phase, spin } = *self;
        vec(offset) && cycle(period) && all(&[phase, spin])
    }
}

impl StaticDef {
    fn is_sane(&self) -> bool {
        let Self { shape, pos, rot, surface: _, one_way: _, motion, belt, crumble, brick } = self;
        shape.is_sane()
            && vec(*pos)
            && all(&[*rot, *belt])
            && motion.is_none_or(|m| m.is_sane())
            && crumble.is_none_or(|CrumbleDef { delay, gone }| all(&[delay, gone]))
            && brick.is_none_or(|BrickDef { hp, back }| all(&[hp, back]))
    }
}

impl PropDef {
    /// Whether one can calculate with it.
    pub fn is_sane(&self) -> bool {
        let Self { kind: _, shape, pos, rot, density, hp, material: _ } = self;
        shape.is_sane()
            && vec(*pos)
            && all(&[*rot, *density])
            && *density >= 0.0
            && hp.is_none_or(num)
    }
}

impl JointDef {
    fn is_sane(&self) -> bool {
        let Self { a: _, b: _, anchor_a, anchor_b, kind, collide: _ } = *self;
        let kind = match kind {
            JointKind::Hinge { limits, motor } => {
                limits.is_none_or(|(lo, hi)| all(&[lo, hi]))
                    && motor.is_none_or(|MotorDef { speed, max_torque }| all(&[speed, max_torque]))
            }
            JointKind::Rope { length } => (0.0..=FAR).contains(&length),
            JointKind::Weld => true,
        };
        kind && vec(anchor_a) && vec(anchor_b)
    }
}

impl HazardDef {
    fn is_sane(&self) -> bool {
        let Self { kind: _, shape, pos, rot, damage_per_second, knockback, motion } = self;
        shape.is_sane()
            && vec(*pos)
            && all(&[*rot, *damage_per_second, *knockback])
            && motion.is_none_or(|m| m.is_sane())
    }
}

impl MapDef {
    /// Whether one can calculate with it. That does not make it a good map.
    pub fn is_sane(&self) -> bool {
        let Self {
            name,
            theme: _,
            half_size,
            kill_margin,
            statics,
            props,
            joints,
            bounce_pads,
            hazards,
            spawns,
            zones,
            portals,
            cannons,
            beams,
            magnets,
            plates,
        } = self;
        let pad = |&BouncePadDef { pos, half: h, rot, launch }: &BouncePadDef| {
            vec(pos) && half(h) && num(rot) && vec(launch)
        };
        let zone = |&ZoneDef { kind, pos, half: h }: &ZoneDef| {
            let kind = match kind {
                ZoneKind::Wind { push, gust } => vec(push) && cycle(gust),
                ZoneKind::Gravity { scale } => num(scale),
                ZoneKind::Water => true,
            };
            kind && vec(pos) && half(h)
        };
        let portal = |&PortalDef { ends, half }: &PortalDef| {
            size(half) && ends.iter().all(|&PortalEnd { pos, facing }| vec(pos) && num(facing))
        };
        let cannon = |&CannonDef { pos, facing, swing, period, phase, power }: &CannonDef| {
            vec(pos) && all(&[facing, swing, phase, power]) && cycle(period) && period > 0.0
        };
        let beam = |&BeamDef { from, to, on, off, phase, spin, damage }: &BeamDef| {
            // Together, the first two are a cycle.
            let times = num(on) && on >= 0.0 && cycle(off);
            vec(from) && vec(to) && times && all(&[phase, spin, damage])
        };
        let magnet = |&MagnetDef { pos, radius, pull, flip, phase }: &MagnetDef| {
            vec(pos) && size(radius) && cycle(flip) && all(&[pull, phase])
        };
        let plate = |PlateDef { pos, half: h, rot, hold, travel, doors }: &PlateDef| {
            let door = |&DoorDef { piece: _, offset }: &DoorDef| vec(offset);
            let doors = few(doors, limits::DOORS) && doors.iter().all(door);
            vec(*pos) && half(*h) && all(&[*rot, *hold, *travel]) && doors
        };
        let counts = few(statics, limits::STATICS)
            && few(props, limits::PROPS)
            && few(joints, limits::JOINTS)
            && few(bounce_pads, limits::BOUNCE_PADS)
            && few(hazards, limits::HAZARDS)
            && few(spawns, limits::MAX_SPAWNS)
            && few(zones, limits::ZONES)
            && few(portals, limits::PORTALS)
            && few(cannons, limits::CANNONS)
            && few(beams, limits::BEAMS)
            && few(magnets, limits::MAGNETS)
            && few(plates, limits::PLATES);
        counts
            && words(name)
            && half(*half_size)
            && size(*kill_margin)
            && statics.iter().all(StaticDef::is_sane)
            && props.iter().all(PropDef::is_sane)
            && joints.iter().all(JointDef::is_sane)
            && bounce_pads.iter().all(pad)
            && hazards.iter().all(HazardDef::is_sane)
            && spawns.iter().all(|&p| vec(p))
            && zones.iter().all(zone)
            && portals.iter().all(portal)
            && cannons.iter().all(cannon)
            && beams.iter().all(beam)
            && magnets.iter().all(magnet)
            && plates.iter().all(plate)
    }
}

impl HillZone {
    fn is_sane(&self) -> bool {
        let Self { pos, half: h } = *self;
        vec(pos) && half(h)
    }
}

impl RoundSetup {
    fn is_sane(&self) -> bool {
        let Self {
            mode: _,
            teams: _,
            mutators: _,
            friendly_fire: _,
            hill,
            hold_ticks: _,
            lives: _,
        } = self;
        hill.is_none_or(|h| h.is_sane())
    }
}

impl RoomSettings {
    fn is_sane(&self) -> bool {
        let Self {
            points_to_win: _,
            bot_fill: _,
            bot_level: _,
            maps,
            custom_maps,
            banned_cards,
            mode: _,
            teams: _,
            hill_seconds: _,
            bomb_seconds: _,
            lives: _,
            mutators: _,
            friendly_fire: _,
            public: _,
            max_players: _,
        } = self;
        maps.len() <= MANY
            && maps.iter().all(|m| words(m))
            && few(custom_maps, MAX_CUSTOM_MAPS)
            && custom_maps.iter().all(MapDef::is_sane)
            && banned_cards.len() <= MANY
    }
}

impl RosterEntry {
    fn is_sane(&self) -> bool {
        let Self {
            id: _,
            name,
            look: _,
            bot: _,
            score: _,
            kills: _,
            deaths: _,
            cards,
            team: _,
            spectator: _,
            bot_level: _,
            placed: _,
        } = self;
        words(name) && cards.len() <= HAND
    }
}

impl RoomSummary {
    fn is_sane(&self) -> bool {
        let Self {
            code,
            players: _,
            max_players: _,
            humans: _,
            spectators: _,
            mode: _,
            teams: _,
            map,
            phase: _,
            round: _,
            points_to_win: _,
            scores,
            match_point: _,
        } = self;
        words(code) && words(map) && scores.len() <= CROWD
    }
}

impl Snapshot {
    fn is_sane(&self) -> bool {
        let Self {
            tick: _,
            ack_seq: _,
            phase: _,
            closing: _,
            players,
            bullets,
            props,
            own: _,
            objective,
            gadgets,
            crumbles,
            plates,
            bricks,
        } = self;
        let objective = match objective {
            Objective::None | Objective::Bomb { carrier: _, fuse: _ } => true,
            Objective::Hill { owner: _, contested: _, held } => held.len() <= CROWD,
            Objective::Lives(left) => left.len() <= CROWD,
        };
        objective
            && players.len() <= CROWD
            && bullets.len() <= MANY
            // Those of the map, and some more.
            && few(props, 2 * limits::PROPS)
            && gadgets.len() <= MANY
            && few(crumbles, limits::STATICS)
            && few(plates, limits::PLATES)
            && few(bricks, limits::STATICS)
    }
}

impl GameEvent {
    fn is_sane(&self) -> bool {
        match self {
            Self::PlayerJoined(entry) | Self::RosterUpdated(entry) => entry.is_sane(),
            Self::MapChanged(map) => map.def.is_sane(),
            Self::PropSpawned { id: _, def } => def.is_sane(),
            Self::SettingsChanged(settings) => settings.is_sane(),
            Self::RoundSetup(setup) => setup.is_sane(),
            Self::RoundEnded { winner: _, scores, team: _, team_scores } => {
                scores.len() <= CROWD && team_scores.len() <= CROWD
            }
            Self::PicksStarted { pickers } => pickers.len() <= CROWD,
            Self::CardOffered(CardOffer {
                offer_id: _,
                cards,
                ticks_left: _,
                catch_up: _,
                more: _,
            }) => cards.len() <= CROWD,
            Self::MatchEnded { standings, teams, cut_short: _ } => {
                standings.len() <= CROWD && teams.len() <= CROWD
            }
            Self::CardsDealt { reason: _, gained } => gained.len() <= MANY,
            // Nothing in these can be too much.
            Self::PlayerLeft { .. }
            | Self::BotFillChanged(_)
            | Self::Emote { .. }
            | Self::PhaseChanged(_)
            | Self::CardPicked { .. }
            | Self::SuddenDeath
            | Self::MatchReset
            | Self::Spawned { .. }
            | Self::Jumped { .. }
            | Self::Landed { .. }
            | Self::PulseUsed { .. }
            | Self::ReloadStarted { .. }
            | Self::ReloadFinished { .. }
            | Self::Damaged { .. }
            | Self::Healed { .. }
            | Self::Died { .. }
            | Self::ShotFired { .. }
            | Self::BulletBounced { .. }
            | Self::BulletHit { .. }
            | Self::BulletExpired { .. }
            | Self::BulletDeflected { .. }
            | Self::Explosion { .. }
            | Self::PropDestroyed { .. }
            | Self::PropImpact { .. }
            | Self::BouncePadUsed { .. }
            | Self::ShieldHit { .. }
            | Self::Revived { .. }
            | Self::DryFire { .. }
            | Self::HillTaken { .. }
            | Self::BombPassed { .. }
            | Self::BombGone { .. }
            | Self::Chat { .. }
            | Self::VoteStarted { .. }
            | Self::VoteProgress { .. }
            | Self::VoteEnded { .. }
            | Self::HostChanged { .. }
            | Self::Teleported { .. }
            | Self::BulletTeleported { .. }
            | Self::PlatformCrumbling { .. }
            | Self::PlatformFell { .. }
            | Self::PlatformBack { .. }
            | Self::GadgetPlaced(_)
            | Self::GadgetGone { .. }
            | Self::Swapped { .. }
            | Self::Yanked { .. }
            | Self::PropPrimed { .. }
            | Self::CannonFired { .. }
            | Self::PlateSwitched { .. }
            | Self::BrickBroken { .. }
            | Self::BrickBack { .. }
            | Self::Arced { .. }
            | Self::Slipped { .. } => true,
        }
    }
}

impl Welcome {
    fn is_sane(&self) -> bool {
        let Self {
            version: _,
            you: _,
            tick: _,
            tick_rate: _,
            snapshot_rate: _,
            room:
                RoomInfo {
                    code,
                    private: _,
                    max_players: _,
                    points_to_win: _,
                    bot_fill: _,
                    founded_private: _,
                },
            map: MapInstance { started: _, def },
            extra_props,
            roster,
            phase: _,
            rejoin: _,
            settings,
            setup,
            team_scores,
            host: _,
        } = self;
        words(code)
            && def.is_sane()
            && few(extra_props, limits::PROPS)
            && extra_props.iter().all(|p| p.1.is_sane())
            && roster.len() <= CROWD
            && roster.iter().all(RosterEntry::is_sane)
            && settings.is_sane()
            && setup.is_sane()
            && team_scores.len() <= CROWD
    }
}

impl ServerMsg {
    /// Whether a client can deal with it: nothing in it is so large, so long or so odd that the
    /// game would stand still. Look at nothing else in a message before asking this.
    pub fn is_sane(&self) -> bool {
        match self {
            Self::Error { code: _, message } => words(message),
            Self::Welcome(welcome) => welcome.is_sane(),
            Self::Snapshot(snapshot) => snapshot.is_sane(),
            Self::Events(EventBatch { tick: _, events }) => {
                events.len() <= EVENTS && events.iter().all(GameEvent::is_sane)
            }
            Self::Pong { time: _, tick: _ } => true,
            Self::RoomList(rooms) => {
                few(rooms, MAX_LISTED_ROOMS) && rooms.iter().all(RoomSummary::is_sane)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps;
    use crate::room::{Room, RoomConfig};

    #[test]
    fn real_maps_are_sane() {
        for map in maps::all() {
            assert!(map.is_sane(), "{}", map.name);
        }
        assert!(MapDef::default().is_sane());
    }

    /// Replaces every four bytes of something encoded that are a number by what is not. Anything
    /// that can still be read must be turned down. Returns how often that was.
    fn poison<T>(good: &T, is_sane: impl Fn(&T) -> bool) -> usize
    where
        T: Serialize + DeserializeOwned + Clone + PartialEq,
    {
        assert!(is_sane(good));
        let bytes = encode(good);
        let bad = |at: usize| {
            let mut bad = bytes.clone();
            bad[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
            let read = decode::<T>(&bad).ok()?;
            // The only way for something not to be equal to itself.
            let copy = read.clone();
            (read != copy).then(|| assert!(!is_sane(&read), "at {at} of {}", bytes.len()))
        };
        (0..bytes.len() - 3).filter_map(bad).count()
    }

    #[test]
    fn no_field_is_overlooked() {
        let found: usize = maps::all().iter().map(|m| poison(m, MapDef::is_sane)).sum();
        assert!(found > 1000, "{found}");
    }

    fn welcome() -> Welcome {
        let mut room = Room::new(RoomConfig { bot_fill: 3, ..Default::default() });
        let id = room.join("Ada", PlayerLook::default()).unwrap();
        (0..5).for_each(|_| room.tick());
        let mut w = room.welcome_for(id);
        w.setup.hill =
            Some(HillZone { pos: Vec2 { x: 1.0, y: 2.0 }, half: Vec2 { x: 3.0, y: 2.0 } });
        w.settings.custom_maps = vec![maps::all().remove(2)];
        let shape = Shape::rect(1.0, 1.0);
        w.extra_props = vec![(900, PropDef::new(PropKind::Crate, shape, Vec2::ZERO))];
        w
    }
    fn event(event: GameEvent) -> ServerMsg {
        ServerMsg::Events(EventBatch { tick: 7, events: vec![event] })
    }

    #[test]
    fn no_message_is_overlooked() {
        let w = welcome();
        for (msg, least) in [
            (event(GameEvent::RoundSetup(Box::new(w.setup.clone()))), 4),
            (event(GameEvent::PropSpawned { id: 900, def: w.extra_props[0].1.clone() }), 6),
            (event(GameEvent::MapChanged(Box::new(w.map.clone()))), 100),
            (event(GameEvent::SettingsChanged(w.settings.clone())), 100),
            (ServerMsg::Welcome(Box::new(w.clone())), 200),
        ] {
            let found = poison(&msg, ServerMsg::is_sane);
            assert!(found >= least, "{found} of {least}");
        }
    }

    /// Whatever a server accepts today, down to the last corner.
    #[test]
    fn everything_that_is_allowed_is_sane() {
        let p = Vec2 { x: 38.0, y: 24.0 };
        let motion =
            MotionDef { offset: Vec2 { x: 64.0, y: 36.0 }, period: 0.5, phase: 1.0, spin: -12.0 };
        let mut wall = StaticDef::new(Shape::Box { half: Vec2 { x: 38.0, y: 38.0 } }, p);
        (wall.rot, wall.belt, wall.motion) = (100.0, -limits::BELT, Some(motion));
        let far = Vec2 { x: -38.0, y: 38.0 };
        let hazard = HazardDef {
            kind: HazardKind::Lava,
            shape: Shape::Poly { points: vec![far; limits::POLY_POINTS] },
            pos: p,
            rot: -100.0,
            damage_per_second: 1000.0,
            knockback: 30.0,
            motion: Some(MotionDef { period: 120.0, ..motion }),
        };
        let mut crate_ = PropDef::new(PropKind::Crate, Shape::Ball { radius: 8.0 }, p).hp(5000.0);
        crate_.density = 10.0;
        let motor = MotorDef { speed: 12.0, max_torque: 5000.0 };
        let hinge = JointKind::Hinge { limits: Some((-10.0, 10.0)), motor: Some(motor) };
        let joint = |kind| JointDef {
            a: BodyRef::World,
            b: BodyRef::Prop(0),
            anchor_a: p,
            anchor_b: Vec2 { x: 12.0, y: -12.0 },
            kind,
            collide: false,
        };
        let zone = |kind| ZoneDef { kind, pos: p, half: Vec2 { x: 38.0, y: 38.0 } };
        let door = DoorDef { piece: 95, offset: Vec2 { x: -76.0, y: -48.0 } };
        let full = MapDef {
            name: "\u{1f388}".repeat(limits::NAME_CHARS),
            theme: Theme::Dusk,
            half_size: Vec2 { x: *limits::HALF_WIDTH.end(), y: *limits::HALF_HEIGHT.end() },
            kill_margin: *limits::KILL_MARGIN.end(),
            statics: vec![wall; limits::STATICS],
            props: vec![crate_; limits::PROPS],
            joints: [joint(hinge), joint(JointKind::Rope { length: 60.0 })]
                .repeat(limits::JOINTS / 2),
            bounce_pads: vec![
                BouncePadDef {
                    pos: p,
                    half: Vec2 { x: 6.0, y: 6.0 },
                    rot: 100.0,
                    launch: Vec2 { x: 0.0, y: -40.0 },
                };
                limits::BOUNCE_PADS
            ],
            hazards: vec![hazard; limits::HAZARDS],
            spawns: vec![Vec2 { x: 32.0, y: 18.0 }; limits::MAX_SPAWNS],
            zones: [
                zone(ZoneKind::Wind { push: Vec2 { x: limits::WIND, y: 0.0 }, gust: 0.0 }),
                zone(ZoneKind::Wind { push: Vec2 { x: 0.0, y: -limits::WIND }, gust: 1.0 }),
                zone(ZoneKind::Gravity { scale: -1.5 }),
            ]
            .repeat(limits::ZONES / 3),
            portals: vec![
                PortalDef { ends: [PortalEnd { pos: p, facing: 100.0 }; 2], half: 3.0 };
                limits::PORTALS
            ],
            cannons: vec![
                CannonDef {
                    pos: p,
                    facing: 100.0,
                    swing: 1.6,
                    period: *limits::CANNON_PERIOD.start(),
                    phase: 1.0,
                    power: *limits::CANNON_POWER.end(),
                };
                limits::CANNONS
            ],
            beams: vec![
                BeamDef {
                    from: p,
                    to: far,
                    on: *limits::BEAM_ON.end(),
                    off: 0.0,
                    phase: 1.0,
                    spin: -limits::BEAM_SPIN,
                    damage: *limits::BEAM_DAMAGE.end(),
                };
                limits::BEAMS
            ],
            magnets: vec![
                MagnetDef {
                    pos: p,
                    radius: *limits::MAGNET_RADIUS.end(),
                    pull: -*limits::MAGNET_PULL.end(),
                    flip: 0.0,
                    phase: 1.0,
                };
                limits::MAGNETS
            ],
            plates: vec![
                PlateDef {
                    pos: p,
                    half: Vec2 { x: 3.0, y: 3.0 },
                    rot: 100.0,
                    hold: 0.0,
                    travel: *limits::PLATE_TRAVEL.end(),
                    doors: vec![door; limits::DOORS],
                };
                limits::PLATES
            ],
        };
        assert!(full.is_sane());
    }

    /// One too many of everything that could keep a client busy.
    #[test]
    fn too_much_is_too_much() {
        let w = welcome();
        let snapshot = |change: fn(&mut Snapshot)| {
            let mut s = Snapshot::default();
            change(&mut s);
            ServerMsg::Snapshot(s)
        };
        let welcomed = |change: fn(&mut Welcome)| {
            let mut w = w.clone();
            change(&mut w);
            ServerMsg::Welcome(Box::new(w))
        };
        let mapped = |change: fn(&mut MapDef)| {
            let mut map = w.map.clone();
            change(&mut map.def);
            event(GameEvent::MapChanged(Box::new(map)))
        };
        let long = || "x".repeat(WORDS + 1);
        for (i, msg) in [
            ServerMsg::Error { code: ErrorCode::Closed, message: long() },
            ServerMsg::RoomList(vec![RoomSummary::default(); 2 * MAX_LISTED_ROOMS + 1]),
            ServerMsg::RoomList(vec![RoomSummary { map: long(), ..Default::default() }]),
            ServerMsg::Events(EventBatch {
                tick: 7,
                events: vec![GameEvent::SuddenDeath; EVENTS + 1],
            }),
            event(GameEvent::PicksStarted { pickers: vec![1; CROWD + 1] }),
            event(GameEvent::CardOffered(CardOffer {
                offer_id: 1,
                cards: vec![CardId(1); CROWD + 1],
                ticks_left: 9,
                catch_up: false,
                more: 0,
            })),
            event(GameEvent::RosterUpdated(RosterEntry {
                cards: vec![CardId(1); HAND + 1],
                ..w.roster[0].clone()
            })),
            snapshot(|s| s.players = vec![PlayerState::default(); CROWD + 1]),
            snapshot(|s| s.bullets = vec![BulletState::default(); MANY + 1]),
            snapshot(|s| s.props = vec![PropState::default(); MANY + 1]),
            snapshot(|s| s.objective = Objective::Lives(vec![(1, 1); CROWD + 1])),
            welcomed(|w| w.room.code = "x".repeat(WORDS + 1)),
            welcomed(|w| w.roster = vec![w.roster[0].clone(); CROWD + 1]),
            welcomed(|w| w.extra_props = vec![w.extra_props[0].clone(); MANY]),
            welcomed(|w| w.settings.maps = vec!["x".into(); MANY + 1]),
            welcomed(|w| w.settings.custom_maps = vec![MapDef::default(); 2 * MAX_CUSTOM_MAPS + 1]),
            mapped(|m| m.name = "x".repeat(WORDS + 1)),
            mapped(|m| m.half_size.x = 300.0),
            mapped(|m| m.statics = vec![m.statics[0].clone(); 2 * limits::STATICS + 1]),
            mapped(|m| m.statics[0].shape = Shape::Ball { radius: 200.0 }),
            mapped(|m| m.statics[0].shape = Shape::Poly { points: vec![Vec2::ZERO; 99] }),
            mapped(|m| m.statics[0].shape = Shape::Poly { points: vec![] }),
            mapped(|m| m.spawns = vec![Vec2::ZERO; MANY]),
        ]
        .iter()
        .enumerate()
        {
            assert!(!msg.is_sane(), "{i}");
        }
        let fine =
            [snapshot(|_| {}), welcomed(|_| {}), mapped(|_| {}), ServerMsg::RoomList(vec![])];
        assert!(fine.iter().all(ServerMsg::is_sane));
    }

    #[test]
    fn neither_infinite_nor_absurd() {
        let beam = BeamDef {
            from: Vec2::ZERO,
            to: Vec2::ZERO,
            on: 1.0,
            off: 0.0,
            phase: 0.0,
            spin: 0.0,
            damage: 1.0,
        };
        for (x, sane) in [(5.0, true), (-1e9, false), (f32::INFINITY, false), (f32::NAN, false)] {
            let beam = BeamDef { to: Vec2 { x, y: 0.0 }, ..beam };
            let map = MapDef { beams: vec![beam], ..Default::default() };
            assert_eq!(map.is_sane(), sane, "{x}");
        }
    }
}
