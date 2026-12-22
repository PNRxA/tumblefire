//! "How to play": what to try next, in a room of its own with a very mild opponent. This only
//! watches what happens and says what comes next; nothing in here can stop anybody from doing
//! anything, and every step can be skipped. Free of Godot types.

use crate::controls::Deed;
use std::collections::BTreeMap;
use tumblefire_core::cards::CardId;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{RoomConfig, Timing};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    #[default]
    Move,
    Jump,
    WallJump,
    Shoot,
    Reload,
    Pulse,
    Fight,
    Card,
    Done,
}

impl Step {
    pub const ALL: [Step; 8] = [
        Self::Move,
        Self::Jump,
        Self::WallJump,
        Self::Shoot,
        Self::Reload,
        Self::Pulse,
        Self::Fight,
        Self::Card,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Move => "Roll about",
            Self::Jump => "Hop",
            Self::WallJump => "Jump off a wall",
            Self::Shoot => "Break some crates",
            Self::Reload => "Reload",
            Self::Pulse => "Make some space",
            Self::Fight => "Win a round",
            Self::Card => "Take a card",
            Self::Done => "That is all there is to it!",
        }
    }
    /// `{}` stands for the keys, which are drawn before the text.
    pub fn text(self) -> &'static str {
        match self {
            Self::Move => "Move left and right.",
            Self::Jump => "Hold it longer to get higher.",
            Self::WallJump => "Jump at the wall on the right, and once more while you touch it.",
            Self::Shoot => "Aim at the crates on the left. Every shot pushes you back a little.",
            Self::Reload => {
                "Fire a shot, then fill up again. Out of bullets, it happens by itself."
            }
            Self::Pulse => "Pushes everything away, even bullets. Then it has to recharge.",
            Self::Fight => "Here comes a beginner. Shoot it, or push it into something.",
            Self::Card => "Between rounds you choose cards. They add up, for better or worse.",
            Self::Done => "",
        }
    }
    /// What it takes; empty if that depends on the device.
    pub fn deeds(self) -> &'static [Deed] {
        match self {
            Self::Move => &[Deed::Left, Deed::Right],
            Self::Jump | Self::WallJump => &[Deed::Jump],
            Self::Shoot | Self::Fight => &[Deed::Fire],
            Self::Reload => &[Deed::Reload],
            Self::Pulse => &[Deed::Pulse],
            Self::Card => &[Deed::Pick1, Deed::Pick2, Deed::Pick3],
            Self::Done => &[],
        }
    }
}

/// Metres to move.
const WAY: f32 = 8.0;
/// Enough shooting even if nothing gets hit.
const PLENTY: u32 = 14;
/// Rounds after which it does not matter who wins.
const PATIENCE: u32 = 3;
/// Seconds of praise between two steps.
const PRAISE: f32 = 1.1;
/// How many steps somebody has to have done to have learned something.
const ENOUGH: usize = 5;

/// What to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Coach {
    pub step: Step,
    /// How much of it is done, 0..=1.
    pub share: f32,
    /// Seconds since it came up.
    pub age: f32,
    /// It has just been done.
    pub praise: bool,
    /// Really done, not skipped.
    pub done: Vec<Step>,
    /// Cards are being chosen, whatever step it is.
    pub cards: bool,
}

/// What the room should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Somebody to fight.
    Opponent,
    /// It is over; `true` if enough was learned to call it that.
    Finish(bool),
}

#[derive(Default)]
pub struct Tutorial {
    step: Step,
    age: f32,
    /// Seconds of praise left.
    praise: Option<f32>,
    done: Vec<Step>,
    /// Everything that has been done so far, for steps of which it is a part.
    way: f32,
    at: BTreeMap<PlayerId, f32>,
    jumps: u32,
    wall_jumps: u32,
    broken: u32,
    shots: u32,
    reloads: u32,
    pulses: u32,
    wins: u32,
    rounds: u32,
    picks: Vec<CardId>,
    cards: bool,
    called: bool,
    finished: bool,
}

