//! Which key or button does what, and how that is written down. Free of Godot types: the numbers
//! are Godot's key codes, mouse buttons, joypad buttons and axes.
//!
//! There is one set of bindings for keyboard and mouse, and one for all gamepads.

use std::cell::Cell;
use std::collections::BTreeMap;

/// Format of the saved bindings. Files without a number are from before there were any.
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Keyboard and mouse.
    Keyboard,
    Pad,
}

/// Something that can be pressed. Physical positions rather than letters for keys, so that WASD
/// is in the same place on every layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Key(i32),
    Mouse(i32),
    Button(i32),
    /// An axis and whether its positive half is meant. Sticks go by what they are for rather than
    /// where they are: 0 and 1 are the stick for moving, 2 and 3 the one for aiming.
    Axis(i32, bool),
}

pub mod pad {
    //! Godot's numbers for the buttons and axes of gamepads.
    pub const A: i32 = 0;
    pub const B: i32 = 1;
    pub const X: i32 = 2;
    pub const Y: i32 = 3;
    pub const BACK: i32 = 4;
    pub const START: i32 = 6;
    /// Pressing the sticks.
    pub const L3: i32 = 7;
    pub const R3: i32 = 8;
    pub const LB: i32 = 9;
    pub const RB: i32 = 10;
    pub const UP: i32 = 11;
    pub const DOWN: i32 = 12;
    pub const LEFT: i32 = 13;
    pub const RIGHT: i32 = 14;
    pub const LT: i32 = 4;
    pub const RT: i32 = 5;
    /// The first axis of either stick.
    pub const MOVE: i32 = 0;
    pub const AIM: i32 = 2;
}

const SPECIAL: i32 = 1 << 22;
pub const ESCAPE: i32 = SPECIAL + 1;
pub const TAB: i32 = SPECIAL + 2;
pub const BACKSPACE: i32 = SPECIAL + 4;
pub const ENTER: i32 = SPECIAL + 5;
pub const KP_ENTER: i32 = SPECIAL + 6;
pub const DELETE: i32 = SPECIAL + 8;
pub const KEY_LEFT: i32 = SPECIAL + 15;
pub const KEY_UP: i32 = SPECIAL + 16;
pub const KEY_RIGHT: i32 = SPECIAL + 17;
pub const KEY_DOWN: i32 = SPECIAL + 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Deed {
    Left,
    Right,
    Jump,
    Down,
    Fire,
    Pulse,
    Reload,
    Pick1,
    Pick2,
    Pick3,
    Emote1,
    Emote2,
    Emote3,
    Emote4,
    Scores,
    Pause,
    /// Opens the quick chat menu.
    Chat,
    /// For votes about removing somebody.
    VoteYes,
    VoteNo,
}

use Deed::*;

impl Deed {
    pub const ALL: [Self; 19] = [
        Left, Right, Jump, Down, Fire, Pulse, Reload, Pick1, Pick2, Pick3, Emote1, Emote2, Emote3,
        Emote4, Scores, Pause, Chat, VoteYes, VoteNo,
    ];
    pub const PICKS: [Self; 3] = [Pick1, Pick2, Pick3];
    pub const EMOTES: [Self; 4] = [Emote1, Emote2, Emote3, Emote4];

