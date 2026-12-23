//! What the rules of a room are called, when a change to them counts, ready-made sets of them,
//! and the form for editing them. Free of Godot types; [`super::lobby`] draws it.

use tumblefire_core::cards::CARDS;
use tumblefire_core::protocol::*;
use tumblefire_core::room::BotSpec;

pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "Last Blob Standing",
        Mode::KingOfTheHill => "King of the Hill",
        Mode::HotPotato => "Hot Potato",
        Mode::Stock => "Stock",
    }
}
/// For chips and lists.
pub fn mode_short(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "Last Blob",
        Mode::KingOfTheHill => "Hill",
        Mode::HotPotato => "Hot Potato",
        Mode::Stock => "Stock",
    }
}
pub fn mode_icon(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "skull",
        Mode::KingOfTheHill => "crown",
        Mode::HotPotato => "bomb",
        Mode::Stock => "heart",
    }
}
/// How a round is won, in a line.
pub fn mode_goal(setup: &RoundSetup) -> String {
    let teams = setup.teams > 0;
    match setup.mode {
        Mode::LastStanding if teams => "Knock out the other teams.".into(),
        Mode::LastStanding => "Be the last blob in one piece.".into(),
        Mode::KingOfTheHill => {
            let s = (setup.hold_ticks as f32 / 60.0).round();
            let who = if teams { "Hold the hill as a team" } else { "Be alone on the hill" };
            format!("{who} for {s:.0} seconds.")
        }
        Mode::HotPotato if teams => "Pass the bomb to another team before it blows.".into(),
        Mode::HotPotato => "Touch somebody to pass the bomb on.".into(),
        Mode::Stock => {
            if setup.lives == 1 {
                "One life each. Do not waste it.".into()
            } else {
                format!("{} lives each. Do not waste them.", setup.lives)
            }
        }
    }
}
/// For the page where one is chosen.
pub fn mode_about(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "Knock everybody out. The last one in one piece wins the round.",
        Mode::KingOfTheHill => "Be alone on the hill long enough. You come back when you go down.",
        Mode::HotPotato => "Touch somebody to pass the bomb. Guns only push.",
        Mode::Stock => "Everybody has a few lives. Outlast the others.",
    }
}

pub struct Twist {
    pub flag: Mutators,
    pub name: &'static str,
    pub about: &'static str,
    pub icon: &'static str,
}

pub const TWISTS: [Twist; 10] = [
    Twist {
        flag: Mutators::HEAD_START,
        name: "Head Start",
        about: "Everybody begins with three random cards.",
        icon: "plus",
    },
    Twist {
        flag: Mutators::SAME_FOR_ALL,
        name: "Same for All",
        about: "One random card before each round, the same for everybody.",
        icon: "twin",
    },
    Twist {
        flag: Mutators::DOUBLE_PICKS,
        name: "Double Picks",
        about: "Choose two cards after a round instead of one.",
        icon: "cards",
    },
    Twist {
        flag: Mutators::WINNER_PICKS,
        name: "Winner Picks",
        about: "The winner of a round chooses a card, too.",
        icon: "trophy",
    },
    Twist {
        flag: Mutators::MUSICAL_CARDS,
        name: "Musical Cards",
        about: "Before each round, everybody passes a card on.",
        icon: "swap",
    },
    Twist {
        flag: Mutators::LOW_GRAVITY,
        name: "Low Gravity",
        about: "Blobs and bullets float.",
        icon: "moon",
    },
    Twist {
        flag: Mutators::RUSH,
        name: "Rush",
        about: "The arena closes in after a few seconds.",
        icon: "hourglass",
    },
    Twist {
        flag: Mutators::ONE_HIT,
        name: "One Hit",
        about: "Any hit is the last.",
        icon: "skull",
    },
    Twist { flag: Mutators::GIANTS, name: "Giants", about: "Everybody is huge.", icon: "grow" },
    Twist {
        flag: Mutators::BIG_SHOVES,
        name: "Big Shoves",
        about: "Recoil, bullets and pulses push much harder.",
        icon: "fist",
    },
];

