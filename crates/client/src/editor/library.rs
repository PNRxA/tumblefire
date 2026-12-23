//! Maps that the player made or was given: one file each, in a directory of their own.
//!
//! For choosing maps elsewhere, [`list`] and [`load`] are all it takes: `list()` says what there
//! is, and every entry whose `state` is [`State::Ready`] can be loaded and put into
//! `RoomSettings::custom_maps`.
//!
//! A file is a few lines of text, `key: value`. Anybody may have written it, so nothing in it is
//! trusted: files that make no sense are listed as [`State::Broken`].
//!
//! ```text
//! tumblefire-map 1
//! name: Sunday Lunch
//! edited: 1790000000
//! code: TFM2-...        (or TFM1-..., from before there were cannons)
//! thumbnail: (JPEG, base64url)
//! ```

use super::model;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tumblefire_core::maps::{self, ShareError, decode_draft, encode_share};
use tumblefire_core::protocol::MapDef;

const MAGIC: &str = "tumblefire-map 1";
pub const EXTENSION: &str = "tfmap";
/// The map being edited right now, if it has changes.
const AUTOSAVE: &str = "autosave.draft";
/// Autosaves from earlier on, `unsaved-1.draft` and so on. They stay until the player has decided.
const UNSAVED: &str = "unsaved-";
const DRAFT: &str = ".draft";
const MAX_FILE: u64 = 512 * 1024;
const MAX_THUMBNAIL: usize = 300 * 1024;
/// More files than this are not even looked at.
const MAX_MAPS: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Can be played.
    Ready,
    /// Not finished; says what the first problem is.
    Draft(String),
    /// Cannot be opened, and why.
    Broken(String),
}

#[derive(Clone, Debug)]
pub struct MapEntry {
    /// For [`load`].
    pub id: String,
    pub name: String,
    pub state: State,
    /// Seconds since 1970.
    pub edited: u64,
    /// JPEG, 480 x 270.
    pub thumbnail: Option<Vec<u8>>,
}

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the maps are; to be called once at the start.
pub fn init(dir: &Path) {
    *DIR.lock().unwrap() = Some(dir.into());
}
pub fn library() -> Library {
    let dir = DIR.lock().unwrap().clone();
    Library { dir: dir.unwrap_or_else(|| std::env::temp_dir().join("tumblefire-maps")) }
}

/// All maps, those edited last first.
pub fn list() -> Vec<MapEntry> {
    library().list()
}
/// A map that can be played. The error is for the player.
pub fn load(id: &str) -> Result<MapDef, String> {
    let map = library().open(id)?;
    maps::validate(&map).map_err(|e| e.to_string())?;
    Ok(map)
}

pub struct Library {
    pub dir: PathBuf,
}

/// Contents of a file, as far as they made sense.
#[derive(Default)]
struct Contents {
    name: String,
    edited: u64,
    code: String,
    thumbnail: Option<Vec<u8>>,
    /// The map that was open; for the autosave.
    from: Option<String>,
}

impl Contents {
    /// The same file for a map with another name, which depends on the old one. Everything else
    /// stays as it is, even if the editor could not cope with it.
    fn named(&self, name: impl FnOnce(&str) -> String) -> Result<String, String> {
        let mut map = decode_draft(&self.code).map_err(|e| sentence(&e.to_string()))?;
        map.name = clean(&name(&clean(&map.name)));
        let thumbnail = self.thumbnail.as_deref();
        Ok(lines(&map.name, now(), &encode_share(&map), thumbnail, None))
    }
}

/// A name without anything that cannot be seen, and not too long.
fn clean(name: &str) -> String {
    let mut map = MapDef { name: name.into(), ..Default::default() };
    model::sanitize(&mut map);
    map.name
}

impl Library {
    pub fn list(&self) -> Vec<MapEntry> {
        let Ok(files) = fs::read_dir(&self.dir) else { return vec![] };
        let ids = files.flatten().filter_map(|f| {
            let path = f.path();
            let known = path.extension().is_some_and(|e| e == EXTENSION);
            let stem = path.file_stem()?.to_str()?.to_string();
            (known && is_id(&stem)).then_some(stem)
        });
        let mut out: Vec<MapEntry> = ids.take(MAX_MAPS).map(|id| self.entry(id)).collect();
        out.sort_by(|a, b| (b.edited, &a.name, &a.id).cmp(&(a.edited, &b.name, &b.id)));
        out
    }