    /// For files and scripts.
    pub fn id(self) -> &'static str {
        match self {
            Left => "left",
            Right => "right",
            Jump => "jump",
            Down => "down",
            Fire => "fire",
            Pulse => "pulse",
            Reload => "reload",
            Pick1 => "pick_1",
            Pick2 => "pick_2",
            Pick3 => "pick_3",
            Emote1 => "emote_1",
            Emote2 => "emote_2",
            Emote3 => "emote_3",
            Emote4 => "emote_4",
            Scores => "scoreboard",
            Pause => "pause",
            Chat => "chat",
            VoteYes => "vote_yes",
            VoteNo => "vote_no",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Left => "Roll left",
            Right => "Roll right",
            Jump => "Jump, wall jump",
            Down => "Slam, drop through",
            Fire => "Fire",
            Pulse => "Pulse",
            Reload => "Reload",
            Pick1 => "Take card 1",
            Pick2 => "Take card 2",
            Pick3 => "Take card 3",
            Emote1 => "Emote: laugh",
            Emote2 => "Emote: heart",
            Emote3 => "Emote: angry",
            Emote4 => "Emote: wow",
            Scores => "Scoreboard",
            Pause => "Pause",
            Chat => "Quick chat",
            VoteYes => "Vote yes",
            VoteNo => "Vote no",
        }
    }
    /// `game_left`, `pick_1` or `quick_pick_1`, as in `--press`.
    pub fn parse(name: &str) -> Option<Self> {
        let name = name.strip_prefix("game_").or(name.strip_prefix("quick_")).unwrap_or(name);
        Self::ALL.into_iter().find(|d| d.id() == name)
    }

    /// Whether both can be wanted at the same moment. While there are cards to take, the keys
    /// for emotes are free for that.
    fn meets(self, other: Self) -> bool {
        let pick = |d: Self| Self::PICKS.contains(&d);
        let emote = |d: Self| Self::EMOTES.contains(&d);
        self != other && !(pick(self) && emote(other)) && !(emote(self) && pick(other))
    }

    fn defaults(self, kind: Kind) -> &'static [Source] {
        use Source::{Axis, Button, Key, Mouse};
        match (kind, self) {
            (Kind::Keyboard, d) => match d {
                Left => &[Key(65), Key(KEY_LEFT)],
                Right => &[Key(68), Key(KEY_RIGHT)],
                Jump => &[Key(87), Key(32), Key(KEY_UP)],
                Down => &[Key(83), Key(KEY_DOWN)],
                Fire => &[Mouse(1)],
                Pulse => &[Mouse(2)],
                Reload => &[Key(82)],
                Pick1 | Emote1 => &[Key(49)],
                Pick2 | Emote2 => &[Key(50)],
                Pick3 | Emote3 => &[Key(51)],
                Emote4 => &[Key(52)],
                Scores => &[Key(TAB)],
                Pause => &[Key(ESCAPE)],
                Chat => &[Key(84)],
                VoteYes => &[Key(89)],
                VoteNo => &[Key(78)],
            },
            (Kind::Pad, d) => match d {
                Left => &[Axis(pad::MOVE, false)],
                Right => &[Axis(pad::MOVE, true)],
                Jump => &[Button(pad::A), Button(pad::LB)],
                Down => &[Axis(pad::MOVE + 1, true)],
                Fire => &[Axis(pad::RT, true)],
                Pulse => &[Axis(pad::LT, true), Button(pad::RB)],
                Reload => &[Button(pad::X)],
                Emote1 | Pick2 => &[Button(pad::UP)],
                Emote2 | Pick3 => &[Button(pad::RIGHT)],
                Emote3 => &[Button(pad::DOWN)],
                Emote4 | Pick1 => &[Button(pad::LEFT)],
                Scores => &[Button(pad::BACK)],
                Pause => &[Button(pad::START)],
                Chat => &[Button(pad::Y)],
                VoteYes => &[Button(pad::L3)],
                VoteNo => &[Button(pad::R3)],
            },
        }
    }
}

/// How many alternatives there can be for one deed.
pub fn places(kind: Kind) -> usize {
    match kind {
        Kind::Keyboard => 3,
        Kind::Pad => 2,
    }
}

type Set = [Option<Source>; 3];

fn set(sources: impl IntoIterator<Item = Source>) -> Set {
    let mut out = [None; 3];
    out.iter_mut().zip(sources).for_each(|(slot, s)| *slot = Some(s));
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    sets: BTreeMap<(Kind, Deed), Set>,
    /// Move with the right stick and aim with the left one.
    pub swap_sticks: bool,
    /// Share of a stick's way that does nothing.
    pub move_dead: f32,
    pub aim_dead: f32,
    /// How fast the aim follows the stick; 1 = at once.
    pub aim_speed: f32,
    /// Deeds that the file being read has mentioned.
    read: Vec<(Kind, Deed)>,
    version: u32,
}

