//! What there is to lose: the map at hand compared with its file, and work from earlier on that was
//! never saved. Nothing of that goes away unless the player has saved it or thrown it away.
//!
//! While a map with changes is open, `autosave.draft` has a copy of it. Whatever is found there
//! otherwise is from a game that ended without a goodbye, and is put aside until the player has
//! decided about it, whatever they do in the meantime.

use super::library::{Library, Unsaved};
use tumblefire_core::protocol::MapDef;

pub struct Work {
    pub lib: Library,
    /// The map in the library that is being edited; none if it is new.
    pub open: Option<String>,
    /// As it is in the library.
    saved: MapDef,
    /// The autosave is of the map at hand, and not something from earlier.
    mine: bool,
}

/// What came of going on with unsaved work.
#[derive(Debug, PartialEq)]
pub enum Resumed {
    /// It is being edited.
    Going(MapDef),
    /// Its map has been saved since then, or has more on it than fits into the editor, so it is
    /// being edited as a new one.
    Copy(MapDef),
    /// There is more of it than fits into the editor. All of it is in the library now, there.
    Shelved(String),
}

impl Work {
    pub fn new(lib: Library) -> Self {
        // If that fails, `autosave` tries again before it writes anything.
        let _ = lib.set_aside();
        Self { lib, open: None, saved: MapDef::default(), mine: false }
    }

    /// Another map is being edited. `open`: where it is in the library.
    pub fn begin(&mut self, map: &MapDef, open: Option<String>) {
        self.saved = if open.is_some() { map.clone() } else { MapDef::default() };
        self.open = open;
        self.mine = false;
    }
    pub fn dirty(&self, map: &MapDef) -> bool {
        *map != self.saved
    }

    /// Writes the map into the library. Returns the id.
    pub fn save(&mut self, map: &MapDef) -> Result<String, String> {
        let id = self.lib.save(self.open.as_deref(), map, None)?;
        self.open = Some(id.clone());
        self.saved = map.clone();
        self.end();
        Ok(id)
    }

    /// Keeps the changes, in case of a crash.
    pub fn autosave(&mut self, map: &MapDef) -> Result<(), String> {
        if !self.dirty(map) {
            return Ok(());
        }
        if !self.mine {
            self.lib.set_aside()?;
            self.mine = true;
        }
        self.lib.write_autosave(self.open.as_deref(), map)
    }

    /// The changes are saved, or the player does not want them.
    pub fn end(&mut self) {
        if std::mem::take(&mut self.mine) {
            self.lib.clear_autosave();
        }
    }

    // ------------------------------------------------------------ from earlier

    /// The latest work that was never saved, and what cannot be read of it: that is among the maps
    /// of the library from now on, by these ids. Only while nothing is being edited.
    pub fn unsaved(&mut self) -> (Option<Unsaved>, Vec<String>) {
        if !self.mine {
            let _ = self.lib.set_aside();
        }
        let (fine, broken): (Vec<_>, Vec<_>) =
            self.lib.unsaved().into_iter().partition(|u| u.draft.is_ok());
        let shelved = broken.iter().filter_map(|u| self.lib.shelve(&u.file).ok()).collect();
        (fine.into_iter().next(), shelved)
    }

    /// Goes on with some of it.
    pub fn resume(&mut self, work: &Unsaved) -> Result<Resumed, String> {
        let draft = work.draft.clone()?;
        if draft.missing > 0 {
            return self.lib.shelve(&work.file).map(Resumed::Shelved);
        }
        let mut map = draft.map;
        let from = work.from.clone().filter(|id| self.lib.path(id).is_ok());
        // Saving must not replace something newer, or things that are not on this one.
        let newer = from.as_ref().is_some_and(|id| {
            self.lib.edited(id) > Some(work.edited)
                || self.lib.open_draft(id).is_ok_and(|d| d.missing > 0)
        });
        let old = from.filter(|_| !newer).and_then(|id| Some((self.lib.open(&id).ok()?, id)));
        self.lib.take_back(&work.file)?;
        if newer {
            map.name = self.lib.free_name(&map.name);
        }
        (self.saved, self.open) = match old {
            Some((map, id)) => (map, Some(id)),
            None => (MapDef::default(), None),
        };
        self.mine = true;
        Ok(if newer { Resumed::Copy(map) } else { Resumed::Going(map) })
    }

    /// The player does not want it.
    pub fn forget(&mut self, work: &Unsaved) -> Result<(), String> {
        self.lib.forget(&work.file)
    }
}

#[cfg(test)]
mod tests {
    use super::super::library::tests::{Temporary, huge};
    use super::super::palette;
    use super::*;

    /// A game that is started, with the maps of the last one.
    fn start(t: &Temporary) -> Work {
        Work::new(Library { dir: t.0.dir.clone() })
    }
    fn named(name: &str) -> MapDef {
        MapDef { name: name.into(), ..palette::blank() }
    }
    fn names(t: &Temporary) -> Vec<String> {
        t.0.unsaved().into_iter().map(|u| u.draft.unwrap().map.name).collect()
    }
    /// Work on a new map, and a game that ends in the middle of it.
    fn crash(t: &Temporary, map: &MapDef) {
        let mut w = start(t);
        w.begin(map, None);
        w.autosave(map).unwrap();
    }

    type Way<'a> = &'a dyn Fn(&mut Work, &str);

