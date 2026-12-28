//! Sound playback: the manifest, buses, pooled players and music. What to play when is decided in
//! [`crate::cues`] and by the user interface.
//!
//! Missing files, ids or devices only mean silence.

use crate::arena::brush::px;
use godot::classes::{
    AudioEffectHardLimiter, AudioServer, AudioStream, AudioStreamOggVorbis, AudioStreamPlayer,
    AudioStreamPlayer2D, FileAccess, Json,
};
use godot::global::linear_to_db;
use godot::prelude::*;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use tumblefire_core::Vec2;

const MANIFEST: &str = "res://assets/audio/audio_manifest.json";
/// Simultaneous sounds; when all are busy the oldest gives way.
const PLACED_VOICES: usize = 26;
const CENTRED_VOICES: usize = 12;
/// The same sound again within this time is dropped, since it would only be louder.
const REPEAT_SECONDS: f64 = 0.03;
const CROSSFADE_SECONDS: f32 = 0.9;
/// The loops for ordinary rounds; see [`Shuffle`].
const BATTLES: [&str; 6] = [
    "music_battle_1",
    "music_battle_2",
    "music_battle_3",
    "music_battle_4",
    "music_battle_5",
    "music_battle_6",
];
/// Set this environment variable to have everything that is played printed.
const LOG_VARIABLE: &str = "TUMBLEFIRE_LOG_AUDIO";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Master,
    Music,
    Sfx,
    Ui,
}