impl Default for Controls {
    fn default() -> Self {
        let mut c = Self {
            sets: BTreeMap::new(),
            swap_sticks: false,
            move_dead: 0.3,
            aim_dead: 0.3,
            aim_speed: 1.0,
            read: vec![],
            version: 0,
        };
        c.reset(Kind::Keyboard);
        c.reset(Kind::Pad);
        c
    }
}

/// Somebody else has this key already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub deed: Deed,
    pub place: usize,
}

impl Controls {
    pub fn reset(&mut self, kind: Kind) {
        for deed in Deed::ALL {
            self.sets.insert((kind, deed), set(deed.defaults(kind).iter().copied()));
        }
        if kind == Kind::Pad {
            (self.swap_sticks, self.move_dead) = (false, 0.3);
            (self.aim_dead, self.aim_speed) = (0.3, 1.0);
        }
    }

    pub fn get(&self, kind: Kind, deed: Deed) -> &Set {
        &self.sets[&(kind, deed)]
    }
    pub fn sources(&self, kind: Kind, deed: Deed) -> impl Iterator<Item = Source> + '_ {
        self.get(kind, deed).iter().flatten().copied()
    }

    /// Who would get into the way if `deed` had `source`, too.
    pub fn conflict(&self, kind: Kind, deed: Deed, source: Source) -> Option<Conflict> {
        Deed::ALL.into_iter().filter(|d| d.meets(deed)).find_map(|deed| {
            let place = self.get(kind, deed).iter().position(|s| *s == Some(source))?;
            Some(Conflict { deed, place })
        })
    }

    /// Assigns (or with `None`, clears) one place. A key that is in another place of the same
    /// deed moves. A deed in conflict gets what was here before in exchange.
    pub fn bind(&mut self, kind: Kind, deed: Deed, place: usize, source: Option<Source>) {
        let before = self.get(kind, deed)[place];
        if let Some(source) = source {
            let moves = self.get(kind, deed).contains(&Some(source));
            while let Some(c) = self.conflict(kind, deed, source) {
                // In exchange, but only once, and without causing the next conflict: nobody else
                // whom that deed meets may have it. (There can be several, such as a card and an
                // emote.) If the key only moves, this deed keeps the other one, too.
                let free = before.filter(|&b| {
                    let has = |d: Deed| self.get(kind, d).contains(&Some(b));
                    let taken = |d: Deed| d != deed && (d == c.deed || d.meets(c.deed)) && has(d);
                    !moves && !Deed::ALL.into_iter().any(taken)
                });
                self.sets.get_mut(&(kind, c.deed)).expect("all are there")[c.place] = free;
            }
        }
        let set = self.sets.get_mut(&(kind, deed)).expect("all are there");
        if source.is_some()
            && let Some(old) = set.iter().position(|s| *s == source)
        {
            set[old] = before;
        }
        set[place] = source;
    }

    // ---------------------------------------------------------------- file

    /// Takes a line of the settings file, if it is one of ours.
    pub fn read(&mut self, key: &str, value: &str) -> bool {
        let unit = |slot: &mut f32, min: f32, max: f32| {
            *slot = value.parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or(*slot);
            *slot = slot.clamp(min, max);
        };
        match key {
            "controls_version" => self.version = value.parse().unwrap_or(0),
            "swap_sticks" => self.swap_sticks = value == "true",
            "move_dead_zone" => unit(&mut self.move_dead, 0.05, 0.8),
            "aim_dead_zone" => unit(&mut self.aim_dead, 0.05, 0.8),
            "aim_speed" => unit(&mut self.aim_speed, 0.1, 1.0),
            _ => {
                let (kind, deed) = match key.split_once('.') {
                    Some(("keys", deed)) => (Kind::Keyboard, deed),
                    Some(("pad", deed)) => (Kind::Pad, deed),
                    _ => return false,
                };
                // From a later version, perhaps.
                let Some(deed) = Deed::ALL.into_iter().find(|d| d.id() == deed) else {
                    return true;
                };
                let words = value.trim_matches('"').split_whitespace();
                let mut sources: Vec<Source> = vec![];
                for s in words.filter_map(Source::parse).filter(|s| s.kind() == kind) {
                    if !sources.contains(&s) && sources.len() < places(kind) {
                        sources.push(s);
                    }
                }
                self.sets.insert((kind, deed), set(sources));
                self.read.push((kind, deed));
            }
        }
        true
    }

    /// After the last line: deeds that the file does not know keep those of their default keys
    /// that are still free.
    pub fn read_all(&mut self) {
        let read = std::mem::take(&mut self.read);
        if read.is_empty() {
            return;
        }
        let old: Vec<_> = self.sets.keys().copied().filter(|k| !read.contains(k)).collect();
        for &key in &old {
            self.sets.insert(key, [None; 3]);
        }
        for (kind, deed) in old {
            let free = deed.defaults(kind).iter().copied();
            let free: Vec<_> = free.filter(|&s| self.conflict(kind, deed, s).is_none()).collect();
            self.sets.insert((kind, deed), set(free));
        }
        self.version = 0;
    }

    pub fn to_text(&self) -> String {
        let mut out = format!(
            "[controls]\ncontrols_version={VERSION}\nswap_sticks={}\nmove_dead_zone={:.2}\n\
             aim_dead_zone={:.2}\naim_speed={:.2}\n",
            self.swap_sticks, self.move_dead, self.aim_dead, self.aim_speed
        );
        for (&(kind, deed), set) in &self.sets {
            let prefix = if kind == Kind::Keyboard { "keys" } else { "pad" };
            let words: Vec<String> = set.iter().flatten().map(|s| s.word()).collect();
            out += &format!("{prefix}.{}=\"{}\"\n", deed.id(), words.join(" "));
        }
        out
    }

    // ---------------------------------------------------------------- words

    /// What to press, in as few words as possible: `Space`, `A`, `RT`.
    pub fn label(&self, kind: Kind, deed: Deed) -> String {
        self.sources(kind, deed).next().map_or("(not set)".into(), |s| s.label())
    }
}

