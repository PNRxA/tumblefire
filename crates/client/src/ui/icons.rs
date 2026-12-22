//! Pictograms: one for every card, damage kind and interface symbol. The pictures themselves are
//! in [`art`].

mod art;

use super::kit::*;
use crate::arena::brush::{Brush, Xf};
use crate::arena::stencil::Stencil;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::DamageKind;

/// Keywords found in card icon names (or in card names, as a fallback), most specific first,
/// mapped to a glyph.
const WORDS: &[(&str, &str)] = &[
    ("hug", "hug"),
    ("umbrella", "umbrella"),
    ("rope", "rope"),
    ("campfire", "campfire"),
    ("envelope", "envelope"),
    ("plane", "plane"),
    ("couch", "couch"),
    ("mullet", "mullet"),
    ("bee", "bee"),
    ("cow", "cow"),
    ("butter", "butter"),
    ("pocket", "pocket"),
    ("wreck", "wreck"),
    ("mask", "mask"),
    ("foil", "foil"),
    ("ticket", "ticket"),
    ("coin", "coin"),
    ("cart", "cart"),
    ("drum", "drum"),
    ("cling", "cling"),
    ("note", "note"),
    ("cactus", "cactus"),
    ("flower", "flower"),
    ("curtain", "curtain"),
    ("penguin", "penguin"),
    ("soap", "soap"),
    ("ledger", "ledger"),
    ("shoe", "glove"),
    ("socks", "socks"),
    ("tree", "tree"),
    ("suitcase", "suitcase"),
    ("ramming", "ramming"),
    ("stomp", "stomp"),
    ("orbit", "orbit"),
    ("yawn", "yawn"),
    ("comet", "comet"),
    ("landmine", "landmine"),
    ("fish", "fish"),
    ("balloon", "balloon"),
    ("cue", "cue"),
    ("fuse", "fuse"),
    ("well", "well"),
    ("hook", "hook"),
    ("swap", "swap"),
    ("ghost", "ghost"),
    ("twin", "twin"),
    ("honey", "honey"),
    ("decoy", "decoy"),
    ("magnet", "magnet"),
    ("armor", "armor"),
    ("speed", "speed"),
    ("star", "star"),
    ("boomerang", "boomerang"),
    ("burst", "burst"),
    ("crate", "crate"),
    ("gum", "gum"),
    ("hourglass", "hourglass"),
    ("life", "life"),
    ("poison", "flask"),
    ("rage", "rage"),
    ("ruler", "ruler"),
    ("slam", "slam"),
    ("trophy", "trophy"),
    ("boot", "boot"),
    ("dash", "dash"),
    ("leech", "drop"),
    ("vampire", "drop"),
    ("fang", "drop"),
    ("blood", "drop"),
    ("regen", "plus"),
    ("medic", "plus"),
    ("heal", "plus"),
    ("heart", "heart"),
    ("health", "heart"),
    ("bounc", "bounce"),
    ("rubber", "bounce"),
    ("ricochet", "bounce"),
    ("scatter", "scatter"),
    ("shotgun", "scatter"),
    ("pellet", "scatter"),
    ("spread", "scatter"),
    ("moon", "moon"),
    ("gravity", "moon"),
    ("float", "feather"),
    ("feather", "feather"),
    ("wing", "feather"),
    ("glass", "glass"),
    ("shard", "glass"),
    ("cannon", "bomb"),
    ("bomb", "bomb"),
    ("explo", "bomb"),
    ("blast", "bomb"),
    ("grenade", "bomb"),
    ("mine", "bomb"),
    ("rocket", "rocket"),
    ("toxic", "flask"),
    ("venom", "flask"),
    ("skull", "skull"),
    ("death", "skull"),
    ("fire", "flame"),
    ("flame", "flame"),
    ("burn", "flame"),
    ("ember", "flame"),
    ("ice", "snow"),
    ("frost", "snow"),
    ("snow", "snow"),
    ("freez", "snow"),
    ("cold", "snow"),
    ("shield", "shield"),
    ("armor", "shield"),
    ("armour", "shield"),
    ("block", "shield"),
    ("turtle", "shield"),
    ("spring", "jump"),
    ("jump", "jump"),
    ("hop", "jump"),
    ("frog", "jump"),
    ("shoe", "boot"),
    ("speed", "speed"),
    ("fast", "speed"),
    ("wind", "speed"),
    ("magazine", "magazine"),
    ("ammo", "magazine"),
    ("clip", "magazine"),
    ("mag", "magazine"),
    ("reload", "reload"),
    ("recycle", "reload"),
    ("loop", "reload"),
    ("homing", "target"),
    ("target", "target"),
    ("seek", "target"),
    ("aim", "target"),
    ("crosshair", "target"),
    ("sniper", "target"),
    ("scope", "target"),
    ("split", "split"),
    ("fork", "split"),
    ("cluster", "split"),
    ("pierc", "pierce"),
    ("drill", "pierce"),
    ("needle", "pierce"),
    ("arrow", "pierce"),
    ("skewer", "pierce"),
    ("weight", "weight"),
    ("heavy", "weight"),
    ("anvil", "weight"),
    ("iron", "weight"),
    ("pulse", "pulse"),
    ("wave", "pulse"),
    ("ring", "pulse"),
    ("clock", "clock"),
    ("time", "clock"),
    ("slow", "clock"),
    ("cooldown", "clock"),
    ("eye", "eye"),
    ("bolt", "bolt"),
    ("lightning", "bolt"),
    ("electr", "bolt"),
    ("rapid", "bolt"),
    ("trigger", "bolt"),
    ("fist", "fist"),
    ("punch", "fist"),
    ("strong", "fist"),
    ("damage", "fist"),
    ("knock", "fist"),
    ("shrink", "shrink"),
    ("small", "shrink"),
    ("tiny", "shrink"),
    ("mini", "shrink"),
    ("grow", "grow"),
    ("big", "grow"),
    ("size", "grow"),
    ("large", "grow"),
    ("giant", "grow"),
    ("magnet", "magnet"),
    ("pull", "magnet"),
    ("ghost", "ghost"),
    ("phase", "ghost"),
    ("phoenix", "flame"),
    ("revive", "heart"),
    ("saw", "saw"),
    ("thorn", "spikes"),
    ("spike", "spikes"),
    ("recoil", "gun"),
    ("gun", "gun"),
    ("barrel", "gun"),
    ("bullet", "bullet"),
    ("shot", "bullet"),
    ("star", "star"),
    ("lucky", "star"),
];

