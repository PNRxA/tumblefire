//! What the player configured, and its file format (a small subset of Godot's `ConfigFile`).
//! Free of Godot types.

use crate::controls::Controls;
use crate::couch::SEATS;
use crate::files::Kept;
use tumblefire_core::protocol::{MAX_NAME_CHARS, PLAYER_COLORS, PlayerLook};

/// A name for people who have not chosen one yet, e.g. "Zesty Noodle".
pub fn made_up_name(random: u64) -> String {
    let (a, b) = (ADJECTIVES.len() as u64, NOUNS.len() as u64);
    let (i, j) = (random % a, random / a % b);
    format!("{} {}", ADJECTIVES[i as usize], NOUNS[j as usize])
}

const ADJECTIVES: [&str; 24] = [
    "Bouncy", "Breezy", "Cosmic", "Crispy", "Dizzy", "Fizzy", "Fluffy", "Fuzzy", "Giddy", "Jolly",
    "Lucky", "Mighty", "Nimble", "Peppy", "Plucky", "Salty", "Sneaky", "Snappy", "Speedy",
    "Toasty", "Turbo", "Wacky", "Zesty", "Zippy",
];
const NOUNS: [&str; 24] = [
    "Badger", "Beetle", "Biscuit", "Bobcat", "Cactus", "Comet", "Cricket", "Ferret", "Gecko",
    "Hippo", "Kettle", "Llama", "Mango", "Moose", "Muffin", "Newt", "Noodle", "Otter", "Pancake",
    "Pebble", "Radish", "Teapot", "Walrus", "Yeti",
];

pub const DEFAULT_SERVER: &str = "ws://127.0.0.1:7777";

/// How somebody appears in the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    pub look: PlayerLook,
}

/// Something to begin with, different for each seat.
fn made_up_look(slot: usize, random: u64) -> PlayerLook {
    let color = (2 * slot as u64 + random % 2) % PLAYER_COLORS.len() as u64;
    // Out of those that are free.
    PlayerLook {
        color: color as u8,
        face: (random / 2 % 6) as u8,
        hat: (random / 12 % 9) as u8,
        pattern: (random / 108 % 4) as u8,
        ..Default::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// One for each seat on the couch.
    pub profiles: [Profile; SEATS],
    pub controls: Controls,
    pub server: String,
    /// Volumes and shake are 0..=1.
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub shake: f32,
    /// "Reduce screen effects": see `style::finish::calm`.
    pub calm: bool,
    pub fullscreen: bool,
    pub vsync: bool,
    /// Show the own blob ahead of the server's word; see `predict.rs`.
    pub prediction: bool,
    /// Whether other players are not to see our address, when we host a game with a code and when
    /// we join one. Taken into account when a game begins; see `net::online`.
    pub hide_hosting: bool,
    pub hide_joining: bool,
    /// Show cards in the codex that nobody has been offered yet.
    pub reveal_cards: bool,
    /// Whether people have been asked if they want to be shown how to play.
    pub welcomed: bool,
    /// The rules of the last offline game, as `ui::rules::to_line` writes them.
    pub offline_setup: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profiles: std::array::from_fn(|i| match i {
                0 => Profile { name: "Player".into(), look: PlayerLook::default() },
                _ => Profile {
                    name: format!("Player {}", i + 1),
                    look: PlayerLook {
                        color: 2 * i as u8,
                        face: i as u8,
                        hat: 2 * i as u8,
                        ..Default::default()
                    },
                },
            }),
            controls: Controls::default(),
            server: DEFAULT_SERVER.into(),
            master: 0.8,
            music: 0.6,
            sfx: 0.9,
            shake: 1.0,
            calm: false,
            fullscreen: false,
            vsync: true,
            prediction: true,
            hide_hosting: false,
            hide_joining: false,
            reveal_cards: false,
            welcomed: false,
            offline_setup: String::new(),
        }
    }
}

impl Settings {
    /// What was saved, if anything, and whether something had to be made up that should be saved.
    pub fn load(saved: Option<&str>, random: u64) -> (Self, bool) {
        let saved = saved.unwrap_or_default();
        let mut s = Self::parse(saved);
        let has =
            |key: &str| saved.lines().any(|l| l.split('=').next().is_some_and(|k| k.trim() == key));
        let mut new = false;
        // Whoever has been here before knows.
        s.welcomed |= has("name") && !has("welcomed");
        for (slot, profile) in s.profiles.iter_mut().enumerate() {
            let random = random.rotate_left(16 * slot as u32);
            let suffix = suffix(slot);
            if !has(&format!("name{suffix}")) {
                profile.name = made_up_name(random);
                new = true;
            }
            // The first one has always had a default look.
            if slot > 0 && !has(&format!("color{suffix}")) {
                profile.look = made_up_look(slot, random >> 20);
                new = true;
            }
        }
        (s, new)
    }