impl Tutorial {
    fn share(&self) -> f32 {
        let of = |n: u32, need: u32| n as f32 / need as f32;
        let share = match self.step {
            Step::Move => self.way / WAY,
            Step::Jump => of(self.jumps, 2),
            Step::WallJump => of(self.wall_jumps, 1),
            Step::Shoot => of(self.broken, 2).max(of(self.shots, PLENTY)),
            Step::Reload => of(self.reloads, 1),
            Step::Pulse => of(self.pulses, 1),
            // Losing teaches something, too.
            Step::Fight => of(self.wins, 1).max(of(self.rounds, PATIENCE)),
            Step::Card => of(self.picks.len() as u32, 1),
            Step::Done => 1.0,
        };
        share.min(1.0)
    }

    pub fn coach(&self) -> Coach {
        Coach {
            step: self.step,
            share: self.share(),
            age: self.age,
            praise: self.praise.is_some(),
            done: self.done.clone(),
            cards: self.cards,
        }
    }

    /// Every frame. `locals` are the people playing here.
    pub fn observe(
        &mut self,
        locals: &[PlayerId],
        states: &[PlayerState],
        events: &[GameEvent],
        dt: f32,
    ) -> Vec<Wish> {
        self.age += dt;
        let me = |id: &PlayerId| locals.contains(id);
        // Whoever gets going first shows it to the others.
        let mut at = BTreeMap::new();
        for s in states.iter().filter(|s| me(&s.id) && s.alive()) {
            let x = s.pos.get().x;
            // Not when put somewhere else; but slow machines show big steps.
            let d = self.at.get(&s.id).map_or(0.0, |before| (before - x).abs());
            self.way += if d < 3.0 { d } else { 0.0 };
            at.insert(s.id, x);
        }
        self.at = at;
        for event in events {
            match event {
                GameEvent::Jumped { id, kind, .. } if me(id) => {
                    self.jumps += 1;
                    self.wall_jumps += (*kind == JumpKind::Wall) as u32;
                }
                GameEvent::PropDestroyed { by: Some(id), .. } if me(id) => self.broken += 1,
                GameEvent::ShotFired { id, .. } if me(id) => self.shots += 1,
                // From the beginning of the step: it happens all the time while shooting.
                GameEvent::ReloadStarted { id, .. } if me(id) && self.step == Step::Reload => {
                    self.reloads += 1;
                }
                GameEvent::PulseUsed { id, .. } if me(id) => self.pulses += 1,
                GameEvent::RoundEnded { winner, .. } => {
                    self.rounds += 1;
                    self.wins += winner.as_ref().is_some_and(me) as u32;
                }
                GameEvent::CardPicked { id, card, .. } if me(id) => self.picks.push(*card),
                GameEvent::PhaseChanged(info) => self.cards = info.phase == Phase::CardPick,
                _ => {}
            }
        }

        let mut wishes = vec![];
        if let Some(left) = &mut self.praise {
            *left -= dt;
            if *left <= 0.0 {
                self.advance();
            }
        } else if self.step != Step::Done && self.share() >= 1.0 {
            self.done.push(self.step);
            self.praise = Some(PRAISE);
        }
        if self.step >= Step::Fight && self.step != Step::Done && !self.called {
            self.called = true;
            wishes.push(Wish::Opponent);
        }
        if self.step == Step::Done && !self.finished {
            self.finished = true;
            wishes.push(Wish::Finish(self.done.len() >= ENOUGH));
        }
        wishes
    }

    fn advance(&mut self) {
        self.praise = None;
        self.age = 0.0;
        let next =
            Step::ALL.iter().position(|s| *s == self.step).map_or(Step::ALL.len(), |i| i + 1);
        self.step = Step::ALL.get(next).copied().unwrap_or(Step::Done);
    }

    /// On to the next step.
    pub fn skip(&mut self) {
        if self.step != Step::Done {
            self.advance();
        }
    }
}