/// Those in force, in a fixed order.
pub fn twists(set: Mutators) -> impl Iterator<Item = &'static Twist> {
    TWISTS.iter().filter(move |t| set.contains(t.flag))
}

pub fn level_name(level: BotLevel) -> &'static str {
    match level {
        BotLevel::Beginner => "Beginner",
        BotLevel::Easy => "Easy",
        BotLevel::Medium => "Medium",
        BotLevel::Hard => "Hard",
        BotLevel::Expert => "Expert",
    }
}
pub fn level_color(level: BotLevel) -> u32 {
    match level {
        BotLevel::Beginner => 0x7ad1c2,
        BotLevel::Easy => 0x57b85f,
        BotLevel::Medium => 0x3f8fe0,
        BotLevel::Hard => 0xe8862e,
        BotLevel::Expert => 0xd63f5c,
    }
}
/// The one after it; after the last comes the first.
pub fn next_level(level: BotLevel) -> BotLevel {
    BotLevel::ALL[(level as usize + 1) % BotLevel::ALL.len()]
}

/// "2 teams", or "everybody for themselves".
pub fn teams_text(teams: u8) -> String {
    if teams == 0 { "Everybody for themselves".into() } else { format!("{teams} teams") }
}

// ---------------------------------------------------------------- when

/// When a change to a setting counts, as the server has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Now,
    NextRound,
    /// Offers and deals.
    NextCards,
    /// Ends the match that is on.
    NewMatch,
}

impl When {
    /// `live`: there is a match going on, rather than a warm-up or no room at all yet.
    pub fn note(self, live: bool) -> &'static str {
        match self {
            _ if !live => "",
            When::Now => "Right away",
            When::NextRound => "From the next round",
            When::NextCards => "From the next card pick",
            When::NewMatch => "Starts a new match",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Mode,
    Teams,
    FriendlyFire,
    Points,
    /// Hill or bomb seconds, lives.
    ModeNumber,
    Mutators,
    Maps,
    Cards,
    Public,
    MaxPlayers,
}

pub fn when(field: Field) -> When {
    match field {
        Field::Mode | Field::Teams => When::NewMatch,
        Field::FriendlyFire | Field::ModeNumber | Field::Mutators | Field::Maps => When::NextRound,
        Field::Cards => When::NextCards,
        Field::Points | Field::Public | Field::MaxPlayers => When::Now,
    }
}

/// What is set but not in force yet, in words.
pub fn pending(settings: &RoomSettings, setup: &RoundSetup) -> Option<&'static str> {
    if (settings.mode, settings.teams) != (setup.mode, setup.teams) {
        return Some("A new match with the new rules is about to start");
    }
    let other = settings.mutators != setup.mutators
        || settings.friendly_fire != setup.friendly_fire
        || (setup.mode == Mode::Stock && settings.lives != setup.lives)
        || (setup.mode == Mode::KingOfTheHill
            && settings.hill_seconds as u32 * 60 != setup.hold_ticks as u32);
    other.then_some("Some changes wait for the next round")
}

/// What the host has just changed, for those who are not looking at the settings. The number of
/// bots changes by itself; that is not worth mentioning.
pub fn difference(old: &RoomSettings, new: &RoomSettings) -> Option<String> {
    let mut news = vec![];
    if old.mode != new.mode {
        news.push(mode_name(new.mode).to_string());
    }
    if old.teams != new.teams {
        news.push(teams_text(new.teams));
    }
    if old.points_to_win != new.points_to_win {
        news.push(format!("first to {}", new.points_to_win));
    }
    for t in &TWISTS {
        match (old.mutators.contains(t.flag), new.mutators.contains(t.flag)) {
            (false, true) => news.push(format!("{} on", t.name)),
            (true, false) => news.push(format!("{} off", t.name)),
            _ => {}
        }
    }
    if old.friendly_fire != new.friendly_fire {
        news.push(format!("friendly fire {}", if new.friendly_fire { "on" } else { "off" }));
    }
    if (&old.maps, &old.custom_maps) != (&new.maps, &new.custom_maps) {
        news.push("other maps".into());
    }
    if old.banned_cards != new.banned_cards {
        news.push("other cards".into());
    }
    if (old.hill_seconds, old.bomb_seconds, old.lives)
        != (new.hill_seconds, new.bomb_seconds, new.lives)
        && let Some((what, unit, ..)) = mode_number(new.mode)
    {
        let value = match new.mode {
            Mode::HotPotato => new.bomb_seconds,
            Mode::Stock => new.lives,
            _ => new.hill_seconds,
        };
        news.push(format!("{}: {value}{unit}", what.to_lowercase()));
    }
    if old.public != new.public {
        news.push(if new.public { "open to everybody" } else { "by code only" }.into());
    }
    let more = news.len().saturating_sub(3);
    news.truncate(3);
    if more > 0 {
        news.push(format!("{more} more"));
    }
    (!news.is_empty()).then(|| format!("New rules: {}", news.join(", ")))
}