impl Bus {
    const ALL: [Bus; 4] = [Bus::Master, Bus::Music, Bus::Sfx, Bus::Ui];
    fn name(self) -> &'static str {
        match self {
            Bus::Master => "Master",
            Bus::Music => "Music",
            Bus::Sfx => "Sfx",
            Bus::Ui => "Ui",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // `None` is for silence on demand
pub enum Music {
    None,
    Menu,
    /// Another of the battle loops each time it starts.
    Battle,
    /// When everything is at stake: match point, and sudden death.
    Showdown,
    CardPick,
    /// A jingle, followed by the card pick loop.
    Victory,
}

struct Sound {
    streams: Vec<Gd<AudioStream>>,
    bus: &'static str,
    volume_db: f32,
    pitch: (f32, f32),
    polyphony: usize,
    /// Variant played last, to avoid repeating it.
    last: usize,
    last_time: f64,
}

/// What a pool slot is playing.
#[derive(Clone, Copy, Default)]
struct Slot {
    sound: usize,
    started: f64,
}

pub struct Audio {
    sounds: Vec<Sound>,
    ids: HashMap<String, usize>,
    placed: Vec<(Gd<AudioStreamPlayer2D>, Slot)>,
    centred: Vec<(Gd<AudioStreamPlayer>, Slot)>,
    music: Music,
    /// The second one is fading out.
    decks: [Deck; 2],
    battles: Shuffle,
    /// What the place sounds like, by manifest id; empty for silence. The second one is fading out.
    place: &'static str,
    ambience: [Deck; 2],
    lava: Deck,
    time: f64,
    seed: u32,
    log: bool,
}

/// Goes through all battle loops in random order before any of them comes again, and never plays
/// one twice in a row.
#[derive(Default)]
struct Shuffle {
    /// Still to come this time round, the next one at the end.
    left: Vec<&'static str>,
    last: &'static str,
}

/// A looping track with a fader.
struct Deck {
    player: Gd<AudioStreamPlayer>,
    volume_db: f32,
    level: f32,
    target: f32,
}

impl Audio {
    /// Adds its players under `parent`, which must be in the tree.
    pub fn new(mut parent: Gd<Node>) -> Self {
        make_buses();
        let (sounds, ids) = load_manifest();
        let mut centred = |bus: &str| {
            let mut p = AudioStreamPlayer::new_alloc();
            p.set_bus(bus);
            parent.add_child(&p);
            p
        };
        let mut deck = |bus| Deck { player: centred(bus), volume_db: 0.0, level: 0.0, target: 0.0 };
        let decks = [deck("Music"), deck("Music")];
        let ambience = [deck("Sfx"), deck("Sfx")];
        let lava = deck("Sfx");
        let flat = (0..CENTRED_VOICES).map(|_| (centred("Ui"), Slot::default())).collect();
        let placed = (0..PLACED_VOICES).map(|_| {
            let mut p = AudioStreamPlayer2D::new_alloc();
            // Pan only: everything on screen is equally close.
            p.set_max_distance(100_000.0);
            p.set_attenuation(0.01);
            p.set_panning_strength(0.8);
            parent.add_child(&p);
            (p, Slot::default())
        });
        Self {
            placed: placed.collect(),
            centred: flat,
            sounds,
            ids,
            music: Music::None,
            decks,
            battles: Shuffle::default(),
            place: "",
            ambience,
            lava,
            time: 1.0,
            seed: RandomState::new().hash_one(0) as u32,
            log: std::env::var_os(LOG_VARIABLE).is_some(),
        }
    }

    fn log(&self, what: &str, id: &str) {
        if self.log {
            godot_print!("audio {:8.2} {what} {id}", self.time);
        }
    }

    /// Plays a user interface sound by manifest id.
    pub fn play_ui(&mut self, id: &str) {
        self.play(id, None);
    }

    /// Plays a sound at a position in the world (metres), or centred.
    pub fn play(&mut self, id: &str, at: Option<Vec2>) {
        self.play_with(id, at, 1.0, 1.0);
    }

    /// ... with a volume factor and pitch factor on top of the manifest's.
    pub fn play_with(&mut self, id: &str, at: Option<Vec2>, gain: f32, pitch: f32) {
        let Some(&index) = self.ids.get(id) else { return };
        if gain < 0.02 || self.time - self.sounds[index].last_time < REPEAT_SECONDS {
            return;
        }
        self.log("play", id);
        let (r1, r2) = (self.random(), self.random());
        let sound = &mut self.sounds[index];
        let n = sound.streams.len();
        if n == 0 {
            return;
        }
        sound.last = if n > 1 { (sound.last + 1 + (r1 * (n - 1) as f32) as usize) % n } else { 0 };
        sound.last_time = self.time;
        let stream = sound.streams[sound.last].clone();
        let volume = sound.volume_db + linear_to_db(gain as f64) as f32;
        let pitch = (sound.pitch.0 + (sound.pitch.1 - sound.pitch.0) * r2) * pitch;
        let (limit, bus) = (sound.polyphony, sound.bus);
        let slot = Slot { sound: index, started: self.time };

        // The two kinds of player have the same methods, but no common class with them.
        macro_rules! start {
            ($pool:expr, $place:expr) => {{
                let i = choose(&$pool, |p| p.is_playing(), index, limit);
                let (player, used) = &mut $pool[i];
                player.stop();
                player.set_stream(&stream);
                player.set_bus(bus);
                player.set_volume_db(volume);
                player.set_pitch_scale(pitch.clamp(0.1, 4.0));
                #[allow(clippy::redundant_closure_call)]
                $place(&mut *player);
                player.play();
                *used = slot;
            }};
        }
        match at {
            Some(at) => {
                let at = px(at) + Vector2::new(960.0, 540.0);
                start!(self.placed, |p: &mut Gd<AudioStreamPlayer2D>| p.set_global_position(at));
            }
            None => start!(self.centred, |_: &mut Gd<AudioStreamPlayer>| {}),
        }
    }

    /// What is on, or fading in.
    pub fn music(&self) -> Music {
        self.music
    }

    /// Crossfades to a track; does nothing if it is already on.
    pub fn set_music(&mut self, track: Music) {
        if self.music == track {
            return;
        }
        self.music = track;
        if matches!(track, Music::None | Music::Menu) {
            self.set_ambience("", false);
        }
        let id = match track {
            Music::None => "",
            Music::Menu => "music_menu",
            Music::Battle => self.battles.next(|| random(&mut self.seed)),
            Music::Showdown => "music_showdown",
            Music::CardPick => "music_card_pick",
            Music::Victory => "music_victory",
        };
        self.start_track(id);
        if track == Music::Victory {
            // A fanfare opens with a bang, not a fade.
            self.decks[0].level = self.decks[0].target;
        }
    }

    fn start_track(&mut self, id: &str) {
        self.log("music", id);
        self.decks.swap(0, 1);
        self.decks[1].target = 0.0;
        self.decks[0].player.stop();
        self.decks[0].target = 0.0;
        if let Some(sound) = self.ids.get(id).map(|&i| &self.sounds[i]) {
            self.decks[0].start(sound);
        }
    }

    /// Background noise of the arena: crossfades to that of another place (a manifest id, or empty
    /// for none), with that of lava on top if there is some. Does nothing if both are already on.
    pub fn set_ambience(&mut self, place: &'static str, lava: bool) {
        if self.place != place {
            self.log("ambience", place);
            self.place = place;
            self.ambience.swap(0, 1);
            self.ambience[1].target = 0.0;
            // If the map changes twice in no time, the one before last does not get to fade out.
            self.ambience[0].player.stop();
            (self.ambience[0].level, self.ambience[0].target) = (0.0, 0.0);
            if let Some(sound) = self.ids.get(place).map(|&i| &self.sounds[i]) {
                self.ambience[0].start(sound);
            }
        }
        if lava && self.lava.target == 0.0 {
            if let Some(sound) = self.ids.get("amb_lava").map(|&i| &self.sounds[i]) {
                self.log("ambience", "amb_lava");
                self.lava.start(sound);
            }
        } else if !lava {
            self.lava.target = 0.0;
        }
    }

    /// `linear` is 0..=1.
    pub fn set_volume(&mut self, bus: Bus, linear: f32) {
        let mut server = AudioServer::singleton();
        let index = server.get_bus_index(bus.name());
        if index >= 0 {
            // Loudness is perceived logarithmically; squaring makes a slider feel even.
            let linear = linear.clamp(0.0, 1.0);
            server.set_bus_volume_linear(index, linear * linear);
            server.set_bus_mute(index, linear <= 0.0);
        }
    }

    /// Stops everything for good. Playing sounds belong to the audio thread, which lets go of them
    /// a moment later; ending the process before that makes Godot complain about leaks.
    pub fn shut_down(&mut self) {
        self.ids.clear();
        let decks =
            self.decks.iter_mut().chain(&mut self.ambience).chain([&mut self.lava]).map(|d| {
                (d.level, d.target) = (0.0, 0.0);
                &mut d.player
            });
        let centred = self.centred.iter_mut().map(|(p, _)| p);
        for player in decks.chain(centred) {
            player.stop();
            player.set_stream(Gd::null_arg());
        }
        for (player, _) in &mut self.placed {
            player.stop();
            player.set_stream(Gd::null_arg());
        }
        self.sounds.clear();
    }

    pub fn update(&mut self, dt: f64) {
        self.time += dt;
        let dt = dt as f32;
        for deck in self.decks.iter_mut().chain(&mut self.ambience).chain([&mut self.lava]) {
            deck.update(dt);
        }
        // The jingle does not loop.
        if self.music == Music::Victory
            && self.decks[0].target > 0.0
            && !self.decks[0].player.is_playing()
        {
            self.start_track("music_card_pick");
        }
    }

    /// 0..1
    fn random(&mut self) -> f32 {
        random(&mut self.seed)
    }
}

/// 0..1
fn random(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1u32 << 24) as f32
}

impl Shuffle {
    /// `random` returns 0..1.
    fn next(&mut self, mut random: impl FnMut() -> f32) -> &'static str {
        if self.left.is_empty() {
            self.left.extend(BATTLES);
            for i in (1..BATTLES.len()).rev() {
                self.left.swap(i, (random() * (i + 1) as f32) as usize);
            }
            if self.left.last() == Some(&self.last) {
                self.left.swap(0, BATTLES.len() - 1);
            }
        }
        self.last = self.left.pop().unwrap_or(BATTLES[0]);
        self.last
    }
}