type NameKey = fn(i32) -> String;

thread_local! {
    /// Names keys according to the keyboard's layout; set by whoever has access to the engine.
    static KEY_NAMES: Cell<Option<NameKey>> = const { Cell::new(None) };
}
pub fn name_keys_with(f: NameKey) {
    KEY_NAMES.set(Some(f));
}

impl Source {
    pub fn kind(self) -> Kind {
        match self {
            Self::Key(_) | Self::Mouse(_) => Kind::Keyboard,
            Self::Button(_) | Self::Axis(..) => Kind::Pad,
        }
    }

    fn word(self) -> String {
        match self {
            Self::Key(k) => format!("k{k}"),
            Self::Mouse(b) => format!("m{b}"),
            Self::Button(b) => format!("b{b}"),
            Self::Axis(a, up) => format!("a{a}{}", if up { '+' } else { '-' }),
        }
    }
    fn parse(word: &str) -> Option<Self> {
        let (kind, rest) = word.split_at_checked(1)?;
        let number = |s: &str| s.parse::<i32>().ok().filter(|n| *n >= 0);
        Some(match kind {
            "k" => Self::Key(number(rest).filter(|k| *k > 0)?),
            "m" => Self::Mouse(number(rest).filter(|b| (1..=9).contains(b))?),
            "b" => Self::Button(number(rest).filter(|b| *b < 128)?),
            "a" => {
                let axis = number(rest.trim_end_matches(['+', '-'])).filter(|a| *a < 10)?;
                Self::Axis(axis, rest.ends_with('+'))
            }
            _ => return None,
        })
    }

