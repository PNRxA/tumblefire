//! What is wrong with the map, how much more fits on it, and what might not be a good idea.

use super::model::{self, Item, Selection};
use tumblefire_core::Vec2;
use tumblefire_core::maps::{self, limits};
use tumblefire_core::protocol::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Keeps the map from being played, as opposed to advice.
    pub error: bool,
    pub text: String,
    /// What it is about.
    pub items: Selection,
}

/// How much of something there is, and may be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub name: &'static str,
    pub used: usize,
    pub max: usize,
    /// Fewer than this are not enough.
    pub min: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub notes: Vec<Note>,
    pub meters: Vec<Meter>,
}

impl Report {
    pub fn playable(&self) -> bool {
        !self.notes.iter().any(|n| n.error)
    }
    pub fn errors(&self) -> usize {
        self.notes.iter().filter(|n| n.error).count()
    }
    pub fn first_error(&self) -> Option<&Note> {
        self.notes.iter().find(|n| n.error)
    }
}

/// Looks at everything. Fast enough for every change.
pub fn check(map: &MapDef) -> Report {
    let mut notes: Vec<Note> = maps::problems(map)
        .into_iter()
        .map(|e| {
            let items = model::items_of(e.part);
            let mut text = sentence(&e.to_string());
            // Counted by the core as 1 of 1, whatever it is called here.
            if let Some(&item) = items.first() {
                text = format!("{}: {}", super::fields::title(map, &[item].into()), e.problem);
            }
            Note { error: true, text, items }
        })
        .collect();
    let size = encode(map).len();
    if notes.is_empty() {
        advise(map, &mut notes);
    }
    let meter = |name, used, max, min| Meter { name, used, max, min };
    let meters = vec![
        meter("Spawns", map.spawns.len(), limits::MAX_SPAWNS, limits::MIN_SPAWNS),
        meter("Platforms", map.statics.len(), limits::STATICS, 0),
        meter("Things", map.props.len(), limits::PROPS, 0),
        meter("Joints", map.joints.len(), limits::JOINTS, 0),
        meter("Hazards", map.hazards.len(), limits::HAZARDS, 0),
        meter("Pads", map.bounce_pads.len(), limits::BOUNCE_PADS, 0),
        meter("Zones", map.zones.len(), limits::ZONES, 0),
        meter("Portals", map.portals.len(), limits::PORTALS, 0),
        meter("Cannons", map.cannons.len(), limits::CANNONS, 0),
        meter("Lasers", map.beams.len(), limits::BEAMS, 0),
        meter("Magnets", map.magnets.len(), limits::MAGNETS, 0),
        meter("Buttons", map.plates.len(), limits::PLATES, 0),
        meter("Size", size, limits::ENCODED_BYTES, 0),
    ];
    Report { notes, meters }
}

fn sentence(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Things that are allowed, but hardly on purpose.
fn advise(map: &MapDef, notes: &mut Vec<Note>) {
    let mut warn = |text: String, items: Selection| notes.push(Note { error: false, text, items });
    let (lo, hi) = (map.half_size * -1.0, map.half_size);
    let title = |item: Item| super::fields::title(map, &[item].into());
    let solid: Vec<Vec<Vec2>> = (0..map.statics.len())
        .filter(|&i| !map.statics[i].one_way && map.statics[i].motion.is_none())
        .map(|i| model::outline(map, Item::Static(i)))
        .collect();
    for item in model::all(map) {
        let points = model::outline(map, item);
        let (l, h) = model::bounds(&points);
        let travels = match item {
            Item::Static(i) => map.statics[i].motion.is_some(),
            Item::Hazard(i) => map.hazards[i].motion.is_some(),
            _ => false,
        };
        let outside = h.x < lo.x || l.x > hi.x || h.y < lo.y || l.y > hi.y;
        if outside && !travels && !matches!(item, Item::Joint(_)) {
            warn(format!("{}: nobody will ever see it out there", title(item)), [item].into());
        }
        if let Item::Prop(i) = item {
            let middle = map.props[i].pos;
            if solid.iter().any(|s| model::contains(s, middle)) {
                warn(format!("{}: it is stuck in a platform", title(item)), [item].into());
            }
        }
    }
    // Sudden death leaves a small box in the middle.
    let safe = MapDef::FINAL_HALF_SIZE;
    let floor = map.statics.iter().enumerate().any(|(i, s)| {
        let (l, h) = model::bounds(&model::outline(map, Item::Static(i)));
        s.crumble.is_none()
            && s.brick.is_none()
            && l.x < safe.x
            && h.x > -safe.x
            && l.y < safe.y
            && l.y > -safe.y
    });
    if !floor {
        warn(
            "There is nothing to stand on in the middle, where sudden death ends".into(),
            Selection::new(),
        );
    }
    if (map.spawns.iter().map(|s| s.x).sum::<f32>() / map.spawns.len().max(1) as f32).abs() > 3.0 {
        warn(
            "Most spawn points are on one side".into(),
            (0..map.spawns.len()).map(Item::Spawn).collect(),
        );
    }
}