    fn entry(&self, id: String) -> MapEntry {
        let mut entry =
            MapEntry { name: id.clone(), id, state: State::Ready, edited: 0, thumbnail: None };
        let contents = match self.read(&entry.id) {
            Ok(c) => c,
            Err(e) => return MapEntry { state: State::Broken(e), ..entry },
        };
        if !contents.name.is_empty() {
            entry.name = contents.name;
        }
        (entry.edited, entry.thumbnail) = (contents.edited, contents.thumbnail);
        match unpack(&contents.code) {
            Err(e) => entry.state = State::Broken(e),
            Ok(Draft { map, .. }) => {
                if !map.name.is_empty() {
                    entry.name = map.name.clone();
                }
                if let Err(e) = maps::validate(&map) {
                    entry.state = State::Draft(e.to_string());
                }
            }
        }
        entry
    }

    /// Any map, also an unfinished one, made fit for editing.
    pub fn open(&self, id: &str) -> Result<MapDef, String> {
        Ok(self.open_draft(id)?.map)
    }
    /// The same, for whoever is going to write it back.
    pub fn open_draft(&self, id: &str) -> Result<Draft, String> {
        unpack(&self.read(id)?.code)
    }

    /// Where the map with this id is, or would be.
    pub fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !is_id(id) {
            return Err("there is no such map".into());
        }
        Ok(self.dir.join(format!("{id}.{EXTENSION}")))
    }

    fn read(&self, id: &str) -> Result<Contents, String> {
        parse(&read_file(&self.path(id)?)?)
    }

    /// Writes a map, over the one with this id, or as a new one. Returns the id. Refuses what could
    /// not be read again.
    pub fn save(
        &self,
        id: Option<&str>,
        map: &MapDef,
        thumbnail: Option<&[u8]>,
    ) -> Result<String, String> {
        let id = match id {
            Some(id) => id.to_string(),
            None => self.new_id(&map.name),
        };
        self.write(&self.path(&id)?, &render(map, thumbnail, None)?)?;
        Ok(id)
    }

    fn write(&self, path: &Path, text: &str) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("The map could not be saved: {e}");
        fs::create_dir_all(&self.dir).map_err(failed)?;
        // Either the old or the new one, whatever happens in between.
        let new = path.with_extension("part");
        fs::write(&new, text).map_err(failed)?;
        fs::rename(&new, path).map_err(failed)
    }

    fn new_id(&self, name: &str) -> String {
        let mut stem: String = maps::slug(name)
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(40)
            .collect();
        if stem.trim_matches('-').is_empty() {
            stem = "map".into();
        }
        let free = |id: &String| !self.dir.join(format!("{id}.{EXTENSION}")).exists();
        if free(&stem) {
            return stem;
        }
        (2..).map(|n| format!("{stem}-{n}")).find(free).unwrap()
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let contents = self.read(id)?;
        self.write(&self.path(id)?, &contents.named(|_| name.into())?)
    }

    pub fn duplicate(&self, id: &str) -> Result<String, String> {
        let mut new = String::new();
        let text = self.read(id)?.named(|old| {
            new = self.free_name(old);
            new.clone()
        })?;
        let id = self.new_id(&new);
        self.write(&self.path(&id)?, &text)?;
        Ok(id)
    }

    /// The name itself, or with a number that no other map has.
    pub fn free_name(&self, name: &str) -> String {
        let taken: Vec<String> = self.list().into_iter().map(|e| e.name).collect();
        if !taken.iter().any(|t| t == name) {
            return name.into();
        }
        let bare = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        let bare: String = if bare.is_empty() { name } else { bare }.chars().take(28).collect();
        let numbered = (2..).map(|n| format!("{} {n}", bare.trim_end()));
        numbered.into_iter().find(|n| !taken.contains(n)).unwrap()
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        fs::remove_file(self.path(id)?).map_err(|e| format!("It could not be deleted: {e}"))
    }

    /// Adds a picture to a map that has none, or a wrong one.
    pub fn set_thumbnail(&self, id: &str, jpeg: &[u8]) -> Result<(), String> {
        let contents = self.read(id)?;
        let text = lines(&contents.name, contents.edited, &contents.code, Some(jpeg), None);
        self.write(&self.path(id)?, &text)
    }

    // What happens when is up to [`super::work::Work`].

    /// Keeps what is being edited, in case of a crash. `from` is the map it is a new version of.
    pub fn write_autosave(&self, from: Option<&str>, map: &MapDef) -> Result<(), String> {
        self.write(&self.dir.join(AUTOSAVE), &render(map, None, from)?)
    }
    pub fn clear_autosave(&self) {
        let _ = fs::remove_file(self.dir.join(AUTOSAVE));
    }
    /// Puts the autosave, if there is one, where the next one does not replace it.
    pub fn set_aside(&self) -> Result<(), String> {
        let old = self.dir.join(AUTOSAVE);
        if !old.exists() {
            return Ok(());
        }
        let places = (1..).map(|n| self.dir.join(format!("{UNSAVED}{n}{DRAFT}")));
        let free = places.into_iter().find(|p| !p.exists()).unwrap();
        fs::rename(old, free).map_err(|e| format!("Unsaved work from earlier is in the way: {e}"))
    }
    /// Work that was never saved, the latest first.
    pub fn unsaved(&self) -> Vec<Unsaved> {
        let Ok(files) = fs::read_dir(&self.dir) else { return vec![] };
        let names = files.flatten().filter_map(|f| f.file_name().into_string().ok());
        let mut out: Vec<Unsaved> = names
            .filter(|n| n.starts_with(UNSAVED) && n.ends_with(DRAFT))
            .map(|file| {
                let contents = read_file(&self.dir.join(&file)).and_then(|text| parse(&text));
                let edited = contents.as_ref().map_or(0, |c| c.edited);
                // Not if that is gone.
                let there = |id: &String| self.path(id).is_ok_and(|p| p.exists());
                let from = contents.as_ref().ok().and_then(|c| c.from.clone()).filter(there);
                let draft = contents.and_then(|c| unpack(&c.code));
                Unsaved { file, edited, from, draft }
            })
            .collect();
        out.sort_by(|a, b| (b.edited, &a.file).cmp(&(a.edited, &b.file)));
        out
    }
    /// Unsaved work becomes the autosave again.
    pub fn take_back(&self, file: &str) -> Result<(), String> {
        self.set_aside()?;
        fs::rename(self.dir.join(file), self.dir.join(AUTOSAVE)).map_err(|e| e.to_string())
    }
    /// Unsaved work becomes a map of the library, just as it is. Returns the id.
    pub fn shelve(&self, file: &str) -> Result<String, String> {
        let id = self.new_id("unsaved work");
        fs::rename(self.dir.join(file), self.path(&id)?).map_err(|e| e.to_string())?;
        Ok(id)
    }
    /// Deletes unsaved work: only if the player says so.
    pub fn forget(&self, file: &str) -> Result<(), String> {
        fs::remove_file(self.dir.join(file)).map_err(|e| format!("It could not be deleted: {e}"))
    }
    /// When a map was last saved, in seconds since 1970.
    pub fn edited(&self, id: &str) -> Option<u64> {
        Some(self.read(id).ok()?.edited)
    }
}