// ---------------------------------------------------------------- numbers

/// The number that belongs to a mode: what it is called, its range and step.
pub fn mode_number(mode: Mode) -> Option<(&'static str, &'static str, u8, u8, u8)> {
    match mode {
        Mode::LastStanding => None,
        Mode::KingOfTheHill => Some(("Hold the hill for", "s", 5, 60, 5)),
        Mode::HotPotato => Some(("First fuse", "s", 5, 30, 1)),
        Mode::Stock => Some(("Lives", "", 1, 5, 1)),
    }
}
pub fn mode_value(s: &mut RoomSettings) -> &mut u8 {
    match s.mode {
        Mode::LastStanding | Mode::KingOfTheHill => &mut s.hill_seconds,
        Mode::HotPotato => &mut s.bomb_seconds,
        Mode::Stock => &mut s.lives,
    }
}
/// One step up or down, staying on multiples of `step` where there are any.
pub fn step(value: u8, by: i32, (lo, hi, step): (u8, u8, u8)) -> u8 {
    let step = step as i32;
    let v = value as i32;
    let next = match by.signum() {
        1 => (v.div_euclid(step) + 1) * step,
        -1 => (v + step - 1).div_euclid(step) * step - step,
        _ => v,
    };
    next.clamp(lo as i32, hi as i32) as u8
}

// ---------------------------------------------------------------- ready-made

pub struct Preset {
    pub name: &'static str,
    pub icon: &'static str,
    pub mode: Mode,
    pub teams: u8,
    pub points: u8,
    pub mutators: Mutators,
}

pub const PRESETS: [Preset; 6] = [
    Preset {
        name: "Classic",
        icon: "star",
        mode: Mode::LastStanding,
        teams: 0,
        points: 5,
        mutators: Mutators::empty(),
    },
    Preset {
        name: "Team night",
        icon: "people",
        mode: Mode::KingOfTheHill,
        teams: 2,
        points: 5,
        mutators: Mutators::empty(),
    },
    Preset {
        name: "Chaos",
        icon: "bolt",
        mode: Mode::LastStanding,
        teams: 0,
        points: 5,
        mutators: Mutators::HEAD_START
            .union(Mutators::DOUBLE_PICKS)
            .union(Mutators::LOW_GRAVITY)
            .union(Mutators::BIG_SHOVES),
    },
    Preset {
        name: "Potato party",
        icon: "bomb",
        mode: Mode::HotPotato,
        teams: 0,
        points: 5,
        mutators: Mutators::BIG_SHOVES,
    },
    Preset {
        name: "Card carnival",
        icon: "cards",
        mode: Mode::Stock,
        teams: 0,
        points: 3,
        mutators: Mutators::HEAD_START.union(Mutators::SAME_FOR_ALL).union(Mutators::MUSICAL_CARDS),
    },
    Preset {
        name: "Quick draw",
        icon: "hourglass",
        mode: Mode::LastStanding,
        teams: 0,
        points: 3,
        mutators: Mutators::ONE_HIT.union(Mutators::RUSH),
    },
];