    /// Anything missing or malformed keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        // Once, there was a single choice for both. It only counts where nothing newer is known.
        let (mut relay_only, mut hosting, mut joining) = (None, None, None);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let string = || value.strip_prefix('"')?.strip_suffix('"').map(unescape);
            let unit = |slot: &mut f32| {
                if let Some(v) = value.parse::<f32>().ok().filter(|v| v.is_finite()) {
                    *slot = v.clamp(0.0, 1.0);
                }
            };
            let byte = |slot: &mut u8| *slot = value.parse().unwrap_or(*slot);
            let flag = |slot: &mut bool| *slot = value.parse().unwrap_or(*slot);
            // `name` and `name2` to `name4`, and the like.
            let key = key.trim();
            let slot = (1..SEATS).find(|&i| key.ends_with(&suffix(i))).unwrap_or(0);
            let me = &mut s.profiles[slot];
            match key.trim_end_matches(char::is_numeric) {
                "name" => {
                    if let Some(v) = string() {
                        me.name = v.chars().take(MAX_NAME_CHARS).collect();
                    }
                    continue;
                }
                "color" => {
                    byte(&mut me.look.color);
                    continue;
                }
                "face" => {
                    byte(&mut me.look.face);
                    continue;
                }
                "hat" => {
                    byte(&mut me.look.hat);
                    continue;
                }
                "pattern" => {
                    byte(&mut me.look.pattern);
                    continue;
                }
                "trail" => {
                    byte(&mut me.look.trail);
                    continue;
                }
                "pop" => {
                    byte(&mut me.look.pop);
                    continue;
                }
                "pose" => {
                    byte(&mut me.look.pose);
                    continue;
                }
                _ => {}
            }
            match key {
                "server" => s.server = string().filter(|v| !v.is_empty()).unwrap_or(s.server),
                "master" => unit(&mut s.master),
                "music" => unit(&mut s.music),
                "sfx" => unit(&mut s.sfx),
                "screen_shake" => unit(&mut s.shake),
                "reduce_effects" => flag(&mut s.calm),
                "fullscreen" => flag(&mut s.fullscreen),
                "vsync" => flag(&mut s.vsync),
                "prediction" => flag(&mut s.prediction),
                "relay_only" => relay_only = value.parse().ok(),
                "hide_ip_hosting" => hosting = value.parse().ok(),
                "hide_ip_joining" => joining = value.parse().ok(),
                "reveal_cards" => flag(&mut s.reveal_cards),
                "welcomed" => flag(&mut s.welcomed),
                "offline_setup" => s.offline_setup = string().unwrap_or_default(),
                _ => {
                    s.controls.read(key, value);
                }
            }
        }
        s.controls.read_all();
        s.hide_hosting = hosting.or(relay_only).unwrap_or(s.hide_hosting);
        s.hide_joining = joining.or(relay_only).unwrap_or(s.hide_joining);
        s
    }

    pub fn to_text(&self) -> String {
        let mut out = "[player]\n".to_string();
        for (slot, Profile { name, look }) in self.profiles.iter().enumerate() {
            let PlayerLook { color, face, hat, pattern, trail, pop, pose } = *look;
            let n = suffix(slot);
            out += &format!("name{n}=\"{}\"\ncolor{n}={color}\nface{n}={face}\n", escape(name));
            out += &format!("hat{n}={hat}\npattern{n}={pattern}\ntrail{n}={trail}\n");
            out += &format!("pop{n}={pop}\npose{n}={pose}\n");
        }
        out += &format!("reveal_cards={}\nwelcomed={}\n", self.reveal_cards, self.welcomed);
        out += &format!(
            "\n[network]\nserver=\"{}\"\nprediction={}\n\
             hide_ip_hosting={}\nhide_ip_joining={}\n\n\
             [audio]\nmaster={:.2}\nmusic={:.2}\nsfx={:.2}\n\n\
             [video]\nfullscreen={}\nvsync={}\nscreen_shake={:.2}\nreduce_effects={}\n\n",
            escape(&self.server),
            self.prediction,
            self.hide_hosting,
            self.hide_joining,
            self.master,
            self.music,
            self.sfx,
            self.fullscreen,
            self.vsync,
            self.shake,
            self.calm,
        );
        if !self.offline_setup.is_empty() {
            out += &format!("[game]\noffline_setup=\"{}\"\n\n", escape(&self.offline_setup));
        }
        out + &self.controls.to_text()
    }
}