/// A map as it can be edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub map: MapDef,
    /// How many elements of it had to be left out, because there are too many. A file that this
    /// is not 0 for must not be replaced by the map.
    pub missing: usize,
}

/// An autosave that nobody has decided about yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsaved {
    pub file: String,
    /// Seconds since 1970.
    pub edited: u64,
    /// The map in the library that it is a new version of.
    pub from: Option<String>,
    /// Or why it cannot be read.
    pub draft: Result<Draft, String>,
}

/// A map from a file somewhere else: one of these files, or just the code. It has to be fit for
/// playing, or a draft of one's own.
pub fn import_file(path: &Path) -> Result<Draft, String> {
    let text = read_file(path)?;
    match parse(&text) {
        Ok(contents) => unpack(&contents.code),
        Err(_) => unpack(&text),
    }
}

/// A map from a text that was pasted.
pub fn import_code(text: &str) -> Result<MapDef, String> {
    maps::decode_share(text).map_err(|e| match e {
        ShareError::NotAMap => {
            "That is not a map code. They start with TFM2- and are quite long.".to_string()
        }
        ShareError::OtherVersion => "That map is from another version of the game.".into(),
        ShareError::Damaged => "Part of that code is missing or changed. Copy all of it.".into(),
        ShareError::Invalid(e) => format!("That map cannot be played: {e}."),
    })
}