impl Preset {
    /// Changes how the game is played, but not who plays it, where and with which cards.
    pub fn apply(&self, s: &mut RoomSettings) {
        (s.mode, s.teams, s.points_to_win) = (self.mode, self.teams, self.points);
        (s.mutators, s.friendly_fire) = (self.mutators, false);
        (s.hill_seconds, s.bomb_seconds, s.lives) = (10, 12, 3);
    }
    pub fn is_on(&self, s: &RoomSettings) -> bool {
        let mut same = s.clone();
        self.apply(&mut same);
        same == *s
    }
}

// ---------------------------------------------------------------- the form

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// There is no room yet; it will be on this machine.
    Offline,
    /// The same on a server.
    Create { public: bool },
    /// The same, but friends can join it by code.
    Home,
    /// The room we are in.
    Live,
}

/// How long to wait for more changes before sending them: the server takes about one a second.
const SETTLE: f64 = 0.45;
/// If nothing comes of a change within this time, it is not going to.
const PATIENCE: f64 = 8.0;
/// How long a refusal is shown.
const ERROR_LIFE: f64 = 7.0;
/// Leaves room for one person.
pub const MAX_BOTS: usize = tumblefire_core::MAX_PLAYERS - 1;

/// The rules as they are on the page, which may be ahead of the room.
#[derive(Clone, Debug)]
pub struct Form {
    pub purpose: Purpose,
    pub draft: RoomSettings,
    /// To be placed once there is a room. In a room, bots are in the roster.
    pub bots: Vec<BotSpec>,
    /// What the room has.
    known: RoomSettings,
    /// How long ago something was changed that has not been sent.
    unsent: Option<f64>,
    /// How long ago changes were sent that have not been answered.
    waiting: Option<f64>,
    pub error: Option<(String, f64)>,
}

impl Form {
    pub fn new(purpose: Purpose, settings: RoomSettings, bots: Vec<BotSpec>) -> Self {
        Self {
            purpose,
            known: settings.clone(),
            draft: settings,
            bots,
            unsent: None,
            waiting: None,
            error: None,
        }
    }
    pub fn live(&self) -> bool {
        self.purpose == Purpose::Live
    }

    /// Changes something, if that makes sense.
    pub fn edit(&mut self, f: impl FnOnce(&mut RoomSettings)) {
        let mut new = self.draft.clone();
        f(&mut new);
        if let Err(why) = check(&new) {
            self.error = Some((why.into(), 0.0));
            return;
        }
        if new == self.draft {
            return;
        }
        let teams = new.teams;
        self.draft = new;
        self.error = None;
        for b in &mut self.bots {
            b.team = b.team.filter(|&t| t < teams);
        }
        if self.live() {
            self.unsent = Some(0.0);
        }
    }

    /// Passes time. Returns what to send.
    pub fn update(&mut self, dt: f64) -> Option<Box<RoomSettings>> {
        if let Some((_, age)) = &mut self.error {
            *age += dt;
        }
        self.error = self.error.take().filter(|e| e.1 < ERROR_LIFE);
        if let Some(age) = &mut self.waiting {
            *age += dt;
            if *age > PATIENCE {
                self.waiting = None;
                if self.unsent.is_none() {
                    self.draft = self.known.clone();
                }
            }
        }
        let age = self.unsent.as_mut()?;
        *age += dt;
        (*age >= SETTLE).then(|| self.flush()).flatten()
    }
    /// What has been changed since the last time, without waiting for more.
    pub fn flush(&mut self) -> Option<Box<RoomSettings>> {
        self.unsent.take()?;
        if self.draft == self.known {
            return None;
        }
        self.waiting = Some(0.0);
        Some(Box::new(self.draft.clone()))
    }

    /// The room has new settings, by us or somebody else.
    pub fn confirmed(&mut self, settings: &RoomSettings) {
        if self.known == *settings && self.waiting.is_none() {
            return;
        }
        let news = self.known != *settings;
        self.known = settings.clone();
        if news {
            self.waiting = None;
        }
        // What has been changed in the meantime is about to be sent.
        if self.unsent.is_none() && self.waiting.is_none() {
            self.draft = settings.clone();
        }
    }
    /// The room did not like something.
    pub fn refused(&mut self, why: &str) {
        self.error = Some((why.into(), 0.0));
        if self.waiting.take().is_some() && self.unsent.is_none() {
            self.draft = self.known.clone();
        }
    }
    /// Changes are on their way.
    pub fn busy(&self) -> bool {
        self.unsent.is_some() || self.waiting.is_some()
    }