impl Deck {
    fn start(&mut self, sound: &Sound) {
        let Some(stream) = sound.streams.first() else { return };
        self.volume_db = sound.volume_db;
        (self.level, self.target) = (0.0, 1.0);
        self.player.set_stream(stream);
        self.player.set_volume_db(-80.0);
        self.player.play();
    }
    fn update(&mut self, dt: f32) {
        if self.level == 0.0 && self.target == 0.0 {
            return;
        }
        let step = dt / CROSSFADE_SECONDS;
        self.level += (self.target - self.level).clamp(-step, step);
        if self.level <= 0.0 && self.target == 0.0 {
            self.player.stop();
            return;
        }
        // Equal power, so that the middle of a crossfade does not dip.
        let gain = (self.level * std::f32::consts::FRAC_PI_2).sin();
        self.player.set_volume_db(self.volume_db + linear_to_db(gain.max(1e-4) as f64) as f32);
    }
}

/// Index of the player to use: the oldest with the same sound if there are `limit` of those, else
/// a free one, else the oldest.
fn choose<P>(
    pool: &[(P, Slot)],
    playing: impl Fn(&P) -> bool,
    sound: usize,
    limit: usize,
) -> usize {
    let busy: Vec<bool> = pool.iter().map(|(p, _)| playing(p)).collect();
    let oldest = |of: &dyn Fn(usize) -> bool| {
        (0..pool.len())
            .filter(|&i| of(i))
            .min_by(|&a, &b| pool[a].1.started.total_cmp(&pool[b].1.started))
    };
    let same = |i: usize| busy[i] && pool[i].1.sound == sound;
    if (0..pool.len()).filter(|&i| same(i)).count() >= limit
        && let Some(i) = oldest(&same)
    {
        return i;
    }
    oldest(&|i| !busy[i]).or_else(|| oldest(&|_| true)).expect("pools are not empty")
}