/// The settings of the first player have been there before there were others.
fn suffix(slot: usize) -> String {
    if slot == 0 { String::new() } else { (slot + 1).to_string() }
}

/// From this file. Also returns whether something should be saved, and what people should know.
/// Damaged parts are left out, after making a copy. If the file is there but cannot be read (or
/// copied) at all, it stays as it is, whatever is changed.
pub fn read(file: &mut Kept, random: u64) -> (Settings, bool, Option<String>) {
    let bytes = match file.read() {
        Ok(Some(bytes)) => bytes,
        // Not having any yet is normal.
        Ok(None) => {
            let (s, new) = Settings::load(None, random);
            return (s, new, None);
        }
        Err(e) => {
            let name = file.name();
            let mut s = Settings::load(None, random).0;
            // Whoever has such a file has been here before.
            s.welcomed = true;
            let note = format!("Cannot read {name}, so nothing is saved there today: {e}");
            return (s, false, Some(note));
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let (mut s, new) = Settings::load(Some(&text), random);
    let odd = |l: &str| !l.is_empty() && !l.starts_with(['[', ';', '#']) && !l.contains('=');
    let damaged = std::str::from_utf8(&bytes).is_err()
        || text.contains('\0')
        || text.lines().any(|l| odd(l.trim()));
    if !damaged {
        return (s, new, None);
    }
    s.welcomed = true;
    let note = match file.set_aside("broken") {
        Ok(copy) => {
            let copy = copy.unwrap_or_default();
            format!("Your settings were damaged: the old file is {copy}")
        }
        Err(e) => {
            let name = file.name();
            format!("{name} is damaged and cannot be copied, so nothing is saved today: {e}")
        }
    };
    // Or there would be another copy of it every time.
    (s, !file.closed(), Some(note))
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ")
}
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    out
}

/// Completes what people type: `example.com` means `ws://example.com:7777`. Leaves the port out
/// for `wss`, where the standard one is more likely.
pub fn normalize_server(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return DEFAULT_SERVER.into();
    }
    if s.contains("://") { s.into() } else { format!("ws://{s}") }
}