    // ---- bots before there is a room

    pub fn add_bot(&mut self, level: BotLevel) {
        if self.bots.len() < MAX_BOTS.min(self.draft.max_players as usize - 1) {
            self.bots.push(BotSpec { level, team: None });
        } else {
            self.error = Some(("the room is full".into(), 0.0));
        }
    }
    pub fn remove_bot(&mut self, index: usize) {
        if index < self.bots.len() {
            self.bots.remove(index);
        }
    }

    // ---- maps and cards

    pub fn toggle_map(&mut self, slug: &str) {
        self.edit(|s| match s.maps.iter().position(|m| m == slug) {
            Some(i) => {
                s.maps.remove(i);
            }
            None => s.maps.push(slug.into()),
        });
    }
    pub fn toggle_card(&mut self, id: tumblefire_core::cards::CardId) {
        self.edit(|s| match s.banned_cards.iter().position(|c| *c == id) {
            Some(i) => {
                s.banned_cards.remove(i);
            }
            None => s.banned_cards.push(id),
        });
    }
}

/// What the server would say anyway, right away.
fn check(s: &RoomSettings) -> Result<(), &'static str> {
    if s.maps.is_empty() && s.custom_maps.is_empty() {
        return Err("there must be at least one map");
    }
    if cards_left(s) < 3 {
        return Err("at least 3 cards must be allowed");
    }
    Ok(())
}

pub fn cards_left(s: &RoomSettings) -> usize {
    CARDS.iter().filter(|c| !s.banned_cards.contains(&c.id)).count()
}

