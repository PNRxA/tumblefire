//! Procedural pictograms: one per card icon name, damage kind and interface symbol.

use super::kit::*;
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
    ("shoe", "shoe"),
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
    ("thorn", "saw"),
    ("spike", "saw"),
    ("recoil", "gun"),
    ("gun", "gun"),
    ("barrel", "gun"),
    ("bullet", "bullet"),
    ("shot", "bullet"),
    ("star", "star"),
    ("lucky", "star"),
];

/// Which glyph to draw for a card.
pub fn glyph_for(icon: &str, name: &str) -> &'static str {
    let find = |s: &str| {
        let s = s.to_lowercase();
        WORDS.iter().find(|(w, _)| s.contains(w)).map(|&(_, g)| g)
    };
    find(icon).or_else(|| find(name)).unwrap_or("star")
}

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
        DamageKind::Spikes => ("saw", 0xdfe6f5),
        DamageKind::RingOut => ("ringout", 0x9fd8ff),
        DamageKind::SuddenDeath => ("skull", 0xff5a6e),
        DamageKind::Laser => ("bolt", 0xff4a66),
        DamageKind::Toll => ("cart", 0xff6b6b),
    }
}

/// Draws a glyph that fits a circle of radius `s` around `c`, in one colour. `hole` is the
/// colour behind it, for the parts cut out.
pub fn glyph(pen: &mut Pen, name: &str, c: V2, s: f32, color: Color, hole: Color) {
    let p = |x: f32, y: f32| c + v2(x, y) * s;
    let around = |c: V2, r: V2, from: f32, to: f32, n: usize| -> Vec<V2> {
        (0..=n).map(|i| c + V2::from_angle(from + (to - from) * i as f32 / n as f32) * r).collect()
    };
    match name {
        "heart" => {
            for x in [-0.42, 0.42] {
                pen.circle(p(x, -0.28), s * 0.48, color);
            }
            pen.poly(&[p(-0.84, -0.06), p(0.0, -0.4), p(0.84, -0.06), p(0.0, 0.88)], color);
        }
        "plus" => {
            pen.round(Rect2::new(p(-0.27, -0.85), v2(0.54, 1.7) * s), s * 0.12, color);
            pen.round(Rect2::new(p(-0.85, -0.27), v2(1.7, 0.54) * s), s * 0.12, color);
        }
        "drop" => {
            pen.circle(p(0.0, 0.3), s * 0.56, color);
            pen.poly(&[p(-0.51, 0.06), p(0.0, -0.95), p(0.51, 0.06)], color);
            pen.arc(p(0.0, 0.3), s * 0.34, 0.4, 1.5, s * 0.12, hole);
        }
        "bounce" => {
            let path =
                [p(-0.95, -0.55), p(-0.45, 0.55), p(0.05, -0.3), p(0.42, 0.55), p(0.6, 0.05)];
            pen.path(&path, s * 0.15, color);
            pen.circle(p(0.72, -0.35), s * 0.3, color);
            pen.line(p(-0.95, 0.85), p(0.95, 0.85), s * 0.14, color);
        }
        "scatter" => {
            for i in 0..5 {
                let a = (i as f32 - 2.0) * 0.32;
                let d = V2::from_angle(a);
                let from = p(-0.85, 0.0);
                pen.line(from + d * s * 0.45, from + d * s * 1.2, s * 0.1, color);
                pen.circle(from + d * s * 1.55, s * 0.17, color);
            }
        }
        "moon" => {
            pen.circle(p(-0.05, 0.0), s * 0.86, color);
            pen.circle(p(0.36, -0.2), s * 0.7, hole);
            star(pen, p(0.5, -0.3), s * 0.28, color);
        }
        "feather" => {
            let a = [
                p(-0.7, 0.8),
                p(-0.62, 0.0),
                p(0.0, -0.75),
                p(0.9, -0.9),
                p(0.72, 0.0),
                p(0.1, 0.55),
            ];
            pen.poly(&a, color);
            pen.line(p(-0.95, 0.98), p(0.5, -0.5), s * 0.1, hole);
            pen.line(p(-0.05, 0.05), p(0.4, 0.1), s * 0.08, hole);
            pen.line(p(-0.3, 0.32), p(0.1, 0.4), s * 0.08, hole);
        }
        "glass" => {
            let gem = [p(-0.5, -0.7), p(0.5, -0.7), p(0.95, -0.15), p(0.0, 0.95), p(-0.95, -0.15)];
            pen.poly(&gem, color);
            pen.path(
                &[p(-0.9, -0.15), p(-0.3, -0.15), p(0.0, 0.85), p(0.3, -0.15), p(0.9, -0.15)],
                s * 0.08,
                hole,
            );
            pen.path(
                &[p(-0.3, -0.15), p(0.0, -0.65), p(0.3, -0.15), p(-0.3, -0.15)],
                s * 0.08,
                hole,
            );
        }
        "bomb" => {
            pen.circle(p(-0.12, 0.22), s * 0.68, color);
            pen.line(p(0.28, -0.3), p(0.48, -0.55), s * 0.34, color);
            pen.arc(p(0.72, -0.5), s * 0.25, PI * 0.95, PI * 1.7, s * 0.1, color);
            star(pen, p(0.86, -0.72), s * 0.26, color);
            pen.arc(p(-0.12, 0.22), s * 0.44, PI * 1.05, PI * 1.45, s * 0.13, hole);
        }
        "rocket" => pen.at(c, 0.75, V2::ONE, |pen| {
            let p = |x: f32, y: f32| v2(x, y) * s;
            let body = [p(0.0, -1.0), p(0.32, -0.5), p(0.32, 0.45), p(-0.32, 0.45), p(-0.32, -0.5)];
            pen.poly(&body, color);
            pen.poly(&[p(0.32, 0.0), p(0.68, 0.55), p(0.32, 0.5)], color);
            pen.poly(&[p(-0.32, 0.0), p(-0.68, 0.55), p(-0.32, 0.5)], color);
            pen.poly(&[p(-0.18, 0.55), p(0.18, 0.55), p(0.0, 1.0)], color);
            pen.circle(p(0.0, -0.3), s * 0.15, hole);
        }),
        "skull" => {
            pen.circle(p(0.0, -0.18), s * 0.76, color);
            pen.round(Rect2::new(p(-0.4, 0.3), v2(0.8, 0.6) * s), s * 0.14, color);
            for x in [-0.3, 0.3] {
                pen.circle(p(x, -0.12), s * 0.21, hole);
            }
            pen.poly(&[p(0.0, 0.12), p(0.12, 0.34), p(-0.12, 0.34)], hole);
            for x in [-0.14, 0.14] {
                pen.line(p(x, 0.62), p(x, 0.9), s * 0.08, hole);
            }
        }
        "flame" => {
            let f = [
                p(0.05, -1.0),
                p(0.32, -0.52),
                p(0.45, -0.3),
                p(0.58, -0.55),
                p(0.78, 0.05),
                p(0.72, 0.5),
                p(0.4, 0.86),
                p(0.0, 0.95),
                p(-0.42, 0.85),
                p(-0.72, 0.5),
                p(-0.75, 0.05),
                p(-0.5, -0.35),
                p(-0.15, -0.55),
            ];
            pen.poly(&f, color);
            let inner = [
                p(0.03, 0.0),
                p(0.3, 0.38),
                p(0.25, 0.68),
                p(0.0, 0.8),
                p(-0.27, 0.68),
                p(-0.28, 0.4),
            ];
            pen.poly(&inner, hole);
        }
        "snow" => {
            for i in 0..3 {
                let d = V2::from_angle(i as f32 * PI / 3.0 + PI / 2.0);
                pen.line(c - d * s * 0.9, c + d * s * 0.9, s * 0.13, color);
                for e in [-1.0, 1.0] {
                    let tip = c + d * s * 0.58 * e;
                    for a in [-0.8, 0.8] {
                        pen.line(tip, tip + d.rotated(a) * s * 0.3 * e, s * 0.11, color);
                    }
                }
            }
        }
        "shield" => {
            let half = |k: f32, dx: f32| {
                [
                    p(dx, -0.92 * k),
                    p(0.78 * k + dx, -0.62 * k),
                    p(0.7 * k + dx, 0.2 * k),
                    p(0.4 * k + dx, 0.65 * k),
                    p(dx, 0.95 * k),
                    p(-0.4 * k + dx, 0.65 * k),
                    p(-0.7 * k + dx, 0.2 * k),
                    p(-0.78 * k + dx, -0.62 * k),
                ]
            };
            pen.poly(&half(1.0, 0.0), color);
            pen.poly(
                &[p(0.0, -0.65), p(0.5, -0.44), p(0.45, 0.14), p(0.25, 0.44), p(0.0, 0.64)],
                hole,
            );
        }
        "jump" => {
            for (y, k) in [(-0.25, 1.0), (0.3, 0.8)] {
                let a = [p(-0.7 * k, y + 0.12), p(0.0, y - 0.55 * k), p(0.7 * k, y + 0.12)];
                pen.path(&a, s * 0.24, color);
            }
            pen.line(p(-0.6, 0.86), p(0.6, 0.86), s * 0.16, color);
        }
        "speed" => {
            for (y, x) in [(-0.5, -0.45), (0.0, -0.95), (0.5, -0.45)] {
                pen.line(p(x, y), p(0.05, y), s * 0.15, color);
            }
            pen.path(&[p(0.25, -0.7), p(0.88, 0.0), p(0.25, 0.7)], s * 0.26, color);
        }
        "magazine" => {
            for (i, x) in [-0.6, 0.0, 0.6].into_iter().enumerate() {
                let y = [0.1, -0.1, 0.1][i];
                bullet(pen, p(x, y), s * 0.62, color, hole);
            }
        }
        "bullet" => pen.at(c, 0.6, V2::ONE, |pen| bullet(pen, V2::ZERO, s * 0.95, color, hole)),
        "reload" => {
            for o in [0.0, PI] {
                pen.arc(c, s * 0.68, o + 0.35, o + PI - 0.3, s * 0.2, color);
                let tip = o + PI - 0.05;
                let (d, t) = (V2::from_angle(tip), V2::from_angle(tip + PI / 2.0));
                let b = c + d * s * 0.68;
                pen.poly(
                    &[
                        b + d * s * 0.36 - t * s * 0.2,
                        b - d * s * 0.36 - t * s * 0.2,
                        b + t * s * 0.35,
                    ],
                    color,
                );
            }
        }
        "target" => {
            pen.ring(c, s * 0.62, s * 0.17, color);
            pen.circle(c, s * 0.2, color);
            for i in 0..4 {
                let d = V2::from_angle(i as f32 * PI / 2.0);
                pen.line(c + d * s * 0.5, c + d * s * 0.95, s * 0.16, color);
            }
        }
        "split" => {
            pen.line(p(-0.9, 0.0), p(-0.2, 0.0), s * 0.18, color);
            for y in [-0.6, 0.0, 0.6] {
                pen.line(p(-0.2, 0.0), p(0.45, y), s * 0.14, color);
                pen.circle(p(0.68, y), s * 0.22, color);
            }
        }
        "pierce" => {
            pen.line(p(-0.95, 0.0), p(0.4, 0.0), s * 0.2, color);
            pen.poly(&[p(0.35, -0.42), p(0.98, 0.0), p(0.35, 0.42)], color);
            pen.line(p(-0.15, -0.85), p(-0.15, -0.3), s * 0.18, color);
            pen.line(p(-0.15, 0.3), p(-0.15, 0.85), s * 0.18, color);
        }
        "weight" => {
            pen.ring(p(0.0, -0.58), s * 0.26, s * 0.16, color);
            pen.poly(&[p(-0.5, -0.32), p(0.5, -0.32), p(0.88, 0.85), p(-0.88, 0.85)], color);
            pen.line(p(-0.3, 0.42), p(0.3, 0.42), s * 0.14, hole);
        }
        "pulse" => {
            pen.circle(c, s * 0.24, color);
            pen.ring(c, s * 0.52, s * 0.14, color);
            pen.ring(c, s * 0.86, s * 0.1, color);
        }
        "clock" => {
            pen.circle(c, s * 0.88, color);
            pen.circle(c, s * 0.66, hole);
            pen.path(&[p(0.0, -0.45), p(0.0, 0.05), p(0.3, 0.22)], s * 0.16, color);
        }
        "eye" => {
            let mut lens = around(p(0.0, 0.62), v2(1.12, 1.12) * s, PI * 1.19, PI * 1.81, 12);
            lens.extend(around(p(0.0, -0.62), v2(1.12, 1.12) * s, PI * 0.19, PI * 0.81, 12));
            pen.poly(&lens, color);
            pen.circle(c, s * 0.34, hole);
            pen.circle(c, s * 0.16, color);
        }
        "bolt" => {
            let b = [
                p(0.25, -1.0),
                p(-0.6, 0.15),
                p(-0.08, 0.15),
                p(-0.3, 1.0),
                p(0.62, -0.25),
                p(0.08, -0.25),
            ];
            pen.poly(&b, color);
        }
        "fist" => {
            for i in 0..4 {
                let r = Rect2::new(p(-0.78 + i as f32 * 0.39, -0.62), v2(0.36, 0.8) * s);
                pen.round(r, s * 0.15, color);
            }
            pen.round(Rect2::new(p(-0.78, 0.0), v2(1.53, 0.7) * s), s * 0.24, color);
            pen.line(p(-0.5, 0.06), p(0.3, 0.06), s * 0.1, hole);
        }
        "shrink" | "grow" => {
            pen.circle(c, s * if name == "grow" { 0.42 } else { 0.24 }, color);
            for i in 0..4 {
                let d = V2::from_angle(PI / 4.0 + i as f32 * PI / 2.0);
                let (tip, tail) = if name == "grow" { (1.1, 0.66) } else { (0.45, 1.05) };
                let t = d.rotated(PI / 2.0);
                let back = (tail - tip) * 0.6;
                let (a, b) = (c + d * s * tip, c + d * s * (tip + back));
                pen.poly(&[a, b + t * s * 0.26, b - t * s * 0.26], color);
                pen.line(b, c + d * s * tail, s * 0.14, color);
            }
        }
        "socks" => {
            for (x, y) in [(-0.38, 0.12), (0.3, -0.12)] {
                let sock = [
                    p(x - 0.28, y - 0.78),
                    p(x + 0.16, y - 0.78),
                    p(x + 0.16, y + 0.12),
                    p(x + 0.5, y + 0.36),
                    p(x + 0.46, y + 0.7),
                    p(x - 0.2, y + 0.7),
                    p(x - 0.3, y + 0.4),
                ];
                pen.poly(&sock, color);
                pen.line(p(x - 0.26, y - 0.5), p(x + 0.14, y - 0.5), s * 0.09, hole);
            }
        }
        "tree" => {
            pen.poly(&[p(-0.16, 0.1), p(0.16, 0.1), p(0.34, 0.75), p(-0.34, 0.75)], color);
            for (x, y, r) in [(-0.4, -0.2, 0.42), (0.4, -0.2, 0.42), (0.0, -0.52, 0.46)] {
                pen.circle(p(x, y), s * r, color);
            }
            for x in [-0.7, -0.25, 0.25, 0.7] {
                pen.line(p(x * 0.35, 0.62), p(x, 0.92), s * 0.12, color);
            }
        }
        "suitcase" => {
            pen.path(
                &[p(-0.28, -0.4), p(-0.28, -0.75), p(0.28, -0.75), p(0.28, -0.4)],
                s * 0.14,
                color,
            );
            pen.round(Rect2::new(p(-0.92, -0.45), v2(1.84, 1.25) * s), s * 0.2, color);
            for x in [-0.55, 0.55] {
                pen.line(p(x, -0.42), p(x, 0.77), s * 0.1, hole);
            }
            pen.circle(p(0.0, 0.18), s * 0.2, hole);
        }
        "ramming" => {
            pen.poly(&[p(-0.42, -0.35), p(0.42, -0.35), p(0.26, 0.8), p(-0.26, 0.8)], color);
            for x in [-1.0, 1.0] {
                let (from, to) = if x > 0.0 { (-2.4, 1.6) } else { (PI - 1.6, PI + 2.4) };
                pen.arc(p(x * 0.55, -0.2), s * 0.34, from, to, s * 0.2, color);
                pen.circle(p(x * 0.17, 0.02), s * 0.09, hole);
            }
            pen.circle(p(0.0, 0.6), s * 0.1, hole);
        }
        "stomp" => {
            let sole = [
                p(-0.55, -0.9),
                p(0.05, -0.9),
                p(0.08, -0.25),
                p(0.75, -0.05),
                p(0.75, 0.2),
                p(-0.55, 0.2),
            ];
            pen.poly(&sole, color);
            pen.poly(&around(p(0.05, 0.78), v2(0.6, 0.3) * s, PI, TAU, 12), color);
            for x in [-1.0, 1.0] {
                pen.line(p(0.05 + x * 0.72, 0.5), p(0.05 + x * 0.95, 0.28), s * 0.11, color);
            }
        }
        "orbit" => {
            pen.circle(c, s * 0.4, color);
            pen.arc(c, s * 0.8, -0.35, PI * 1.55, s * 0.09, color);
            pen.circle(c + V2::from_angle(-0.75) * s * 0.8, s * 0.24, color);
        }
        "yawn" => {
            pen.circle(c, s * 0.88, color);
            pen.poly(&around(p(0.0, 0.3), v2(0.3, 0.42) * s, 0.0, TAU, 18), hole);
            for x in [-0.38, 0.38] {
                pen.arc(p(x, -0.42), s * 0.2, 0.2, PI - 0.2, s * 0.11, hole);
            }
        }
        "comet" => {
            pen.circle(p(0.45, 0.4), s * 0.46, color);
            for (x, y, w) in [(-0.9, -0.55, 0.16), (-0.6, -0.9, 0.16), (-0.85, -0.85, 0.22)] {
                pen.line(p(x, y), p(0.38, 0.34), s * w, color);
            }
            pen.circle(p(0.58, 0.52), s * 0.16, hole);
        }
        "landmine" => {
            pen.poly(&around(p(0.0, 0.45), v2(0.72, 0.72) * s, PI, TAU, 14), color);
            pen.line(p(-0.9, 0.62), p(0.9, 0.62), s * 0.22, color);
            pen.line(p(0.0, -0.3), p(0.0, -0.5), s * 0.16, color);
            pen.circle(p(0.0, -0.62), s * 0.17, color);
            pen.arc(p(0.0, 0.45), s * 0.45, PI * 1.12, PI * 1.45, s * 0.11, hole);
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.4, -0.68), p(x * 0.68, -0.86), s * 0.1, color);
            }
        }
        "fish" => {
            pen.poly(&around(p(0.14, 0.0), v2(0.76, 0.5) * s, 0.0, TAU, 22), color);
            pen.poly(&[p(-0.45, 0.0), p(-1.0, -0.5), p(-0.85, 0.0), p(-1.0, 0.5)], color);
            pen.circle(p(0.5, -0.12), s * 0.11, hole);
            pen.arc(p(0.02, 0.0), s * 0.32, -0.9, 0.9, s * 0.09, hole);
        }
        "balloon" => {
            pen.poly(&around(p(0.0, -0.28), v2(0.58, 0.68) * s, 0.0, TAU, 22), color);
            pen.poly(&[p(0.0, 0.34), p(0.16, 0.56), p(-0.16, 0.56)], color);
            pen.path(&[p(0.0, 0.5), p(0.14, 0.68), p(-0.1, 0.82), p(0.04, 1.0)], s * 0.08, color);
            pen.arc(p(0.0, -0.28), s * 0.36, PI * 1.05, PI * 1.45, s * 0.12, hole);
        }
        "cue" => {
            pen.line(p(-0.95, 0.9), p(0.05, -0.1), s * 0.2, color);
            pen.circle(p(0.42, -0.46), s * 0.46, color);
            pen.circle(p(0.42, -0.46), s * 0.24, hole);
            pen.circle(p(0.42, -0.46), s * 0.11, color);
        }
        "fuse" => {
            pen.path(
                &[p(-0.85, 0.8), p(-0.3, 0.62), p(-0.45, 0.1), p(0.12, 0.0), p(0.3, -0.38)],
                s * 0.2,
                color,
            );
            for i in 0..8 {
                let d = V2::from_angle(i as f32 * TAU / 8.0);
                let long = if i % 2 == 0 { 0.52 } else { 0.36 };
                pen.line(p(0.42, -0.5), p(0.42, -0.5) + d * s * long, s * 0.1, color);
            }
        }
        "well" => {
            for (r, from) in [(0.88, 0.0), (0.6, 1.4), (0.34, 2.8)] {
                pen.arc(c, s * r, from, from + 4.6, s * 0.14, color);
            }
            pen.circle(c, s * 0.15, color);
        }
        "hook" => {
            // a frog, mouth open
            pen.poly(&around(p(-0.35, 0.3), v2(0.6, 0.5) * s, 0.0, TAU, 20), color);
            pen.circle(p(-0.5, -0.2), s * 0.26, color);
            pen.circle(p(-0.5, -0.2), s * 0.11, hole);
            pen.path(&[p(0.05, 0.25), p(0.5, 0.1), p(0.82, -0.45)], s * 0.14, color);
            pen.circle(p(0.84, -0.52), s * 0.2, color);
            pen.line(p(-0.3, 0.38), p(0.15, 0.28), s * 0.09, hole);
        }
        "swap" => {
            for (y, x) in [(-0.38, 1.0), (0.38, -1.0)] {
                pen.line(p(-0.8 * x, y), p(0.35 * x, y), s * 0.22, color);
                pen.poly(&[p(0.25 * x, y - 0.38), p(0.95 * x, y), p(0.25 * x, y + 0.38)], color);
            }
        }
        "twin" => {
            pen.ring(p(-0.32, 0.18), s * 0.52, s * 0.14, color);
            pen.circle(p(0.32, -0.18), s * 0.62, hole);
            pen.ring(p(0.32, -0.18), s * 0.52, s * 0.14, color);
            pen.circle(p(0.32, -0.18), s * 0.2, color);
        }
        "honey" => {
            pen.round(Rect2::new(p(-0.72, -0.5), v2(1.44, 1.4) * s), s * 0.36, color);
            pen.round(Rect2::new(p(-0.62, -0.88), v2(1.24, 0.3) * s), s * 0.1, color);
            pen.line(p(-0.6, -0.12), p(0.6, -0.12), s * 0.12, hole);
            for (x, y) in [(-0.35, 0.3), (0.05, 0.12), (0.4, 0.42)] {
                pen.line(p(x, -0.12), p(x, y), s * 0.17, hole);
            }
        }
        "decoy" => {
            pen.circle(p(0.0, -0.22), s * 0.66, color);
            for x in [-0.24, 0.24] {
                for e in [-1.0, 1.0] {
                    pen.line(
                        p(x - 0.12, -0.3 - 0.12 * e),
                        p(x + 0.12, -0.3 + 0.12 * e),
                        s * 0.09,
                        hole,
                    );
                }
            }
            pen.line(p(0.0, 0.4), p(0.0, 0.8), s * 0.16, color);
            pen.line(p(-0.6, 0.86), p(0.6, 0.86), s * 0.18, color);
        }
        "magnet" => {
            pen.arc(p(0.0, 0.08), s * 0.6, 0.0, PI, s * 0.38, color);
            for x in [-0.6, 0.6] {
                pen.fill(Rect2::new(p(x - 0.19, -0.42), v2(0.38, 0.52) * s), color);
                pen.fill(Rect2::new(p(x - 0.19, -0.8), v2(0.38, 0.26) * s), color);
            }
        }
        "ghost" => {
            pen.circle(p(0.0, -0.25), s * 0.68, color);
            let sheet = [
                p(-0.68, -0.25),
                p(0.68, -0.25),
                p(0.68, 0.9),
                p(0.36, 0.62),
                p(0.0, 0.92),
                p(-0.36, 0.62),
                p(-0.68, 0.9),
            ];
            pen.poly(&sheet, color);
            for x in [-0.25, 0.25] {
                pen.circle(p(x, -0.25), s * 0.15, hole);
            }
        }
        "saw" => {
            let teeth: Vec<V2> = (0..20)
                .map(|i| {
                    let r = if i % 2 == 0 { 0.95 } else { 0.66 };
                    c + V2::from_angle(i as f32 / 20.0 * TAU) * s * r
                })
                .collect();
            pen.poly(&teeth, color);
            pen.circle(c, s * 0.24, hole);
        }
        "gun" => {
            pen.round(Rect2::new(p(-0.9, -0.5), v2(1.8, 0.52) * s), s * 0.12, color);
            pen.poly(&[p(-0.75, 0.0), p(-0.2, 0.0), p(-0.35, 0.8), p(-0.85, 0.8)], color);
            pen.arc(p(0.02, 0.05), s * 0.25, 0.0, PI * 0.7, s * 0.11, color);
        }
        "ringout" => {
            pen.path(
                &[p(-0.1, -0.85), p(-0.85, -0.85), p(-0.85, 0.85), p(-0.1, 0.85)],
                s * 0.17,
                color,
            );
            pen.line(p(-0.4, 0.0), p(0.5, 0.0), s * 0.2, color);
            pen.poly(&[p(0.35, -0.42), p(0.95, 0.0), p(0.35, 0.42)], color);
        }
        "boomerang" => pen.at(c, (time() * 2.0).sin() * 0.3, V2::ONE, |pen| {
            pen.path(
                &[v2(-0.8, 0.6) * s, v2(-0.05, -0.6) * s, v2(0.82, 0.45) * s],
                s * 0.36,
                color,
            );
            pen.line(v2(-0.2, -0.35) * s, v2(0.1, -0.35) * s, s * 0.09, hole);
        }),
        // sheet of bubble wrap
        "armor" => {
            pen.round(Rect2::new(p(-0.88, -0.88), v2(1.76, 1.76) * s), s * 0.22, color);
            for i in 0..9 {
                let at = p((i % 3) as f32 * 0.54 - 0.54, (i / 3) as f32 * 0.54 - 0.54);
                pen.circle(at, s * 0.2, hole);
                pen.circle(at - v2(0.05, 0.06) * s, s * 0.08, color);
            }
        }
        "burst" => {
            for (i, x) in [-0.7, 0.0, 0.7].into_iter().enumerate() {
                let y = 0.35 - 0.35 * i as f32;
                pen.circle(p(x + 0.14, y), s * 0.2, color);
                pen.line(p(x - 0.32, y), p(x, y), s * 0.13, color);
            }
        }
        "crate" => {
            pen.round(Rect2::new(p(-0.78, -0.78), v2(1.56, 1.56) * s), s * 0.14, color);
            let inner = Rect2::new(p(-0.55, -0.55), v2(1.1, 1.1) * s);
            pen.round(inner, s * 0.05, hole);
            pen.line(p(-0.52, -0.52), p(0.52, 0.52), s * 0.2, color);
            pen.line(p(-0.52, 0.52), p(0.52, -0.52), s * 0.2, color);
        }
        "gum" => {
            pen.circle(p(-0.1, 0.1), s * 0.62, color);
            for (x, y, r) in
                [(-0.72, 0.55, 0.26), (0.45, 0.68, 0.24), (0.55, -0.35, 0.28), (-0.6, -0.55, 0.22)]
            {
                pen.line(p(-0.1, 0.1), p(x, y), s * 0.24, color);
                pen.circle(p(x, y), s * r, color);
            }
            pen.arc(p(-0.1, 0.1), s * 0.38, PI, PI * 1.5, s * 0.12, hole);
        }
        "hourglass" => {
            pen.poly(&[p(-0.6, -0.8), p(0.6, -0.8), p(0.0, 0.05)], color);
            pen.poly(&[p(-0.6, 0.8), p(0.0, -0.05), p(0.6, 0.8)], color);
            for y in [-0.84, 0.84] {
                pen.line(p(-0.68, y), p(0.68, y), s * 0.18, color);
            }
            pen.poly(&[p(-0.3, 0.68), p(0.0, 0.32), p(0.3, 0.68)], hole);
        }
        "life" => {
            glyph(pen, "heart", c, s, color, hole);
            pen.line(p(-0.3, 0.0), p(0.3, 0.0), s * 0.17, hole);
            pen.line(p(0.0, -0.3), p(0.0, 0.3), s * 0.17, hole);
        }
        "flask" => {
            pen.circle(p(0.0, 0.28), s * 0.62, color);
            pen.fill(Rect2::new(p(-0.24, -0.8), v2(0.48, 0.7) * s), color);
            pen.line(p(-0.36, -0.82), p(0.36, -0.82), s * 0.18, color);
            pen.circle(p(-0.2, 0.3), s * 0.17, hole);
            pen.circle(p(0.18, 0.12), s * 0.11, hole);
            pen.circle(p(0.16, 0.52), s * 0.13, hole);
        }
        "rage" => {
            pen.circle(c, s * 0.86, color);
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.55, -0.38), p(x * 0.14, -0.12), s * 0.15, hole);
                pen.circle(p(x * 0.32, 0.06), s * 0.13, hole);
            }
            pen.arc(p(0.0, 0.72), s * 0.34, PI * 1.15, PI * 1.85, s * 0.13, hole);
        }
        "ruler" => pen.at(c, -0.7, V2::ONE, |pen| {
            pen.round(Rect2::new(v2(-1.0, -0.36) * s, v2(2.0, 0.72) * s), s * 0.1, color);
            for i in 0..6 {
                let x = -0.75 + i as f32 * 0.3;
                let y = if i % 2 == 0 { 0.1 } else { -0.08 };
                pen.line(v2(x, -0.36) * s, v2(x, y) * s, s * 0.08, hole);
            }
        }),
        "slam" => {
            pen.line(p(0.0, -0.9), p(0.0, -0.1), s * 0.28, color);
            pen.poly(&[p(-0.55, -0.12), p(0.55, -0.12), p(0.0, 0.5)], color);
            pen.line(p(-0.8, 0.76), p(0.8, 0.76), s * 0.17, color);
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.62, 0.42), p(x * 0.92, 0.12), s * 0.13, color);
            }
        }
        "trophy" => {
            for x in [-0.52, 0.52] {
                pen.ring(p(x, -0.5), s * 0.28, s * 0.13, color);
            }
            pen.fill(Rect2::new(p(-0.48, -0.88), v2(0.96, 0.6) * s), color);
            let bowl = around(p(0.0, -0.3), v2(0.48, 0.55) * s, 0.0, PI, 14);
            pen.poly(&bowl, color);
            pen.line(p(0.0, 0.1), p(0.0, 0.6), s * 0.22, color);
            pen.line(p(-0.4, 0.78), p(0.4, 0.78), s * 0.24, color);
        }
        "boot" => {
            let boot = [
                p(-0.6, -0.85),
                p(0.12, -0.85),
                p(0.14, -0.05),
                p(0.72, 0.18),
                p(0.85, 0.6),
                p(-0.6, 0.6),
            ];
            pen.poly(&boot, color);
            pen.line(p(-0.52, 0.76), p(0.78, 0.76), s * 0.2, color);
            pen.line(p(-0.55, -0.55), p(0.05, -0.55), s * 0.1, hole);
        }
        "dash" => {
            for (x, k) in [(-0.75, 0.6), (-0.15, 0.8), (0.45, 1.0)] {
                pen.path(
                    &[p(x - 0.1, -0.6 * k), p(x + 0.4 * k, 0.0), p(x - 0.1, 0.6 * k)],
                    s * 0.2,
                    color,
                );
            }
        }
        "hug" => {
            for x in [-0.4, 0.4] {
                pen.circle(p(x, -0.5), s * 0.34, color);
                pen.poly(&around(p(x, 0.75), v2(0.46, 0.85) * s, PI, TAU, 14), color);
            }
            pen.line(p(-0.7, 0.3), p(0.55, 0.12), s * 0.13, hole);
            pen.line(p(0.7, 0.55), p(-0.5, 0.45), s * 0.13, hole);
        }
        "umbrella" => {
            pen.poly(&around(p(0.0, 0.1), v2(0.95, 0.95) * s, PI, TAU, 18), color);
            for x in [-0.63, 0.0, 0.63] {
                pen.circle(p(x, 0.12), s * 0.3, hole);
            }
            pen.line(p(0.0, 0.0), p(0.0, 0.7), s * 0.13, color);
            pen.arc(p(-0.18, 0.7), s * 0.18, 0.0, PI, s * 0.13, color);
        }
        "rope" => {
            pen.ring(p(-0.45, 0.35), s * 0.42, s * 0.2, color);
            pen.path(&[p(-0.15, 0.05), p(0.3, -0.1), p(0.5, -0.6), p(0.95, -0.9)], s * 0.18, color);
            for i in 0..4 {
                let a = i as f32 * PI / 2.0 + 0.6;
                let d = V2::from_angle(a) * s;
                pen.line(p(-0.45, 0.35) + d * 0.33, p(-0.45, 0.35) + d * 0.53, s * 0.07, hole);
            }
        }
        "campfire" => {
            let f = [
                p(0.0, -0.95),
                p(0.3, -0.4),
                p(0.5, -0.5),
                p(0.55, 0.1),
                p(0.3, 0.45),
                p(-0.3, 0.45),
                p(-0.55, 0.1),
                p(-0.4, -0.35),
                p(-0.2, -0.45),
            ];
            pen.poly(&f, color);
            pen.poly(&[p(0.0, -0.2), p(0.22, 0.2), p(0.0, 0.4), p(-0.22, 0.2)], hole);
            pen.line(p(-0.8, 0.5), p(0.8, 0.9), s * 0.2, color);
            pen.line(p(0.8, 0.5), p(-0.8, 0.9), s * 0.2, color);
        }
        "envelope" => {
            pen.round(Rect2::new(p(-0.95, -0.62), v2(1.9, 1.3) * s), s * 0.14, color);
            pen.path(&[p(-0.85, -0.5), p(0.0, 0.18), p(0.85, -0.5)], s * 0.11, hole);
            pen.line(p(0.0, 0.3), p(0.0, 0.6), s * 0.1, hole);
        }
        "plane" => {
            pen.poly(&[p(-0.95, -0.1), p(0.95, -0.85), p(-0.2, 0.25)], color);
            pen.poly(&[p(0.95, -0.85), p(0.35, 0.85), p(-0.05, 0.3)], color);
            pen.poly(&[p(-0.35, 0.25), p(-0.1, 0.4), p(-0.35, 0.85)], color);
        }
        "couch" => {
            pen.round(Rect2::new(p(-0.68, -0.6), v2(1.36, 0.8) * s), s * 0.2, color);
            for x in [-0.98, 0.58] {
                pen.round(Rect2::new(p(x, -0.15), v2(0.4, 0.8) * s), s * 0.16, color);
            }
            pen.fill(Rect2::new(p(-0.6, 0.2), v2(1.2, 0.42) * s), color);
            pen.line(p(-0.52, 0.14), p(0.52, 0.14), s * 0.09, hole);
            pen.line(p(0.0, -0.5), p(0.0, 0.08), s * 0.07, hole);
            for x in [-0.7, 0.7] {
                pen.line(p(x, 0.6), p(x, 0.84), s * 0.15, color);
            }
        }
        "mullet" => {
            pen.circle(p(0.15, -0.02), s * 0.62, color);
            pen.poly(
                &[p(-0.5, -0.55), p(0.1, -0.5), p(-0.2, 0.5), p(-0.95, 0.95), p(-0.8, 0.1)],
                color,
            );
            pen.poly(&around(p(0.05, -0.3), v2(0.8, 0.62) * s, PI, TAU, 14), color);
            pen.line(p(-0.12, -0.22), p(0.72, -0.22), s * 0.09, hole);
            pen.circle(p(0.42, 0.02), s * 0.1, hole);
            pen.line(p(-0.2, -0.1), p(-0.3, 0.5), s * 0.08, hole);
        }
        "bee" => {
            pen.poly(&around(p(0.0, 0.25), v2(0.75, 0.5) * s, 0.0, TAU, 20), color);
            for x in [-0.25, 0.1] {
                pen.line(p(x, -0.12), p(x, 0.62), s * 0.14, hole);
            }
            for (x, a) in [(-0.2, -0.3), (0.2, 0.3)] {
                pen.at(p(x, -0.45), a, V2::ONE, |pen| {
                    pen.circle(V2::ZERO, s * 0.32, color);
                });
            }
            pen.circle(p(0.48, 0.15), s * 0.08, hole);
        }
        "cow" => {
            pen.poly(&around(p(0.0, 0.0), v2(0.55, 0.72) * s, 0.0, TAU, 20), color);
            pen.poly(&around(p(0.0, 0.52), v2(0.62, 0.38) * s, 0.0, TAU, 18), color);
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.45, -0.35), p(x * 0.9, -0.2), s * 0.26, color);
                pen.path(
                    &[p(x * 0.3, -0.6), p(x * 0.6, -0.72), p(x * 0.62, -0.95)],
                    s * 0.13,
                    color,
                );
                pen.circle(p(x * 0.24, -0.15), s * 0.1, hole);
                pen.circle(p(x * 0.22, 0.5), s * 0.09, hole);
            }
        }
        "butter" => {
            pen.poly(&[p(-0.9, 0.0), p(-0.45, -0.5), p(0.85, -0.5), p(0.5, 0.0)], color);
            pen.fill(Rect2::new(p(-0.9, 0.08), v2(1.38, 0.5) * s), color);
            pen.poly(&[p(0.56, 0.02), p(0.92, -0.42), p(0.92, 0.1), p(0.56, 0.58)], color);
            pen.line(p(-0.95, 0.8), p(0.95, 0.8), s * 0.14, color);
            pen.line(p(-0.4, 0.12), p(-0.4, 0.56), s * 0.07, hole);
            pen.line(p(0.05, 0.12), p(0.05, 0.56), s * 0.07, hole);
        }
        "pocket" => {
            let bag = [p(-0.75, -0.6), p(0.75, -0.6), p(0.75, 0.4), p(0.0, 0.95), p(-0.75, 0.4)];
            pen.poly(&bag, color);
            pen.line(p(-0.72, -0.3), p(0.72, -0.3), s * 0.1, hole);
            pen.path(
                &[p(-0.52, -0.1), p(-0.52, 0.3), p(0.0, 0.66), p(0.52, 0.3), p(0.52, -0.1)],
                s * 0.07,
                hole,
            );
            bullet(pen, p(0.0, -0.72), s * 0.42, color, hole);
        }
        "wreck" => {
            pen.line(p(0.7, -1.0), p(-0.15, -0.1), s * 0.12, color);
            pen.circle(p(-0.3, 0.12), s * 0.5, color);
            pen.arc(p(-0.3, 0.12), s * 0.32, PI, PI * 1.5, s * 0.1, hole);
            for (x, y) in [(0.45, 0.25), (0.78, 0.62), (0.3, 0.72)] {
                pen.at(p(x, y), x * 2.0, V2::ONE, |pen| {
                    pen.fill(Rect2::new(v2(-0.16, -0.12) * s, v2(0.32, 0.24) * s), color);
                });
            }
        }
        "mask" => {
            let shell = [
                p(-0.7, -0.75),
                p(0.0, -0.95),
                p(0.7, -0.75),
                p(0.78, 0.2),
                p(0.4, 0.85),
                p(-0.4, 0.85),
                p(-0.78, 0.2),
            ];
            pen.poly(&shell, color);
            pen.round(Rect2::new(p(-0.52, -0.42), v2(1.04, 0.46) * s), s * 0.08, hole);
            pen.line(p(-0.3, -0.12), p(-0.05, -0.32), s * 0.08, color);
            pen.line(p(-0.22, 0.45), p(0.22, 0.45), s * 0.09, hole);
        }
        "foil" => {
            pen.poly(&[p(0.05, -0.98), p(0.62, 0.4), p(-0.62, 0.4)], color);
            pen.poly(&around(p(0.0, 0.48), v2(0.98, 0.28) * s, 0.0, TAU, 20), color);
            pen.path(&[p(0.0, -0.5), p(-0.16, -0.05), p(0.1, 0.05), p(-0.1, 0.4)], s * 0.08, hole);
            pen.line(p(0.2, -0.25), p(0.32, 0.3), s * 0.07, hole);
        }
        "ticket" => {
            pen.at(c, -0.35, V2::ONE, |pen| {
                pen.round(Rect2::new(v2(-0.95, -0.5) * s, v2(1.9, 1.0) * s), s * 0.1, color);
                for x in [-0.95, 0.95] {
                    pen.circle(v2(x, 0.0) * s, s * 0.2, hole);
                }
                for y in [-0.33, 0.0, 0.33] {
                    pen.line(v2(0.35, y - 0.07) * s, v2(0.35, y + 0.07) * s, s * 0.08, hole);
                }
                star(pen, v2(-0.22, 0.0) * s, s * 0.32, hole);
            });
        }
        "coin" => {
            pen.circle(c, s * 0.9, color);
            pen.ring(c, s * 0.68, s * 0.08, hole);
            pen.path(
                &[
                    p(0.24, -0.32),
                    p(-0.12, -0.4),
                    p(-0.24, -0.16),
                    p(0.2, 0.14),
                    p(0.1, 0.38),
                    p(-0.26, 0.32),
                ],
                s * 0.13,
                hole,
            );
            pen.line(p(0.0, -0.54), p(0.0, 0.54), s * 0.09, hole);
        }
        "cart" => {
            pen.path(
                &[p(-0.98, -0.75), p(-0.65, -0.75), p(-0.35, 0.35), p(0.65, 0.35)],
                s * 0.14,
                color,
            );
            pen.poly(&[p(-0.6, -0.5), p(0.92, -0.5), p(0.7, 0.2), p(-0.4, 0.2)], color);
            for x in [-0.22, 0.52] {
                pen.circle(p(x, 0.7), s * 0.18, color);
            }
            for x in [-0.15, 0.2, 0.55] {
                pen.line(p(x, -0.38), p(x * 0.9, 0.08), s * 0.08, hole);
            }
        }
        "drum" => {
            pen.fill(Rect2::new(p(-0.75, -0.15), v2(1.5, 0.75) * s), color);
            pen.poly(&around(p(0.0, 0.6), v2(0.75, 0.28) * s, 0.0, PI, 14), color);
            pen.poly(&around(p(0.0, -0.15), v2(0.75, 0.28) * s, 0.0, TAU, 20), color);
            pen.path(
                &[p(-0.7, 0.05), p(-0.35, 0.7), p(0.0, 0.2), p(0.35, 0.7), p(0.7, 0.05)],
                s * 0.08,
                hole,
            );
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.2, -0.25), p(x * 0.85, -0.9), s * 0.11, color);
                pen.circle(p(x * 0.2, -0.25), s * 0.13, hole);
            }
        }
        "cling" => {
            for x in [-0.62, 0.62] {
                pen.circle(p(x, 0.35 * x), s * 0.34, color);
            }
            pen.path(
                &[p(-0.4, -0.4), p(-0.05, -0.75), p(-0.02, -0.2), p(0.4, -0.45), p(0.45, 0.0)],
                s * 0.12,
                color,
            );
            pen.path(&[p(-0.45, 0.2), p(-0.2, 0.55), p(0.02, 0.2), p(0.3, 0.7)], s * 0.12, color);
        }
        "note" => {
            let paper = [p(-0.8, -0.8), p(0.8, -0.8), p(0.8, 0.35), p(0.35, 0.8), p(-0.8, 0.8)];
            pen.poly(&paper, color);
            pen.poly(&[p(0.8, 0.32), p(0.32, 0.32), p(0.32, 0.8)], hole);
            for (y, x) in [(-0.42, 0.5), (-0.08, 0.3), (0.26, 0.05)] {
                pen.line(p(-0.5, y), p(x, y), s * 0.1, hole);
            }
        }
        "cactus" => {
            pen.line(p(0.0, 0.5), p(0.0, -0.65), s * 0.46, color);
            pen.path(&[p(0.0, 0.2), p(-0.62, 0.1), p(-0.62, -0.3)], s * 0.26, color);
            pen.path(&[p(0.0, 0.0), p(0.62, -0.1), p(0.62, -0.5)], s * 0.26, color);
            pen.poly(&[p(-0.5, 0.52), p(0.5, 0.52), p(0.36, 0.98), p(-0.36, 0.98)], color);
            pen.line(p(-0.5, 0.52), p(0.5, 0.52), s * 0.08, hole);
            for y in [-0.5, -0.15, 0.2] {
                pen.line(p(-0.04, y), p(0.04, y + 0.08), s * 0.07, hole);
            }
        }
        "flower" => {
            for i in 0..5 {
                let d = V2::from_angle(i as f32 * TAU / 5.0 - PI / 2.0);
                pen.circle(p(0.0, -0.3) + d * s * 0.4, s * 0.28, color);
            }
            pen.circle(p(0.0, -0.3), s * 0.2, hole);
            pen.line(p(0.0, 0.2), p(0.0, 0.98), s * 0.13, color);
            pen.poly(&[p(0.0, 0.85), p(0.55, 0.35), p(0.5, 0.75)], color);
        }
        "curtain" => {
            pen.line(p(-0.98, -0.82), p(0.98, -0.82), s * 0.2, color);
            for x in [-1.0, 1.0] {
                let drape = [
                    p(x * 0.92, -0.7),
                    p(x * 0.02, -0.7),
                    p(x * 0.3, -0.1),
                    p(x * 0.72, 0.2),
                    p(x * 0.55, 0.9),
                    p(x * 0.92, 0.9),
                ];
                pen.poly(&drape, color);
                pen.line(p(x * 0.92, 0.2), p(x * 0.62, 0.2), s * 0.1, hole);
                pen.line(p(x * 0.62, -0.62), p(x * 0.7, 0.05), s * 0.07, hole);
            }
            star(pen, p(0.0, 0.55), s * 0.3, color);
        }
        "penguin" => {
            pen.poly(&around(p(0.0, 0.12), v2(0.6, 0.82) * s, 0.0, TAU, 22), color);
            pen.circle(p(0.0, -0.5), s * 0.44, color);
            pen.poly(&around(p(0.0, 0.3), v2(0.36, 0.52) * s, 0.0, TAU, 18), hole);
            for x in [-1.0, 1.0] {
                pen.line(p(x * 0.52, -0.1), p(x * 0.88, 0.45), s * 0.18, color);
                pen.circle(p(x * 0.17, -0.58), s * 0.09, hole);
                pen.line(p(x * 0.15, 0.92), p(x * 0.45, 0.92), s * 0.13, color);
            }
            pen.poly(&[p(-0.12, -0.42), p(0.12, -0.42), p(0.0, -0.2)], hole);
        }
        "soap" => {
            pen.round(Rect2::new(p(-0.9, 0.0), v2(1.6, 0.85) * s), s * 0.34, color);
            pen.line(p(-0.45, 0.42), p(0.25, 0.42), s * 0.12, hole);
            for (x, y, r) in [(0.55, -0.4, 0.34), (-0.05, -0.55, 0.22), (0.2, -0.88, 0.12)] {
                pen.ring(p(x, y), s * r, s * 0.1, color);
            }
        }
        "ledger" => {
            pen.round(Rect2::new(p(-0.7, -0.9), v2(1.4, 1.8) * s), s * 0.12, color);
            pen.line(p(-0.42, -0.85), p(-0.42, 0.85), s * 0.08, hole);
            for x in [-0.15, 0.03, 0.21, 0.39] {
                pen.line(p(x, -0.5), p(x, 0.0), s * 0.08, hole);
            }
            pen.line(p(-0.26, -0.1), p(0.5, -0.4), s * 0.08, hole);
            pen.line(p(-0.15, 0.4), p(0.4, 0.4), s * 0.08, hole);
        }
        "shoe" => {
            let shoe = [
                p(-0.9, -0.35),
                p(-0.4, -0.4),
                p(0.1, -0.05),
                p(0.8, 0.12),
                p(0.95, 0.45),
                p(-0.9, 0.45),
            ];
            pen.poly(&shoe, color);
            pen.line(p(-0.85, 0.64), p(0.9, 0.64), s * 0.18, color);
            for (x, y) in [(-0.28, -0.24), (-0.05, -0.08), (0.18, 0.06)] {
                pen.line(p(x, y), p(x - 0.14, y + 0.2), s * 0.08, hole);
            }
            for y in [-0.85, -0.62] {
                pen.line(p(-0.95, y), p(-0.3, y), s * 0.09, color);
            }
        }
        "people" => {
            pen.circle(p(0.0, -0.4), s * 0.38, color);
            let b = around(p(0.0, 0.85), v2(0.72, 0.75) * s, PI, TAU, 14);
            pen.poly(&b, color);
        }
        "chat" => {
            let r = rect(c.x - s, c.y - s * 0.8, s * 2.0, s * 1.3);
            pen.round(r, s * 0.45, color);
            let tail = [v2(-0.55, 0.4), v2(0.1, 0.4), v2(-0.6, 1.0)].map(|p| c + p * s);
            pen.poly(&tail, color);
            for x in [-0.5, 0.0, 0.5] {
                pen.circle(c + v2(x, -0.15) * s, s * 0.14, hole);
            }
        }
        "check" => pen.path(&[p(-0.7, 0.05), p(-0.2, 0.55), p(0.75, -0.55)], s * 0.28, color),
        "cross" => {
            pen.line(p(-0.6, -0.6), p(0.6, 0.6), s * 0.28, color);
            pen.line(p(-0.6, 0.6), p(0.6, -0.6), s * 0.28, color);
        }
        "left" => pen.path(&[p(0.35, -0.65), p(-0.35, 0.0), p(0.35, 0.65)], s * 0.3, color),
        "right" => pen.path(&[p(-0.35, -0.65), p(0.35, 0.0), p(-0.35, 0.65)], s * 0.3, color),
        "cards" => {
            pen.at(p(-0.25, 0.1), -0.25, V2::ONE, |pen| {
                pen.round(Rect2::new(v2(-0.42, -0.65) * s, v2(0.84, 1.3) * s), s * 0.14, color);
            });
            pen.at(p(0.3, 0.0), 0.2, V2::ONE, |pen| {
                pen.round(Rect2::new(v2(-0.5, -0.73) * s, v2(1.0, 1.46) * s), s * 0.18, hole);
                pen.round(Rect2::new(v2(-0.42, -0.65) * s, v2(0.84, 1.3) * s), s * 0.14, color);
            });
        }
        "crown" => {
            let k = [
                p(-0.75, 0.6),
                p(-0.92, -0.45),
                p(-0.42, 0.0),
                p(0.0, -0.75),
                p(0.42, 0.0),
                p(0.92, -0.45),
                p(0.75, 0.6),
            ];
            pen.poly(&k, color);
        }
        _ => star(pen, c, s * 0.98, color),
    }
}

pub fn star(pen: &mut Pen, c: V2, r: f32, color: Color) {
    let points: Vec<V2> = (0..10)
        .map(|i| {
            let k = if i % 2 == 0 { 1.0 } else { 0.48 };
            c + V2::from_angle(i as f32 / 10.0 * TAU - PI / 2.0) * r * k
        })
        .collect();
    pen.poly(&points, color);
}

fn bullet(pen: &mut Pen, c: V2, s: f32, color: Color, hole: Color) {
    let w = s * 0.42;
    pen.circle(c - v2(0.0, s * 0.45), w, color);
    pen.fill(Rect2::new(c - v2(w, s * 0.45), v2(w * 2.0, s * 1.35)), color);
    pen.fill(Rect2::new(c + v2(-w, s * 0.42), v2(w * 2.0, s * 0.16)), hole);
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
}