    #[test]
    fn whatever_else_is_done_unsaved_work_stays() {
        let old = named("Old");
        let lost = named("Hours of Work");
        // What players may do after they have dismissed the question.
        let looks_at_another = |w: &mut Work, id: &str| {
            w.begin(&w.lib.open(id).unwrap(), Some(id.into()));
            w.autosave(&w.lib.open(id).unwrap()).unwrap();
            w.end();
        };
        let changes_another = |w: &mut Work, id: &str| {
            w.begin(&w.lib.open(id).unwrap(), Some(id.into()));
            w.autosave(&named("Changed")).unwrap();
            w.save(&named("Changed")).unwrap();
            w.end();
        };
        let makes_a_new_one = |w: &mut Work, _: &str| {
            w.begin(&named("New"), None);
            w.autosave(&named("New")).unwrap();
            // Throws that away.
            w.end();
        };
        let saves_at_once = |w: &mut Work, _: &str| {
            w.begin(&named("New"), None);
            w.save(&named("New")).unwrap();
        };
        let ways: [Way; 4] =
            [&looks_at_another, &changes_another, &makes_a_new_one, &saves_at_once];
        for (i, way) in ways.iter().enumerate() {
            for asked in [true, false] {
                let t = Temporary::new(&format!("stays-{i}-{asked}"));
                let id = t.0.save(None, &old, None).unwrap();
                crash(&t, &lost);
                let mut w = start(&t);
                if asked {
                    let offer = w.unsaved().0.expect("it is offered");
                    assert_eq!(offer.draft.unwrap().map, lost);
                }
                way(&mut w, &id);
                assert_eq!(names(&t), ["Hours of Work"], "way {i}");
                let offer = start(&t).unsaved().0.expect("it is offered again");
                assert_eq!(offer.draft.unwrap().map, lost);
            }
        }
    }

    #[test]
    fn going_on_and_throwing_away() {
        let t = Temporary::new("going-on");
        let map = named("Mine");
        let id = t.0.save(None, &map, None).unwrap();
        let mut better = map.clone();
        better.spawns.pop();
        let mut w = start(&t);
        w.begin(&map, Some(id.clone()));
        assert!(!w.dirty(&map));
        w.autosave(&better).unwrap();
        // Two crashes in a row.
        crash(&t, &named("Second"));

        let mut w = start(&t);
        let offers = t.0.unsaved();
        assert_eq!(offers.len(), 2);
        let mine = offers.iter().find(|u| u.from.is_some()).unwrap();
        assert_eq!(w.resume(mine), Ok(Resumed::Going(better.clone())));
        assert!(w.dirty(&better) && w.open.as_ref() == Some(&id));
        assert_eq!(names(&t), ["Second"]);
        // It is safe the whole time, also before the next autosave.
        assert!(start(&t).lib.unsaved().iter().any(|u| u.draft.as_ref().unwrap().map == better));

        let mut w = start(&t);
        let mine = t.0.unsaved().into_iter().find(|u| u.from.is_some()).unwrap();
        w.resume(&mine).unwrap();
        assert_eq!(w.save(&better), Ok(id.clone()));
        assert_eq!(t.0.open(&id), Ok(better));
        assert_eq!(names(&t), ["Second"]);
        let second = w.unsaved().0.unwrap();
        w.forget(&second).unwrap();
        assert_eq!(w.unsaved(), (None, vec![]));
        assert_eq!(start(&t).unsaved(), (None, vec![]));
    }

    #[test]
    fn old_work_does_not_replace_what_was_saved_later() {
        let t = Temporary::new("older");
        let (map, mut later) = (named("Mine"), named("Mine"));
        let id = t.0.save(None, &map, None).unwrap();
        let mut w = start(&t);
        w.begin(&map, Some(id.clone()));
        let mut old = map.clone();
        old.spawns.pop();
        w.autosave(&old).unwrap();
        let mut w = start(&t);
        let mut offer = w.unsaved().0.unwrap();
        later.spawns.truncate(3);
        w.begin(&map, Some(id.clone()));
        w.save(&later).unwrap();
        // Saving takes no time here.
        offer.edited -= 1;
        let Ok(Resumed::Copy(copy)) = w.resume(&offer) else { panic!("not a copy") };
        assert_eq!((copy.name.as_str(), &copy.spawns), ("Mine 2", &old.spawns));
        assert!(w.dirty(&copy));
        assert_ne!(w.save(&copy), Ok(id.clone()));
        assert_eq!(t.0.open(&id), Ok(later));
    }

    #[test]
    fn old_work_does_not_replace_a_map_with_more_on_it() {
        let t = Temporary::new("more");
        std::fs::create_dir_all(&t.0.dir).unwrap();
        let file = t.0.path("huge").unwrap();
        std::fs::write(&file, huge(168)).unwrap();
        // As earlier versions did it.
        t.0.write_autosave(Some("huge"), &t.0.open("huge").unwrap()).unwrap();
        let mut w = start(&t);
        let offer = w.unsaved().0.unwrap();
        assert_eq!(offer.from.as_deref(), Some("huge"));
        let Ok(Resumed::Copy(copy)) = w.resume(&offer) else { panic!("not a copy") };
        w.save(&copy).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), huge(168));
    }

    #[test]
    fn unreadable_and_oversized_work_goes_into_the_library() {
        let t = Temporary::new("unreadable");
        crash(&t, &named("Fine"));
        t.0.set_aside().unwrap();
        std::fs::write(t.0.dir.join("autosave.draft"), "scrambled").unwrap();
        let mut w = start(&t);
        let (offer, shelved) = w.unsaved();
        assert_eq!(offer.as_ref().unwrap().draft.as_ref().unwrap().map.name, "Fine");
        assert_eq!(shelved.len(), 1);
        let file = t.0.path(&shelved[0]).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "scrambled");

        let mut large = offer.unwrap();
        large.draft.as_mut().unwrap().missing = 40;
        let Ok(Resumed::Shelved(id)) = w.resume(&large) else { panic!("not shelved") };
        assert_eq!(t.0.open(&id).unwrap().name, "Fine");
        assert_eq!(w.unsaved(), (None, vec![]));
    }
}