/// Whether a card is what somebody is looking for.
pub fn matches(card: &tumblefire_core::cards::CardDef, search: &str) -> bool {
    let text = format!("{} {}", card.name, card.description).to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

// ---------------------------------------------------------------- remembering

/// For the settings file: letters and digits only.
pub fn to_line(settings: &RoomSettings, bots: &[BotSpec]) -> String {
    let bots: Vec<(BotLevel, Option<u8>)> = bots.iter().map(|b| (b.level, b.team)).collect();
    let bytes = encode(&(settings, bots));
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{PROTOCOL_VERSION}x{hex}")
}
/// `None` if it is from another version, or not that at all.
pub fn from_line(line: &str) -> Option<(RoomSettings, Vec<BotSpec>)> {
    let hex = line.strip_prefix(&format!("{PROTOCOL_VERSION}x"))?;
    if !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect::<Option<_>>()?;
    let (settings, bots): (RoomSettings, Vec<(BotLevel, Option<u8>)>) = decode(&bytes).ok()?;
    let bots = bots.into_iter().take(MAX_BOTS).map(|(level, team)| BotSpec { level, team });
    Some((settings, bots.collect()))
}

// ---------------------------------------------------------------- on the command line

/// `--mode=hill`, `--teams=2`, `--mutators=giants,rush` and so on, without the dashes. Says
/// whether that made sense.
pub fn set_by_name(s: &mut RoomSettings, bots: &mut Vec<BotSpec>, key: &str, value: &str) -> bool {
    let number = |slot: &mut u8| value.parse().map(|n| *slot = n).is_ok();
    let level =
        |name: &str| BotLevel::ALL.into_iter().find(|l| level_name(*l).eq_ignore_ascii_case(name));
    match key {
        "mode" => {
            let short = ["last", "hill", "potato", "stock"];
            let Some(i) = short.iter().position(|m| *m == value) else { return false };
            s.mode = Mode::ALL[i];
            true
        }
        "teams" => number(&mut s.teams),
        "points" => number(&mut s.points_to_win),
        "hill" => number(&mut s.hill_seconds),
        "bomb" => number(&mut s.bomb_seconds),
        "lives" => number(&mut s.lives),
        "fill" => number(&mut s.bot_fill),
        "ff" => {
            s.friendly_fire = value != "off";
            true
        }
        "map" => {
            s.maps = value.split(',').map(tumblefire_core::maps::slug).collect();
            true
        }
        "mutators" => value.split(',').all(|name| {
            let same = |t: &&Twist| tumblefire_core::maps::slug(t.name) == name;
            TWISTS.iter().find(same).map(|t| s.mutators |= t.flag).is_some()
        }),
        "bots" => value.split(',').all(|name| {
            level(name).map(|level| bots.push(BotSpec { level, team: None })).is_some()
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::cards::CardId;
    use tumblefire_core::room::RoomConfig;

    fn settings() -> RoomSettings {
        RoomConfig::default().initial_settings()
    }

    #[test]
    fn everything_has_a_name() {
        let all = TWISTS.iter().fold(Mutators::empty(), |a, t| a | t.flag);
        assert_eq!(all, Mutators::all());
        for mode in Mode::ALL {
            assert!(!mode_name(mode).is_empty() && !mode_about(mode).is_empty());
            for teams in [0, 2] {
                let setup =
                    RoundSetup { mode, teams, hold_ticks: 600, lives: 3, ..Default::default() };
                assert!(mode_goal(&setup).ends_with('.'));
            }
        }
        assert_eq!(next_level(BotLevel::Expert), BotLevel::Beginner);
    }

    #[test]
    fn a_room_takes_every_preset() {
        for p in &PRESETS {
            let mut s = settings();
            p.apply(&mut s);
            assert!(p.is_on(&s), "{}", p.name);
            let config = RoomConfig { settings: Some(Box::new(s.clone())), ..Default::default() };
            assert_eq!(config.initial_settings(), s, "{}", p.name);
        }
        assert!(PRESETS[0].is_on(&settings()), "what one starts with");
    }

    #[test]
    fn rules_by_name() {
        let (mut s, mut bots) = (settings(), vec![]);
        let mut set = |line: &str| {
            let (key, value) = line.split_once('=').unwrap();
            set_by_name(&mut s, &mut bots, key, value)
        };
        for ok in ["mode=hill", "teams=2", "mutators=rush,low-gravity", "bots=hard,Beginner", "ff="]
        {
            assert!(set(ok), "{ok}");
        }
        for bad in ["mode=x", "teams=many", "mutators=rush,x", "bots=great", "x=1"] {
            assert!(!set(bad), "{bad}");
        }
        assert_eq!((s.mode, s.teams, s.friendly_fire), (Mode::KingOfTheHill, 2, true));
        assert_eq!(s.mutators, Mutators::RUSH | Mutators::LOW_GRAVITY);
        assert_eq!(bots[1].level, BotLevel::Beginner);
    }

    #[test]
    fn stepping() {
        assert_eq!(step(10, 1, (5, 60, 5)), 15);
        assert_eq!(step(12, 1, (5, 60, 5)), 15);
        assert_eq!(step(12, -1, (5, 60, 5)), 10);
        assert_eq!(step(60, 1, (5, 60, 5)), 60);
        assert_eq!(step(5, -1, (5, 60, 5)), 5);
        assert_eq!(step(3, -1, (1, 5, 1)), 2);
    }

    #[test]
    fn changes_are_sent_together_and_confirmed() {
        let mut f = Form::new(Purpose::Live, settings(), vec![]);
        f.edit(|s| s.points_to_win = 6);
        f.update(0.3);
        f.edit(|s| s.points_to_win = 7);
        assert!(f.update(0.3).is_none(), "still turning the knob");
        let sent = f.update(0.3).unwrap();
        assert_eq!(sent.points_to_win, 7);
        // One more, before the answer to the first.
        f.edit(|s| s.lives = 5);
        f.confirmed(&sent);
        assert_eq!((f.draft.points_to_win, f.draft.lives), (7, 5));
        let sent = f.flush().unwrap();
        assert!(f.busy());
        f.confirmed(&sent);
        assert!(!f.busy());
        assert_eq!(f.update(9.0), None);
        // Somebody else (or the room itself) changes something.
        let other = RoomSettings { bot_fill: 1, ..*sent };
        f.confirmed(&other);
        assert_eq!(f.draft, other);
    }

    #[test]
    fn a_refused_change_is_taken_back() {
        let mut f = Form::new(Purpose::Live, settings(), vec![]);
        f.edit(|s| s.teams = 2);
        assert!(f.flush().is_some());
        f.confirmed(&settings());
        assert_eq!(f.draft.teams, 2, "that was not the answer");
        f.refused("only the host can change the settings");
        assert_eq!(f.draft, settings());
        assert!(f.error.is_some());
        f.update(10.0);
        assert!(f.error.is_none());
        // Without any answer, too.
        f.edit(|s| s.teams = 2);
        f.flush();
        f.update(PATIENCE + 0.1);
        assert_eq!(f.draft, settings());
    }

    #[test]
    fn some_things_do_not_work_from_the_start() {
        let mut f = Form::new(Purpose::Offline, settings(), vec![]);
        f.edit(|s| s.maps.truncate(1));
        let last = f.draft.maps[0].clone();
        f.toggle_map(&last);
        assert_eq!(f.draft.maps, vec![last]);
        assert!(f.error.is_some());
        f.edit(|s| s.banned_cards = CARDS.iter().skip(2).map(|c| c.id).collect());
        assert!(f.draft.banned_cards.is_empty());
        f.toggle_card(CardId(1));
        assert_eq!(cards_left(&f.draft), CARDS.len() - 1);
        f.toggle_card(CardId(1));
        assert!(f.draft.banned_cards.is_empty());
        assert!(f.update(9.0).is_none(), "nobody to send it to");
    }

    #[test]
    fn bots_before_the_game() {
        let mut f = Form::new(Purpose::Offline, settings(), vec![]);
        f.edit(|s| s.teams = 3);
        for _ in 0..9 {
            f.add_bot(BotLevel::Hard);
        }
        assert_eq!(f.bots.len(), 7);
        assert!(f.error.is_some());
        f.bots[0].team = Some(2);
        f.bots[1].team = Some(1);
        f.edit(|s| s.teams = 2);
        assert_eq!((f.bots[0].team, f.bots[1].team), (None, Some(1)));
        f.remove_bot(0);
        f.remove_bot(17);
        assert_eq!(f.bots.len(), 6);
    }

    #[test]
    fn the_last_setup_is_remembered() {
        let mut s = settings();
        PRESETS[2].apply(&mut s);
        s.banned_cards = vec![CardId(3), CardId(300)];
        s.custom_maps = tumblefire_core::maps::all().into_iter().take(1).collect();
        let bots = vec![BotSpec { level: BotLevel::Expert, team: Some(1) }, BotSpec::default()];
        let line = to_line(&s, &bots);
        assert_eq!(from_line(&line), Some((s, bots)));
        for bad in ["", "7x", "7x1", "7xzz", "0x00", "7xäö"] {
            assert_eq!(from_line(bad), None, "{bad}");
        }
        assert_eq!(from_line(&line[..line.len() - 8]), None);
    }

    #[test]
    fn what_is_set_and_what_counts() {
        let (s, config) = (settings(), RoomConfig::default());
        let room = tumblefire_core::room::Room::new(config);
        assert_eq!(pending(&s, room.setup()), None);
        let other = RoomSettings { mutators: Mutators::GIANTS, ..s.clone() };
        assert!(pending(&other, room.setup()).unwrap().contains("next round"));
        let other = RoomSettings { teams: 2, ..s };
        assert!(pending(&other, room.setup()).unwrap().contains("new match"));
        assert_eq!(when(Field::Points).note(true), "Right away");
        assert_eq!(when(Field::Teams).note(false), "");
    }

    #[test]
    fn searching_cards() {
        let some = &CARDS[0];
        assert!(matches(some, "") && matches(some, &some.name.to_uppercase()));
        assert!(!matches(some, "xyzzy"));
    }
}