fn make_buses() {
    let mut server = AudioServer::singleton();
    for bus in Bus::ALL {
        if server.get_bus_index(bus.name()) < 0 {
            let index = server.get_bus_count();
            server.add_bus();
            server.set_bus_name(index, bus.name());
            server.set_bus_send(index, "Master");
        }
    }
    // Eight blobs shooting at once add up.
    if server.get_bus_effect_count(0) == 0 {
        server.add_bus_effect(0, &AudioEffectHardLimiter::new_gd());
    }
}

fn load_manifest() -> (Vec<Sound>, HashMap<String, usize>) {
    let (mut sounds, mut ids) = <(Vec<Sound>, HashMap<String, usize>)>::default();
    let text = FileAccess::get_file_as_string(MANIFEST);
    let entries = Json::parse_string(&text)
        .try_to::<VarDictionary>()
        .ok()
        .and_then(|root| root.get("sounds"))
        .and_then(|s| s.try_to::<VarDictionary>().ok());
    let Some(entries) = entries else {
        godot_warn!("no usable audio manifest at {MANIFEST}; playing without sound");
        return (sounds, ids);
    };
    for (id, entry) in entries.iter_shared() {
        let Ok(entry) = entry.try_to::<VarDictionary>() else { continue };
        // All numbers in JSON are floats.
        let number = |key: &str, default: f32| {
            entry.get(key).and_then(|v| v.try_to::<f64>().ok()).map_or(default, |v| v as f32)
        };
        let list = |key: &str| {
            entry.get(key).and_then(|v| v.try_to::<VarArray>().ok()).unwrap_or_default()
        };
        let looped = entry.get("loop").is_some_and(|v| v.booleanize());
        let files = list("files");
        let streams = files.iter_shared().filter_map(|path| {
            let stream = try_load::<AudioStream>(&path.stringify()).ok()?;
            if let Ok(mut ogg) = stream.clone().try_cast::<AudioStreamOggVorbis>() {
                ogg.set_loop(looped);
            }
            Some(stream)
        });
        let pitch: Vec<f32> = list("pitch")
            .iter_shared()
            .filter_map(|v| v.try_to::<f64>().ok())
            .map(|v| v as f32)
            .collect();
        let bus = entry.get("bus").map(|b| b.stringify().to_string());
        sounds.push(Sound {
            streams: streams.collect(),
            bus: match bus.as_deref() {
                Some("music") => Bus::Music.name(),
                Some("ui") => Bus::Ui.name(),
                _ => Bus::Sfx.name(),
            },
            volume_db: number("volume_db", 0.0),
            pitch: match pitch[..] {
                [lo, hi] => (lo, hi),
                _ => (1.0, 1.0),
            },
            polyphony: number("max_polyphony", 4.0).max(1.0) as usize,
            last: 0,
            last_time: 0.0,
        });
        ids.insert(id.stringify().to_string(), sounds.len() - 1);
    }
    (sounds, ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    #[test]
    fn pool_prefers_free_players_and_limits_repeats() {
        let slot = |sound, started| Slot { sound, started };
        // (playing, slot)
        let pool = [
            (true, slot(1, 3.0)),
            (true, slot(1, 2.0)),
            (false, slot(9, 9.0)),
            (true, slot(2, 1.0)),
        ];
        assert_eq!(choose(&pool, |p| *p, 1, 5), 2);
        assert_eq!(choose(&pool, |p| *p, 1, 2), 1);
        let full = pool.map(|(_, s)| (true, s));
        assert_eq!(choose(&full, |p| *p, 7, 2), 3);
    }

    #[test]
    fn battle_loops_take_turns_in_random_order() {
        let mut openers = std::collections::BTreeSet::new();
        for start in 0..200u32 {
            let (mut shuffle, mut seed) = (Shuffle::default(), start.wrapping_mul(0x9e37_79b9));
            let played: Vec<_> = (0..60).map(|_| shuffle.next(|| random(&mut seed))).collect();
            assert!(played.windows(2).all(|w| w[0] != w[1]), "{played:?}");
            for round in played.chunks(BATTLES.len()) {
                let mut round = round.to_vec();
                round.sort();
                assert_eq!(round, BATTLES);
            }
            assert!(played.chunks(6).any(|c| c != &played[..6]), "always the same order");
            openers.insert(played[0]);
        }
        assert_eq!(openers.len(), BATTLES.len());
    }

    #[test]
    fn there_is_a_file_for_all_music() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../godot/assets/audio");
        let manifest = std::fs::read_to_string(format!("{folder}/audio_manifest.json")).unwrap();
        for id in BATTLES.iter().chain(&["music_showdown"]) {
            assert!(manifest.contains(&format!("\"{id}\": {{")), "{id} is not in the manifest");
            assert!(std::path::Path::new(&format!("{folder}/music/{id}.ogg")).exists(), "{id}");
        }
    }

    /// The entries of the runtime manifest by id. It has one per line.
    fn manifest() -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(godot(MANIFEST)).expect("part of the project");
        let entry = |l: &str| {
            let (id, rest) = l.strip_prefix("    \"")?.split_once("\": ")?;
            Some((id.to_string(), rest.to_string()))
        };
        text.lines().filter_map(entry).collect()
    }

    fn godot(path: &str) -> PathBuf {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot");
        project.join(path.strip_prefix("res://").expect("a path in the project"))
    }

    /// The code of this crate, by file.
    fn sources() -> Vec<(String, String)> {
        let mut todo = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut out = vec![];
        while let Some(path) = todo.pop() {
            if path.is_dir() {
                todo.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
            } else {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((path.file_name().unwrap().to_string_lossy().into_owned(), text));
            }
        }
        out
    }

    /// Whatever is in quotes and looks like the id of a sound: `two_words` or more.
    fn ids_in(line: &str) -> impl Iterator<Item = &str> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let id = move |s: &&str| s.contains('_') && s.chars().all(plain);
        line.split('"').skip(1).step_by(2).filter(id)
    }

    #[test]
    fn every_file_in_the_manifest_exists() {
        let manifest = manifest();
        assert!(manifest.len() > 100);
        for (id, entry) in &manifest {
            let files: Vec<_> = entry.split('"').filter(|s| s.starts_with("res://")).collect();
            assert!(!files.is_empty(), "{id} has no files");
            for file in files {
                assert!(godot(file).is_file(), "{id}: {file} is missing");
                assert!(godot(&format!("{file}.import")).is_file(), "{file} was never imported");
            }
        }
    }

    #[test]
    fn every_theme_has_an_ambience_of_its_own() {
        let manifest = manifest();
        let mut seen = BTreeSet::new();
        for theme in crate::editor::palette::themes() {
            let id = crate::cues::ambience(theme);
            assert!(seen.insert(id), "{theme:?} sounds like another one");
            let entry = manifest.get(id).unwrap_or_else(|| panic!("{theme:?} wants {id}"));
            assert!(entry.contains("\"loop\": true"), "{id} would end");
        }
        assert!(seen.len() >= 13);
    }

    #[test]
    fn every_sound_in_the_code_is_in_the_manifest() {
        let manifest = manifest();
        let mut found = 0;
        for (file, text) in sources() {
            for line in text.lines() {
                let ours = match file.as_str() {
                    // Nothing but sounds in there.
                    "cues.rs" => true,
                    _ => ["play_ui(", "sound", "Sound", "bare_button("]
                        .iter()
                        .any(|s| line.contains(s)),
                };
                for id in ids_in(line).filter(|_| ours) {
                    assert!(manifest.contains_key(id), "{file} wants {id}: {line}");
                    found += 1;
                }
            }
        }
        assert!(found > 100, "found only {found}");
    }

    #[test]
    fn nothing_in_the_manifest_is_for_nobody() {
        let sources = sources();
        // The music has a fanfare of its own.
        for id in manifest().keys().filter(|id| *id != "match_victory") {
            let quoted = format!("\"{id}\"");
            assert!(sources.iter().any(|s| s.1.contains(&quoted)), "nobody plays {id}");
        }
    }
}