    /// What it says on the key.
    pub fn label(self) -> String {
        let fixed = match self {
            Self::Key(k) => match k {
                32 => "Space",
                ESCAPE => "Esc",
                ENTER => "Enter",
                TAB => "Tab",
                DELETE => "Del",
                KEY_LEFT => "Left",
                KEY_UP => "Up",
                KEY_RIGHT => "Right",
                KEY_DOWN => "Down",
                _ => match KEY_NAMES.get() {
                    Some(name) => return name(k),
                    None if (33..127).contains(&k) => return (k as u8 as char).to_string(),
                    None => return format!("Key {k}"),
                },
            },
            Self::Mouse(b) => match b {
                1 => "Left click",
                2 => "Right click",
                3 => "Middle click",
                4 => "Wheel up",
                5 => "Wheel down",
                _ => return format!("Mouse {b}"),
            },
            Self::Button(b) => match b {
                pad::A => "A",
                pad::B => "B",
                pad::X => "X",
                pad::Y => "Y",
                pad::BACK => "View",
                5 => "Guide",
                pad::START => "Menu",
                7 => "L-stick click",
                8 => "R-stick click",
                pad::LB => "LB",
                pad::RB => "RB",
                pad::UP => "D-pad up",
                pad::DOWN => "D-pad down",
                pad::LEFT => "D-pad left",
                pad::RIGHT => "D-pad right",
                _ => return format!("Button {b}"),
            },
            Self::Axis(axis, up) => match (axis, up) {
                (0, false) => "Move left",
                (0, true) => "Move right",
                (1, false) => "Move up",
                (1, true) => "Move down",
                (2, false) => "Aim left",
                (2, true) => "Aim right",
                (3, false) => "Aim up",
                (3, true) => "Aim down",
                (pad::LT, _) => "LT",
                (pad::RT, _) => "RT",
                _ => return format!("Axis {axis}"),
            },
        };
        fixed.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Keyboard, Pad};