/// Keeps what can be part of a room code, in the form the server prints it.
pub fn normalize_code(input: &str) -> String {
    let max = tumblefire_core::protocol::ROOM_CODE_LEN;
    input.chars().filter(char::is_ascii_alphanumeric).take(max).collect::<String>().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Deed, Kind, Source};
    use crate::files::tests::Folder;

    #[test]
    fn round_trips() {
        let mut s = Settings {
            server: "wss://play.example".into(),
            music: 0.25,
            fullscreen: true,
            vsync: false,
            prediction: false,
            hide_joining: true,
            calm: true,
            offline_setup: "7x00ff".into(),
            ..Default::default()
        };
        s.profiles[0].name = "A\"b\\c = d".into();
        let (color, face, hat) = (3, 2, 200);
        let look = PlayerLook { color, face, hat, pattern: 4, trail: 5, pop: 6, pose: 7 };
        s.profiles[2] = Profile { name: "P3".into(), look };
        (s.reveal_cards, s.welcomed) = (true, true);
        s.controls.swap_sticks = true;
        s.controls.bind(Kind::Keyboard, Deed::Fire, 1, Some(Source::Key(70)));
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn whoever_was_hidden_stays_hidden() {
        let hides = |text: &str| {
            let s = Settings::load(Some(text), 1).0;
            (s.hide_hosting, s.hide_joining)
        };
        let old = |on| format!("[network]\nserver=\"ws://a\"\nprediction=true\nrelay_only={on}\n");
        assert_eq!(hides(&old(true)), (true, true));
        assert_eq!(hides(&old(false)), (false, false));
        assert_eq!(hides(""), (false, false));
        // Each for itself from then on, and what was once in the file does not come back.
        let mut s = Settings::parse(&old(true));
        for both in [(false, true), (true, false), (false, false), (true, true)] {
            (s.hide_hosting, s.hide_joining) = both;
            let text = s.to_text();
            assert!(!text.contains("relay_only"));
            assert_eq!(hides(&text), both);
            // Not even if somebody has put the pieces of two files together.
            for text in [format!("relay_only=true\n{text}"), format!("{text}\nrelay_only=true\n")] {
                assert_eq!(hides(&text), both);
            }
        }
        // Better too much than too little.
        assert_eq!(hides("relay_only=true\nhide_ip_hosting=false"), (false, true));
        assert_eq!(hides("relay_only=true\nhide_ip_hosting=fal"), (true, true));
    }

    #[test]
    fn first_run_makes_up_a_name() {
        let name = |s: &Settings| s.profiles[0].name.clone();
        let default = name(&Settings::default());
        let (s, new) = Settings::load(None, 0x1234_5678_9abc_def0);
        assert!(new && name(&s) != default);
        let all: std::collections::BTreeSet<_> = s.profiles.iter().map(|p| &p.name).collect();
        assert_eq!(all.len(), SEATS);
        let all: std::collections::BTreeSet<_> = s.profiles.iter().map(|p| p.look.color).collect();
        assert_eq!(all.len(), SEATS);
        assert_eq!(Settings::load(Some(&s.to_text()), 999), (s.clone(), false));
        // From when there was an announcer.
        let old = s.to_text().replace("\nsfx=", "\nvoice=0.30\nsfx=");
        assert!(old.contains("voice") && Settings::load(Some(&old), 999) == (s, false));
        // From before there were seats and bindings.
        let (s, new) = Settings::load(Some("name=\"Ada\"\ncolor=5\nmusic=0.5\n"), 1);
        assert!(new && s.music == 0.5 && name(&s) == "Ada" && s.profiles[0].look.color == 5);
        assert!(s.controls == Controls::default() && s.profiles[1].name != "Player 2");
        assert!(s.welcomed && !Settings::load(None, 1).0.welcomed);
        let (s, new) = Settings::load(Some("music=0.5\n"), 1);
        assert!(new && s.music == 0.5 && name(&s) != default);

        let combinations = (ADJECTIVES.len() * NOUNS.len()) as u64;
        let names: std::collections::BTreeSet<_> = (0..combinations).map(made_up_name).collect();
        assert_eq!(names.len(), combinations as usize);
        for name in names {
            assert!(name.len() <= MAX_NAME_CHARS, "{name}");
            assert!(!tumblefire_core::bots::BOT_NAMES.contains(&name.as_str()));
        }
    }

    #[test]
    fn files_survive_damage() {
        let dir = Folder::new("settings");
        let mut file = Kept::at(dir.file("settings.cfg"));
        let (_, new, problem) = read(&mut file, 1);
        assert!(new && problem.is_none(), "a first run");
        // Saved by an editor in another encoding.
        let bytes = b"name=\"Jos\xe9\"\nmusic=0.25\n".to_vec();
        std::fs::write(file.path(), &bytes).unwrap();
        let (s, new, problem) = read(&mut file, 1);
        assert_eq!((s.music, &s.profiles[0].name[..3]), (0.25, "Jos"));
        assert!(new && problem.unwrap().contains("settings.cfg.broken1"));
        assert_eq!(std::fs::read(dir.file("settings.cfg.broken1")).unwrap(), bytes);
        file.write(&s.to_text()).unwrap();
        assert_eq!(read(&mut file, 2), (s, false, None));
        assert_eq!(dir.names(), ["settings.cfg", "settings.cfg.broken1"]);
        // Nothing but zeros, as after a crash of the machine.
        std::fs::write(file.path(), [0; 40]).unwrap();
        assert!(read(&mut file, 1).2.is_some() && !file.closed());
        assert_eq!(std::fs::read(dir.file("settings.cfg.broken2")).unwrap(), [0; 40]);
        // People may write notes into it.
        std::fs::write(file.path(), "; mine\n[audio]\n\nname=\"Ada\"\n").unwrap();
        assert_eq!(read(&mut file, 1).2, None);
    }

    /// A virus scanner had its hand on it, say.
    #[test]
    fn what_could_not_be_read_is_not_replaced() {
        let dir = Folder::new("settings-locked");
        let mut file = Kept::at(dir.block("settings.cfg"));
        let (s, new, problem) = read(&mut file, 1);
        assert!(!new && problem.unwrap().contains("settings.cfg"));
        assert!(s.welcomed, "nobody new, so nothing to ask and to save");
        dir.unblock("settings.cfg", "name=\"Ada\"\n");
        assert!(file.write(&s.to_text()).is_err());
        let (s, ..) = read(&mut Kept::at(file.path()), 1);
        assert_eq!(s.profiles[0].name, "Ada");
    }

    #[test]
    fn damage_is_contained() {
        let s =
            Settings::parse("[x]\nmaster=NaN\nsfx=7\nname=oops\ncolor=-1\nvsync=maybe\n=\nmusic");
        assert_eq!(s, Settings { sfx: 1.0, ..Default::default() });
    }

    #[test]
    fn normalizes() {
        assert_eq!(normalize_server(" example.com:9 "), "ws://example.com:9");
        assert_eq!(normalize_server("wss://a/"), "wss://a");
        assert_eq!(normalize_server(""), DEFAULT_SERVER);
        assert_eq!(normalize_code(" ab-c9z"), "ABC9");
    }
}