/// A small room: crates to shoot on the left, walls to jump off on the right.
pub fn map() -> MapDef {
    let wall = |x: f32, y: f32, w: f32, h: f32| StaticDef::block(x, y, w, h);
    let floor = 7.0;
    let mut props = vec![];
    for (x, n) in [(-12.6, 2), (-11.4, 1), (-10.2, 3)] {
        for i in 0..n {
            let size = 1.1;
            let y = 2.5 - (size + 0.02) * (i as f32 + 0.5);
            let shape = Shape::rect(size, size);
            props.push(PropDef::new(PropKind::Crate, shape, vec2(x, y)).density(0.7).hp(50.0));
        }
    }
    MapDef {
        name: "Classroom".into(),
        theme: Theme::Meadow,
        half_size: vec2(16.0, 9.0),
        kill_margin: 3.0,
        statics: vec![
            wall(0.0, floor + 1.0, 32.0, 2.0),
            // Higher than anybody gets
            wall(-15.5, -3.0, 1.0, 20.0),
            wall(15.5, -3.0, 1.0, 20.0),
            // The shelf with the crates
            wall(-11.4, 2.75, 4.2, 0.5),
            // The shaft
            wall(10.6, 2.4, 1.0, 5.2),
            wall(8.6, 0.0, 3.0, 0.4).one_way(),
            wall(-3.6, 4.4, 4.0, 0.3).one_way(),
            wall(3.2, 2.4, 4.0, 0.3).one_way(),
        ],
        props,
        spawns: [-7.0, 7.0, -4.5, 4.5, -2.0, 2.0, -8.5, 8.5].map(|x| vec2(x, floor - 0.6)).into(),
        ..Default::default()
    }
}