    fn read(text: &str) -> Controls {
        let mut c = Controls::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                c.read(k, v);
            }
        }
        c.read_all();
        c
    }

    #[test]
    fn defaults_do_not_collide() {
        let c = Controls::default();
        for kind in [Keyboard, Pad] {
            for deed in Deed::ALL {
                assert!(c.sources(kind, deed).count() > 0, "{deed:?}");
                for s in c.sources(kind, deed) {
                    assert_eq!(c.conflict(kind, deed, s), None, "{deed:?} {s:?}");
                    assert_eq!(s.kind(), kind);
                }
            }
        }
    }

    #[test]
    fn round_trips() {
        let mut c = Controls { swap_sticks: true, aim_speed: 0.5, ..Default::default() };
        c.bind(Keyboard, Jump, 1, Some(Source::Key(70)));
        c.bind(Keyboard, Fire, 0, None);
        c.bind(Pad, Fire, 1, Some(Source::Button(pad::Y)));
        assert_eq!(read(&c.to_text()), c);
        assert_eq!(c.label(Keyboard, Fire), "(not set)");
        assert_eq!(c.label(Pad, Fire), "RT");
    }

    #[test]
    fn old_and_damaged_files() {
        assert_eq!(read("name=\"x\"\nmusic=0.5"), Controls::default());
        // A deed that did not exist yet gets its default keys, except those taken since.
        let c = read("controls_version=1\nkeys.jump=\"k82 k32\"\nkeys.dance=\"k1\"");
        assert_eq!(c.get(Keyboard, Jump), &[Some(Source::Key(82)), Some(Source::Key(32)), None]);
        assert_eq!(c.sources(Keyboard, Reload).count(), 0);
        assert_eq!(c.get(Pad, Jump), Controls::default().get(Pad, Jump));
        // Nonsense is left out; so is what belongs to the other device.
        let c = read("keys.fire=\"m1 m99 zz b0 k m1\"\naim_speed=NaN\nmove_dead_zone=7");
        assert_eq!(c.get(Keyboard, Fire), &[Some(Source::Mouse(1)), None, None]);
        assert_eq!((c.aim_speed, c.move_dead), (1.0, 0.8));
    }

    #[test]
    fn conflicts_are_found_and_swapped() {
        let mut c = Controls::default();
        let r = Source::Key(82);
        assert_eq!(c.conflict(Keyboard, Fire, r), Some(Conflict { deed: Reload, place: 0 }));
        c.bind(Keyboard, Fire, 0, Some(r));
        assert_eq!(c.label(Keyboard, Fire), "R");
        assert_eq!(c.label(Keyboard, Reload), "Left click");
        // Emotes and cards are never wanted at the same time.
        assert_eq!(c.conflict(Keyboard, Pick1, Source::Key(52)), None);
        assert!(c.conflict(Keyboard, Pick1, Source::Key(49)).is_none());
        // Moving within a deed exchanges places.
        c.bind(Keyboard, Jump, 0, Some(Source::Key(32)));
        let jump: Vec<_> = c.sources(Keyboard, Jump).map(|s| s.label()).collect();
        assert_eq!(jump, ["Space", "W", "Up"]);
        // Into an empty place: the other deed just loses it.
        c.bind(Keyboard, Pulse, 2, Some(Source::Key(TAB)));
        assert_eq!(c.sources(Keyboard, Scores).count(), 0);
        c.reset(Keyboard);
        assert_eq!(c, Controls::default());
    }

    /// A key shared by a card and an emote, wanted by something that conflicts with both.
    #[test]
    fn swapping_with_two_at_once() {
        let mut c = Controls::default();
        c.bind(Keyboard, Fire, 0, Some(Source::Key(49)));
        for deed in Deed::ALL {
            for s in c.sources(Keyboard, deed) {
                assert_eq!(c.conflict(Keyboard, deed, s), None, "{deed:?} {s:?}");
            }
        }
        assert_eq!(c.label(Keyboard, Fire), "1");
        assert_eq!(c.label(Keyboard, Pick1), "Left click");
    }

    /// Whatever is changed, and changed again, no key ever means two things at the same moment.
    #[test]
    fn no_exchange_causes_a_conflict() {
        let clash = |c: &Controls, kind: Kind| {
            Deed::ALL.into_iter().find_map(|deed| {
                let mut sources = c.sources(kind, deed);
                sources.find_map(|s| Some((deed, s, c.conflict(kind, deed, s)?.deed)))
            })
        };
        for kind in [Keyboard, Pad] {
            let first = Controls::default();
            let sources: std::collections::BTreeSet<Source> =
                Deed::ALL.into_iter().flat_map(|d| first.sources(kind, d)).collect();
            let binds: Vec<_> = Deed::ALL
                .into_iter()
                .flat_map(|d| (0..places(kind)).map(move |p| (d, p)))
                .flat_map(|(d, p)| sources.iter().map(move |&s| (d, p, s)))
                .collect();
            let mut long = first.clone();
            for (i, &(deed, place, source)) in binds.iter().enumerate() {
                let mut c = first.clone();
                c.bind(kind, deed, place, Some(source));
                assert_eq!(clash(&c, kind), None, "{deed:?} {place} {source:?}");
                assert!(c.get(kind, deed).contains(&Some(source)));
                // Far apart, so that they have little to do with each other.
                let (deed, place, source) = binds[i * 7919 % binds.len()];
                long.bind(kind, deed, place, Some(source));
                assert_eq!(clash(&long, kind), None, "{deed:?} {place} {source:?} after {i}");
            }
        }
        // What was reported: jumping would have shown an emote as well.
        let mut c = Controls::default();
        c.bind(Keyboard, Pick1, 0, Some(Source::Key(87)));
        assert_eq!(
            c.get(Keyboard, Jump),
            &[None, Some(Source::Key(32)), Some(Source::Key(KEY_UP))]
        );
        assert_eq!(c.label(Keyboard, Emote1), "1");
    }

    #[test]
    fn names_in_scripts() {
        assert_eq!(Deed::parse("game_fire"), Some(Fire));
        assert_eq!(Deed::parse("game_emote_2"), Some(Emote2));
        assert_eq!(Deed::parse("quick_pick_3"), Some(Pick3));
        assert_eq!(Deed::parse("pick_1"), Some(Pick1));
        assert_eq!(Deed::parse("ui_accept"), None);
    }
}
