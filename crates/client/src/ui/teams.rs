//! Team colours, names and emblems. The four differ in brightness as well as in hue, which holds
//! up with the usual kinds of colour blindness, and each has a shape of its own wherever it
//! matters.

use super::kit::{Pen, V2, rgb, v2};
use crate::style::colors;
use godot::prelude::Color;
use std::f32::consts::{PI, TAU};

pub struct Team {
    pub name: &'static str,
    pub color: u32,
}

const fn new(name: &'static str, i: usize) -> Team {
    Team { name, color: colors::TEAMS[i] }
}
pub const TEAMS: [Team; 4] = [new("Sky", 0), new("Ember", 1), new("Lemon", 2), new("Plum", 3)];

/// Never fails: what the server sends may be newer than we are.
pub fn team(index: u8) -> &'static Team {
    &TEAMS[index as usize % TEAMS.len()]
}
pub fn team_color(index: u8) -> Color {
    rgb(team(index).color)
}
/// "SKY"
pub fn team_title(index: u8) -> String {
    team(index).name.to_uppercase()
}

/// The outline of a team's emblem around the origin: disc, triangle, square, star.
pub fn emblem_points(index: u8, r: f32) -> Vec<V2> {
    let around = |n: usize, start: f32, radius: &dyn Fn(usize) -> f32| -> Vec<V2> {
        (0..n).map(|i| V2::from_angle(start + i as f32 / n as f32 * TAU) * radius(i)).collect()
    };
    match index as usize % TEAMS.len() {
        0 => around(20, 0.0, &|_| r * 0.9),
        1 => around(3, -PI / 2.0, &|_| r * 1.18).iter().map(|p| *p + v2(0.0, r * 0.18)).collect(),
        2 => around(4, PI / 4.0, &|_| r * 1.15),
        _ => around(10, -PI / 2.0, &|i| if i % 2 == 0 { r * 1.18 } else { r * 0.56 }),
    }
}

/// The emblem in the team's colour with a dark edge.
pub fn emblem(pen: &mut Pen, at: V2, r: f32, index: u8) {
    emblem_in(pen, at, r, index, team_color(index));
}
pub fn emblem_in(pen: &mut Pen, at: V2, r: f32, index: u8, color: Color) {
    let points: Vec<V2> = emblem_points(index, r).iter().map(|p| *p + at).collect();
    pen.poly_outlined(&points, color, (r * 0.2).max(1.5), rgb(super::kit::INK));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As seen with full protanopia or deuteranopia (Viénot 1999, on linear light).
    fn seen(hex: u32, protan: bool) -> [f32; 3] {
        let c = |s: u32| (((hex >> s) & 255) as f32 / 255.0).powf(2.2);
        let (r, g, b) = (c(16), c(8), c(0));
        let [a, k] = if protan { [0.11238, 0.88762] } else { [0.29275, 0.70725] };
        let y = a * r + k * g;
        let blue = if protan { 0.00401 * (r - g) + b } else { -0.02234 * (r - g) + b };
        [y, y, blue].map(|v| v.max(0.0).powf(1.0 / 2.2))
    }

    #[test]
    fn teams_can_be_told_apart_by_everybody() {
        for (i, a) in TEAMS.iter().enumerate() {
            for b in &TEAMS[..i] {
                for protan in [true, false] {
                    let (x, y) = (seen(a.color, protan), seen(b.color, protan));
                    let d: f32 = x.iter().zip(y).map(|(p, q)| (p - q).powi(2)).sum::<f32>().sqrt();
                    assert!(d > 0.24, "{} and {}: {d}", a.name, b.name);
                }
                assert_ne!(emblem_points(i as u8, 1.0).len(), 0);
            }
        }
    }

    #[test]
    fn unknown_teams_have_a_look_too() {
        assert_eq!(team(5).name, "Ember");
        assert_eq!(team_title(0), "SKY");
    }
}