/// Writes one of these files somewhere else.
pub fn export_file(path: &Path, map: &MapDef, thumbnail: Option<&[u8]>) -> Result<(), String> {
    fs::write(path, render(map, thumbnail, None)?).map_err(|e| format!("That did not work: {e}"))
}

/// Ids are names of files, and never lead anywhere else.
fn is_id(id: &str) -> bool {
    let fine = |c: char| c.is_alphanumeric() || " -_().,'!&+".contains(c);
    !id.is_empty() && id.len() <= 120 && !id.starts_with('.') && id.chars().all(fine)
}

fn read_file(path: &Path) -> Result<String, String> {
    let failed = |e: std::io::Error| format!("The file cannot be read: {e}");
    let meta = fs::metadata(path).map_err(failed)?;
    if !meta.is_file() {
        return Err("That is not a file".into());
    }
    if meta.len() > MAX_FILE {
        return Err("The file is far too large for a map".into());
    }
    let mut bytes = vec![];
    fs::File::open(path).map_err(failed)?.take(MAX_FILE).read_to_end(&mut bytes).map_err(failed)?;
    String::from_utf8(bytes).map_err(|_| "This is not a map".into())
}

fn parse(text: &str) -> Result<Contents, String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim) != Some(MAGIC) {
        return Err("This is not a map".into());
    }
    let mut out = Contents::default();
    for line in lines {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "name" => {
                // Shown even if the map itself is broken.
                out.name = clean(value);
            }
            "edited" => out.edited = value.parse().unwrap_or(0),
            "code" => out.code = value.into(),
            "from" => out.from = Some(value.into()),
            "thumbnail" if value.len() <= MAX_THUMBNAIL * 4 / 3 + 4 => {
                let jpeg = maps::from_base64(value);
                out.thumbnail = jpeg.filter(|j| is_jpeg(j));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// By its first bytes, and with sensible dimensions.
fn is_jpeg(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return false;
    }
    let mut at = 2;
    while let Some(&[0xff, marker, hi, lo, ..]) = bytes.get(at..) {
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let size =
                |i: usize| bytes.get(at + i..at + i + 2).map(|b| b[0] as u32 * 256 + b[1] as u32);
            return [5, 7].into_iter().all(|i| size(i).is_some_and(|s| (1..=2048).contains(&s)));
        }
        at += 2 + (hi as usize * 256 + lo as usize).max(2);
    }
    false
}

fn unpack(code: &str) -> Result<Draft, String> {
    let mut map = decode_draft(code).map_err(|e| sentence(&e.to_string()))?;
    let missing = model::surplus(&map);
    model::sanitize(&mut map);
    Ok(Draft { map, missing })
}
fn sentence(s: &str) -> String {
    s.char_indices().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect()
}