pub fn room(seed: u64) -> RoomConfig {
    RoomConfig {
        maps: vec![map()],
        bot_fill: 0,
        points_to_win: 5,
        mutators: Mutators::WINNER_PICKS,
        // Nobody is in a hurry here.
        timing: Timing { sudden_death_after: 600.0, ..Default::default() },
        seed,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Local;
    use crate::session::Session;
    use tumblefire_core::DT;
    use tumblefire_core::maps::validate_fully;

    fn observe(t: &mut Tutorial, events: &[GameEvent]) -> Vec<Wish> {
        let mut out = t.observe(&[1], &[], events, 0.016);
        for _ in 0..((PRAISE / 0.1) as u32 + 2) {
            out.extend(t.observe(&[1], &[], &[], 0.1));
        }
        out
    }
    fn jump(id: PlayerId, kind: JumpKind) -> GameEvent {
        GameEvent::Jumped { id, pos: vec2(0.0, 0.0).into(), kind }
    }

    #[test]
    fn steps_follow_from_what_happens() {
        let mut t = Tutorial { way: WAY, ..Default::default() };
        observe(&mut t, &[]);
        assert_eq!((t.step, &t.done[..]), (Step::Jump, &[Step::Move][..]));
        // Others do not count.
        observe(&mut t, &[jump(2, JumpKind::Ground), jump(2, JumpKind::Ground)]);
        assert_eq!((t.step, t.share()), (Step::Jump, 0.0));
        // Somebody who already knows the next step is through with both.
        observe(&mut t, &[jump(1, JumpKind::Ground), jump(1, JumpKind::Wall)]);
        observe(&mut t, &[]);
        assert_eq!(t.step, Step::Shoot);
        let shot = GameEvent::ShotFired {
            id: 1,
            pos: vec2(0.0, 0.0).into(),
            dir: 0.0.into(),
            kind: BulletFlags::empty(),
            pellets: 1,
        };
        // Reloading while practising to shoot is not the lesson about reloading.
        let mut shots = vec![shot; PLENTY as usize];
        shots.push(GameEvent::ReloadStarted { id: 1, ticks: 60 });
        observe(&mut t, &shots);
        assert_eq!((t.step, t.share()), (Step::Reload, 0.0));
        observe(&mut t, &[GameEvent::ReloadStarted { id: 1, ticks: 60 }]);
        assert_eq!(t.step, Step::Pulse);
        let pulse = GameEvent::PulseUsed { id: 1, pos: vec2(0.0, 0.0).into(), radius: 2.0.into() };
        assert_eq!(observe(&mut t, &[pulse]), [Wish::Opponent]);
        // A lost round changes nothing, but there is a card.
        let ended = |id| GameEvent::RoundEnded {
            winner: Some(id),
            scores: vec![],
            team: None,
            team_scores: vec![],
        };
        let phase =
            |phase| GameEvent::PhaseChanged(PhaseInfo { phase, round: 1, ticks_left: None });
        assert!(observe(&mut t, &[ended(2), phase(Phase::CardPick)]).is_empty());
        assert!(t.coach().cards && t.step == Step::Fight);
        observe(&mut t, &[phase(Phase::Playing), ended(1)]);
        assert_eq!(t.step, Step::Card);
        let picked = GameEvent::CardPicked { id: 1, card: CardId(0), auto: false };
        assert_eq!(observe(&mut t, &[picked]), [Wish::Finish(true)]);
        assert_eq!((t.step, t.done.len()), (Step::Done, 8));
        assert!(observe(&mut t, &[]).is_empty());
    }

    #[test]
    fn everything_can_be_skipped() {
        let mut t = Tutorial::default();
        let mut wishes = vec![];
        for _ in 0..20 {
            t.skip();
            wishes.extend(t.observe(&[1], &[], &[], 0.016));
        }
        assert_eq!(wishes, [Wish::Opponent, Wish::Finish(false)]);
        assert!(t.done.is_empty());
    }

    #[test]
    fn the_map_is_a_good_one() {
        validate_fully(&map()).unwrap();
    }

    /// The whole way with a real room, by somebody who presses everything.
    #[test]
    fn can_be_finished_for_real() {
        let hello = Hello {
            version: PROTOCOL_VERSION,
            name: "Pupil".into(),
            look: PlayerLook::default(),
            room: RoomSelector::Quick,
            rejoin: None,
            spectate: false,
        };
        let mut session = Session::new(0, Box::new(Local::new(hello, room(5))), false);
        let mut t = Tutorial::default();
        let mut wishes = vec![];
        for i in 0..60 * 400u32 {
            session.poll(DT as f64);
            let events = session.advance(DT as f64);
            for (_, event) in session.take_private() {
                if let GameEvent::CardOffered(offer) = event {
                    let pick = ClientMsg::PickCard { offer_id: offer.offer_id, index: 0 };
                    session.send(0, pick);
                }
            }
            let Some(me) = session.id_of(0) else { continue };
            let states: Vec<_> = session.frame.players.iter().map(|p| p.state).collect();
            for wish in t.observe(&[me], &states, &events, DT) {
                if wish == Wish::Opponent {
                    let level = BotLevel::Beginner;
                    session.send(0, ClientMsg::AddBot { level, team: None });
                }
                wishes.push(wish);
            }
            if t.step == Step::Done {
                break;
            }
            let foe = states.iter().find(|s| s.id != me && s.alive()).map(|s| s.pos.get());
            let at = session.position(0);
            let (mut right, mut aim, mut buttons) =
                (0.0, foe.unwrap_or(vec2(-11.0, 2.0)), Buttons::empty());
            match t.step {
                Step::Move => right = if i / 60 % 2 == 0 { 1.0 } else { -1.0 },
                Step::Jump => buttons.set(Buttons::JUMP, i % 40 < 10),
                Step::WallJump => {
                    right = 1.0;
                    buttons.set(Buttons::JUMP, i % 30 < 12);
                }
                Step::Reload => {
                    buttons.set(Buttons::FIRE, i % 60 < 3);
                    buttons.set(Buttons::RELOAD, (30..33).contains(&(i % 60)));
                }
                Step::Pulse => buttons.set(Buttons::PULSE, i % 20 < 3),
                _ => {
                    buttons.set(Buttons::FIRE, i % 12 < 4);
                    buttons.set(Buttons::JUMP, i % 90 < 10);
                    let to = aim.x - at.x;
                    right = if to.abs() > 5.0 { to.signum() * 0.8 } else { 0.0 };
                    aim += vec2(0.0, -0.1);
                }
            }
            let seq = session.next_seq(0);
            session.send(0, ClientMsg::Input(InputFrame::new(seq, right, aim, buttons)));
        }
        assert_eq!((t.step, t.done.len()), (Step::Done, 8), "{:?}", t.coach());
        assert_eq!(wishes, [Wish::Opponent, Wish::Finish(true)]);
    }
}
