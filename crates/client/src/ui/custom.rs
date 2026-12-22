//! Maps that people have built themselves, for the lobby to choose from.

use crate::editor::library::{self, State};
use tumblefire_core::protocol::{MAX_CUSTOM_MAPS, MapDef};

/// One that can be played.
#[derive(Clone, Debug)]
pub struct Custom {
    pub map: MapDef,
}

/// Everything in the workshop's library that is ready to be played.
pub fn library() -> Vec<Custom> {
    let ready = library::list().into_iter().filter(|e| e.state == State::Ready);
    ready.filter_map(|e| library::load(&e.id).ok()).map(|map| Custom { map }).collect()
}

/// What the lobby offers: those already chosen (which may be somebody else's) and the rest of
/// the library.
pub fn offered(chosen: &[MapDef], library: &[Custom]) -> Vec<Custom> {
    let known = |m: &MapDef| Custom { map: m.clone() };
    let mut all: Vec<_> = chosen.iter().map(known).collect();
    all.extend(library.iter().filter(|c| !chosen.contains(&c.map)).cloned());
    all
}

/// Chooses one, or no longer does. Says no if there are too many.
pub fn toggle(chosen: &mut Vec<MapDef>, map: &MapDef) -> bool {
    if let Some(i) = chosen.iter().position(|m| m == map) {
        chosen.remove(i);
    } else if chosen.len() < MAX_CUSTOM_MAPS {
        chosen.push(map.clone());
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_ones_come_first_and_once() {
        let map = |name: &str| MapDef { name: name.into(), ..Default::default() };
        let library: Vec<_> = ["A", "B"].map(|n| Custom { map: map(n) }).into();
        let mut chosen = vec![map("Theirs")];
        assert!(toggle(&mut chosen, &library[1].map));
        let names: Vec<_> = offered(&chosen, &library).into_iter().map(|c| c.map.name).collect();
        assert_eq!(names, ["Theirs", "B", "A"]);
        assert!(toggle(&mut chosen, &library[1].map));
        assert_eq!(chosen.len(), 1);
        for i in 0..MAX_CUSTOM_MAPS {
            assert_eq!(toggle(&mut chosen, &map(&format!("{i}"))), i + 1 < MAX_CUSTOM_MAPS);
        }
    }
}