/// Which glyph to draw for a card: the one made for it, or else one that suits its icon.
pub fn glyph_for(icon: &str, name: &str) -> &'static str {
    if let Some(&(_, glyph)) = art::CARDS.iter().find(|c| c.0 == name) {
        return glyph;
    }
    let find = |s: &str| {
        let s = s.to_lowercase();
        WORDS.iter().find(|(w, _)| s.contains(w)).map(|&(_, g)| g)
    };
    find(icon).or_else(|| find(name)).unwrap_or("star")
}

/// Which glyph tells what hurt somebody, and its colour.
pub fn damage_glyph(kind: DamageKind) -> (&'static str, u32) {
    match kind {
        DamageKind::Bullet => ("bullet", 0xffe08a),
        DamageKind::Explosion => ("bomb", 0xffa03a),
        DamageKind::Pulse => ("pulse", 0x7fd9ff),
        DamageKind::Poison => ("flask", 0x9be35b),
        DamageKind::Fire => ("flame", 0xff8a3a),
        DamageKind::Ram => ("ramming", 0xffc46b),
        DamageKind::Crush => ("weight", 0xc9bfe6),
        DamageKind::Lava => ("flame", 0xff5533),
        DamageKind::Saw => ("saw", 0xdfe6f5),
        DamageKind::Spikes => ("spikes", 0xdfe6f5),
        DamageKind::RingOut => ("ringout", 0x9fd8ff),
        DamageKind::SuddenDeath => ("skull", 0xff5a6e),
        DamageKind::Laser => ("bolt", 0xff4a66),
        DamageKind::Toll => ("cart", 0xff6b6b),
    }
}

/// From this size on, icons are printed in halftone and show their small parts.
const DETAILED: f32 = 30.0;

/// Draws a glyph that fits a circle of radius `s` around `c`, in one colour. `hole` is the
/// colour behind it, for the parts cut out.
pub fn glyph(pen: &mut Pen, name: &str, c: V2, s: f32, color: Color, hole: Color) {
    let art =
        art::ART.iter().find(|a| a.0 == name).or_else(|| art::ART.iter().find(|a| a.0 == "star"));
    let Some((_, art)) = art else { return };
    let mut b = Brush::zoomed(1.0);
    let xf = Xf::IDENTITY.shift(c).scale(s, s);
    let worn = if s < DETAILED { color } else { color.lerp(hole, 0.8) };
    b.stamp(&Stencil::of(art), &xf, s, |letter| match letter {
        b'h' => hole,
        b'x' => worn,
        _ => color,
    });
    pen.mesh(&b);
}

/// A five-pointed star.
pub fn star(pen: &mut Pen, c: V2, r: f32, color: Color) {
    let points: Vec<V2> = (0..10)
        .map(|i| {
            let k = if i % 2 == 0 { 1.0 } else { 0.48 };
            c + V2::from_angle(i as f32 / 10.0 * TAU - PI / 2.0) * r * k
        })
        .collect();
    pen.poly(&points, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_glyphs() {
        assert_eq!(glyph_for("heart", ""), "heart");
        assert_eq!(glyph_for("nonsense", "Explosive Rounds"), "bomb");
        assert_eq!(glyph_for("lifebuoy", ""), "life");
        assert_eq!(glyph_for("?", "?"), "star");
        let mut seen = std::collections::BTreeMap::new();
        for &icon in tumblefire_core::cards::ICONS {
            if let Some(other) = seen.insert(glyph_for(icon, ""), icon) {
                panic!("{icon} looks like {other}");
            }
        }
        for c in tumblefire_core::cards::CARDS {
            let drawn = glyph_for(c.icon, "");
            assert!(drawn != "star" || c.icon == "star", "no picture for {:?}", c.icon);
        }
    }

    #[test]
    fn every_card_has_its_own_picture() {
        let mut seen = std::collections::BTreeMap::new();
        for c in tumblefire_core::cards::CARDS {
            assert!(art::CARDS.iter().any(|a| a.0 == c.name), "no picture for {:?}", c.name);
            if let Some(other) = seen.insert(glyph_for(c.icon, c.name), c.name) {
                panic!("{} looks like {other}", c.name);
            }
        }
    }

    #[test]
    fn every_picture_can_be_cut() {
        let wrong: Vec<_> = (art::ART.iter())
            .filter_map(|(name, art)| Stencil::cut(art, None).err().map(|e| format!("{name}: {e}")))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let names = art::CARDS.iter().map(|c| c.1).chain(WORDS.iter().map(|w| w.1));
        for name in names {
            assert!(art::ART.iter().any(|a| a.0 == name), "no picture called {name}");
        }
    }
}