/// Fails if the map could not be read again from the result.
fn render(map: &MapDef, thumbnail: Option<&[u8]>, from: Option<&str>) -> Result<String, String> {
    let code = encode_share(map);
    if !unpack(&code).is_ok_and(|back| back.missing == 0) {
        return Err("There is too much on this map to save it. Remove something first".into());
    }
    Ok(lines(&map.name, now(), &code, thumbnail, from))
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn lines(
    name: &str,
    edited: u64,
    code: &str,
    thumbnail: Option<&[u8]>,
    from: Option<&str>,
) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let mut out = format!("{MAGIC}\nname: {name}\nedited: {edited}\ncode: {code}\n");
    if let Some(from) = from {
        out += &format!("from: {from}\n");
    }
    if let Some(jpeg) = thumbnail.filter(|j| j.len() <= MAX_THUMBNAIL) {
        out += &format!("thumbnail: {}\n", maps::to_base64(jpeg));
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::editor::palette;
    use tumblefire_core::protocol::*;

    /// An empty library that is deleted afterwards.
    pub struct Temporary(pub Library);
    impl Temporary {
        pub fn new(name: &str) -> Self {
            let name = format!("tumblefire-test-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&dir);
            Self(Library { dir })
        }
    }
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0.dir);
        }
    }

    /// The smallest thing that passes for one.
    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 1, 14, 1, 224, 1, 1, 17, 0];

    #[test]
    fn maps_are_kept() {
        let t = Temporary::new("kept");
        let lib = &t.0;
        assert!(lib.list().is_empty());
        for map in maps::all() {
            let id = lib.save(None, &map, Some(JPEG)).unwrap();
            assert_eq!(id, maps::slug(&map.name));
            assert_eq!(lib.open(&id), Ok(map));
        }
        let all = lib.list();
        assert_eq!(all.len(), maps::all().len());
        assert!(
            all.iter().all(|e| e.state == State::Ready && e.thumbnail.as_deref() == Some(JPEG))
        );

        let copy = lib.duplicate("tilt").unwrap();
        assert_eq!((copy.as_str(), lib.open(&copy).unwrap().name.as_str()), ("tilt-2", "Tilt 2"));
        assert_eq!(lib.duplicate(&copy).unwrap(), "tilt-3");
        lib.rename(&copy, "Über\nthe  Top").unwrap();
        assert_eq!(lib.open(&copy).unwrap().name, "Überthe  Top");
        lib.set_thumbnail(&copy, JPEG).unwrap();
        lib.delete(&copy).unwrap();
        assert!(lib.open(&copy).is_err() && lib.delete(&copy).is_err());

        // Unfinished ones, too.
        let mut draft = palette::blank();
        draft.spawns.clear();
        let id = lib.save(None, &draft, None).unwrap();
        assert_eq!(lib.open(&id), Ok(draft.clone()));
        let entry = lib.list().into_iter().find(|e| e.id == id).unwrap();
        assert!(matches!(entry.state, State::Draft(_)));
        // Names that make no file name.
        for name in ["../../etc/passwd", "???", "ありがとう", ""] {
            draft.name = name.into();
            let id = lib.save(None, &draft, None).unwrap();
            assert!(is_id(&id) && lib.open(&id).is_ok(), "{id}");
        }
    }

    #[test]
    fn autosave() {
        let t = Temporary::new("autosave");
        let lib = &t.0;
        assert!(lib.unsaved().is_empty() && lib.set_aside().is_ok());
        let map = palette::blank();
        // What is there after a crash.
        let left = || {
            lib.set_aside().unwrap();
            let all = lib.unsaved();
            assert_eq!(all.len(), 1);
            lib.take_back(&all[0].file).unwrap();
            (all[0].from.clone(), all[0].draft.clone().map(|d| d.map))
        };
        lib.write_autosave(None, &map).unwrap();
        assert_eq!(left(), (None, Ok(map.clone())));
        assert!(lib.list().is_empty(), "not one of the maps");
        let id = lib.save(None, &map, None).unwrap();
        lib.write_autosave(Some(&id), &map).unwrap();
        assert_eq!(left(), (Some(id.clone()), Ok(map.clone())));
        lib.delete(&id).unwrap();
        assert_eq!(left(), (None, Ok(map.clone())));
        lib.write_autosave(Some("../x"), &map).unwrap();
        assert_eq!(left(), (None, Ok(map)));
        fs::write(lib.dir.join(AUTOSAVE), "tumblefire-map 1\ncode: TFM1-zzzz").unwrap();
        assert!(left().1.is_err());
        lib.clear_autosave();
        lib.set_aside().unwrap();
        assert!(lib.unsaved().is_empty());
    }

    /// A map with too much of everything for the editor, as older versions have written them.
    pub fn huge(props: usize) -> String {
        let mut map = palette::blank();
        let thing = PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), Default::default());
        map.props = vec![thing; props];
        lines(&map.name, 5, &encode_share(&map), None, None)
    }

    #[test]
    fn nothing_is_saved_that_cannot_be_read_again() {
        let t = Temporary::new("too-much");
        let lib = &t.0;
        // As much as a draft can have of everything, and as large.
        let step = std::f32::consts::FRAC_PI_6;
        let point = |i: usize| tumblefire_core::Vec2::from_angle(i as f32 * step) * 3.0;
        let shape = Shape::Poly { points: (0..12).map(point).collect() };
        let mut map = palette::blank();
        let floor = StaticDef::new(shape.clone(), Default::default());
        let mut n = 0.0;
        let mut turned = || {
            n += 0.001;
            n
        };
        use maps::limits::*;
        map.statics = (0..STATICS * 2)
            .map(|_| StaticDef {
                rot: turned(),
                motion: Some(MotionDef { offset: point(0), period: 2.0, phase: 0.0, spin: 0.0 }),
                crumble: Some(CrumbleDef { delay: 1.0, gone: 1.0 }),
                ..floor.clone()
            })
            .collect();
        let thing = PropDef::new(PropKind::Crate, shape, Default::default());
        map.props = (0..PROPS * 2).map(|_| PropDef { rot: turned(), ..thing.clone() }).collect();
        map.joints = vec![
            JointDef {
                a: BodyRef::Prop(200 % (PROPS * 2) as u16),
                b: BodyRef::Prop(0),
                anchor_a: Default::default(),
                anchor_b: Default::default(),
                kind: JointKind::Hinge {
                    limits: Some((0.0, 1.0)),
                    motor: Some(MotorDef { speed: 1.0, max_torque: 1.0 }),
                },
                collide: true,
            };
            JOINTS * 2
        ];
        let id = lib.save(None, &map, None).unwrap();
        assert_eq!(lib.open_draft(&id), Ok(Draft { map: map.clone(), missing: 0 }));
        lib.write_autosave(None, &map).unwrap();
        // One more would be lost.
        let before = fs::read_to_string(lib.path(&id).unwrap()).unwrap();
        map.props.push(thing);
        for id in [None, Some(id.as_str())] {
            assert!(lib.save(id, &map, None).is_err());
        }
        assert!(lib.write_autosave(None, &map).is_err());
        assert!(export_file(&lib.dir.join("out.txt"), &map, None).is_err());
        assert_eq!(lib.list().len(), 1);
        assert_eq!(fs::read_to_string(lib.path(&id).unwrap()).unwrap(), before);
    }

    #[test]
    fn what_does_not_fit_stays_in_its_file() {
        let t = Temporary::new("huge");
        let lib = &t.0;
        fs::create_dir_all(&lib.dir).unwrap();
        fs::write(lib.path("huge").unwrap(), huge(168)).unwrap();
        let draft = lib.open_draft("huge").unwrap();
        assert_eq!((draft.map.props.len(), draft.missing), (128, 40));
        assert_eq!(import_file(&lib.path("huge").unwrap()), Ok(draft));
        // Neither another name nor a copy need the editor.
        lib.rename("huge", "Vast").unwrap();
        let copy = lib.duplicate("huge").unwrap();
        for (id, name) in [("huge", "Vast"), (copy.as_str(), "Vast 2")] {
            let map = decode_draft(&lib.read(id).unwrap().code).unwrap();
            assert_eq!((map.props.len(), map.name.as_str()), (168, name));
        }
        // An autosave that is too much even for that.
        fs::write(lib.dir.join(AUTOSAVE), huge(3600)).unwrap();
        lib.set_aside().unwrap();
        assert!(lib.unsaved()[0].draft.is_err());
        let id = lib.shelve(&lib.unsaved()[0].file).unwrap();
        assert!(lib.unsaved().is_empty());
        assert_eq!(fs::read_to_string(lib.path(&id).unwrap()).unwrap(), huge(3600));
        assert!(lib.list().iter().any(|e| e.id == id && matches!(e.state, State::Broken(_))));
    }

    #[test]
    fn hostile_files() {
        let t = Temporary::new("hostile");
        let lib = &t.0;
        fs::create_dir_all(&lib.dir).unwrap();
        let good = render(&palette::blank(), Some(JPEG), None).unwrap();
        let mut wrong = palette::blank();
        wrong.spawns = vec![tumblefire_core::Vec2 { x: f32::NAN, y: f32::INFINITY }; 900];
        wrong.name = "x\u{202e}".repeat(200);
        wrong.half_size.x = -1.0;
        let files: Vec<(&str, Vec<u8>, bool)> = vec![
            ("empty", vec![], true),
            ("binary", (0..=255u8).cycle().take(5000).collect(), true),
            ("huge", vec![b'a'; MAX_FILE as usize + 1], true),
            ("no-code", format!("{MAGIC}\nname: Lost").into_bytes(), true),
            ("half", good.as_bytes()[..good.len() / 3].to_vec(), true),
            ("nan", lines(&wrong.name, 1, &encode_share(&wrong), None, None).into_bytes(), false),
            ("bad-picture", good.replace("thumbnail: _", "thumbnail: A").into_bytes(), false),
            ("junk", format!("{good}\n::::\nedited: -99999999999999999999\n").into_bytes(), false),
        ];
        for (name, bytes, _) in &files {
            fs::write(lib.dir.join(format!("{name}.{EXTENSION}")), bytes).unwrap();
        }
        fs::create_dir(lib.dir.join("folder.tfmap")).unwrap();
        fs::write(lib.dir.join(".hidden.tfmap"), &good).unwrap();
        fs::write(lib.dir.join("other.txt"), &good).unwrap();
        let list = lib.list();
        assert_eq!(list.len(), files.len() + 1);
        for (name, _, broken) in &files {
            let entry = list.iter().find(|e| e.id == *name).unwrap();
            assert_eq!(matches!(entry.state, State::Broken(_)), *broken, "{entry:?}");
            assert!(entry.name.chars().count() <= 32 && !entry.name.contains('\u{202e}'));
            assert_eq!(lib.open(name).is_err(), *broken);
        }
        assert_eq!(list.iter().find(|e| e.id == "no-code").unwrap().name, "Lost");
        assert!(list.iter().find(|e| e.id == "bad-picture").unwrap().thumbnail.is_none());
        // Every kind of damage.
        for i in (0..good.len()).step_by(3) {
            let mut bytes = good.clone().into_bytes();
            bytes[i] = bytes[i].wrapping_add(1 + (i % 7) as u8);
            fs::write(lib.dir.join("half.tfmap"), bytes).unwrap();
            lib.entry("half".into());
            let _ = lib.open("half");
        }
        for id in ["", "..", "../kept/tilt", "/etc/passwd", "a/b", "a\\b", ".hidden", "a\0"] {
            assert!(lib.open(id).is_err() && lib.delete(id).is_err());
            assert!(lib.save(Some(id), &palette::blank(), None).is_err());
        }
    }

    #[test]
    fn exchange() {
        let t = Temporary::new("exchange");
        fs::create_dir_all(&t.0.dir).unwrap();
        let map = maps::all().remove(4);
        let path = t.0.dir.join("out.txt");
        export_file(&path, &map, None).unwrap();
        assert_eq!(import_file(&path), Ok(Draft { map: map.clone(), missing: 0 }));
        fs::write(&path, format!("  {}\n", encode_share(&map))).unwrap();
        assert_eq!(import_file(&path), Ok(Draft { map: map.clone(), missing: 0 }));
        fs::write(&path, "Dear diary").unwrap();
        assert!(import_file(&path).is_err());
        assert!(import_file(&t.0.dir).is_err());
        assert_eq!(import_code(&encode_share(&map)), Ok(map));
        for bad in ["", "hi", "TFM9-abc", "TFM1-abc", &encode_share(&MapDef::default())] {
            assert!(import_code(bad).is_err());
        }
    }
}
