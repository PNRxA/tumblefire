//! How the round is going, along the top of the screen: team scores, who has the hill and for how
//! long, the bomb, the clock, and which twists are on.

use super::blob::{Pose, blob, player_color};
use super::icons::glyph;
use super::kit::*;
use super::rules::{mode_goal, mode_icon, mode_name, twists};
use super::state::HudState;
use super::teams::{emblem, team_color, team_title};
use godot::prelude::*;
use tumblefire_core::TICK_RATE;
use tumblefire_core::protocol::*;

/// Below the strip of players and their cards.
const TOP: f32 = 118.0;

pub fn side_color(hud: &HudState, side: Side) -> Color {
    match side {
        Side::Team(t) => team_color(t),
        Side::Player(id) => hud.roster.get(&id).map_or(rgb(CREAM), |r| player_color(r.look)),
    }
}
/// "TEAM SKY", "PIP"
fn side_name(hud: &HudState, side: Side) -> String {
    match side {
        Side::Team(t) => format!("TEAM {}", team_title(t)),
        Side::Player(id) => hud.who(id).name,
    }
}

/// `0:42`
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0).ceil() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Draws what the mode and the teams need, and returns how far down it reaches.
pub fn bar(pen: &mut Pen, hud: &HudState) -> f32 {
    let mut y = TOP;
    let fighting = matches!(hud.phase.phase, Phase::Playing | Phase::RoundEnd);
    if hud.setup.teams > 0 {
        teams(pen, hud, y);
        y += 58.0;
    }
    if fighting && hud.setup.mode == Mode::KingOfTheHill {
        hill(pen, hud, y);
        y += 50.0;
    }
    let playing = hud.phase.phase == Phase::Playing;
    if let Objective::Bomb { carrier: None, fuse } = hud.objective
        && playing
    {
        let text = format!("Next bomb in {:.0}", (fuse as f32 / TICK_RATE as f32).ceil());
        pill(pen, v2(W / 2.0, y + 20.0), "bomb", &text, rgb(ORANGE));
        y += 50.0;
    }
    if !hud.setup.mutators.is_empty() && hud.phase.phase != Phase::Countdown {
        icons(pen, v2(W / 2.0, y + 16.0), hud.setup.mutators);
        y += 40.0;
    }
    y
}

fn pill(pen: &mut Pen, at: V2, icon: &str, text: &str, color: Color) {
    let style = display(23.0, rgb(CREAM)).left();
    let w = pen.width(text, style) + 70.0;
    pen.round(rect(at.x - w / 2.0, at.y - 20.0, w, 40.0), 20.0, rgb(INK).with_alpha(0.8));
    pen.circle(at + v2(20.0 - w / 2.0, 0.0), 15.0, color);
    glyph(pen, icon, at + v2(20.0 - w / 2.0, 0.0), 9.0, rgb(INK), color);
    pen.text(text, at + v2(46.0 - w / 2.0, 0.0), style);
}

/// One plate per team, in a fixed order, with a pip for every round won.
fn teams(pen: &mut Pen, hud: &HudState, y: f32) {
    let n = hud.team_scores.len().max(1);
    let (w, gap) = (if n > 2 { 270.0 } else { 330.0 }, 14.0);
    let left = W / 2.0 - (n as f32 * (w + gap) - gap) / 2.0;
    let need = hud.settings.points_to_win.max(1);
    let goal = hud.setup.hold_ticks.max(1) as f32 / TICK_RATE as f32;
    for (i, &score) in hud.team_scores.iter().enumerate() {
        let team = i as u8;
        let side = Side::Team(team);
        let r = rect(left + i as f32 * (w + gap), y, w, 46.0);
        let color = team_color(team);
        pen.round(r, 17.0, rgb(INK).with_alpha(0.86));
        let ours = hud.is_ours(side);
        let close = hud.phase.round > 0 && need > 1 && score + 1 >= need;
        if hud.setup.mode == Mode::KingOfTheHill {
            // How long they have held the hill, as a filling.
            let share = clamp01(hud.held(side) / goal);
            if share > 0.0 {
                let w = (r.size.x * share).max(34.0);
                pen.round(Rect2::new(r.position, v2(w, r.size.y)), 17.0, color.darkened(0.45));
            }
        }
        if hud.round_winner == Some(side) || close {
            let glow = 0.55 + 0.45 * (time() * 5.0).sin();
            pen.round_line(r.grow(4.0), 21.0, 4.0, rgb(YELLOW).with_alpha(glow.max(0.15)));
        }
        pen.round_line(r, 17.0, 3.0, if ours { rgb(CREAM) } else { color });
        emblem(pen, r.position + v2(27.0, 23.0), 12.0, team);
        let style = display(23.0, mix(color, Color::WHITE, 0.45)).left();
        let name = team_title(team);
        pen.text(&name, r.position + v2(50.0, 23.0), style);
        let from = 62.0 + pen.width(&name, style);
        let number = display(28.0, rgb(if close { YELLOW } else { CREAM })).right();
        pen.text(&score.to_string(), v2(r.end().x - 16.0, y + 23.0), number);
        let room = w - from - 46.0;
        let step = (room / need as f32).min(20.0);
        if step >= 7.0 {
            for k in 0..need {
                let at = r.position + v2(from + step * (k as f32 + 0.5), 23.0);
                let radius = (step * 0.36).min(7.0);
                pen.circle(at, radius, if k < score { color } else { rgb(0x5a4f80) });
                if k >= score {
                    pen.circle(at, radius - 2.0, rgb(INK));
                }
            }
        }
    }
}

/// The clock, and who has the hill.
fn hill(pen: &mut Pen, hud: &HudState, y: f32) {
    let Objective::Hill { owner, contested, .. } = &hud.objective else { return };
    let goal = hud.setup.hold_ticks as f32 / TICK_RATE as f32;
    let (text, color) = match owner {
        _ if *contested => ("CONTESTED".to_string(), rgb(RED)),
        Some(side) => {
            let line = format!("{}  {:.1} / {goal:.0} s", side_name(hud, *side), hud.held(*side));
            (line, side_color(hud, *side))
        }
        None => ("Nobody has the hill".into(), rgb(GREY)),
    };
    let left = hud.phase_left.unwrap_or(0.0) as f32;
    let over = hud.phase.phase == Phase::Playing && left <= 0.0;
    let time_text = if over { "OVERTIME".to_string() } else { clock(left) };
    let style = display(23.0, rgb(CREAM)).left();
    let hurry = left < 10.0 && hud.phase.phase == Phase::Playing;
    let digits = display(27.0, rgb(if hurry { 0xff8a7a } else { YELLOW })).left();
    let (tw, cw) = (pen.width(&text, style), pen.width(&time_text, digits));
    let w = tw + cw + 100.0;
    let r = rect(W / 2.0 - w / 2.0, y, w, 42.0);
    pen.round(r, 21.0, rgb(INK).with_alpha(0.84));
    if *contested {
        let k = 0.5 + 0.5 * (time() * 11.0).sin();
        pen.round_line(r, 21.0, 3.0, rgb(RED).with_alpha(0.3 + 0.7 * k));
    }
    let x = r.position.x;
    pen.text(&time_text, v2(x + 18.0, y + 21.0), digits);
    pen.circle(v2(x + cw + 44.0, y + 21.0), 15.0, color);
    glyph(pen, "crown", v2(x + cw + 44.0, y + 22.0), 9.0, rgb(INK), color);
    pen.text(&text, v2(x + cw + 68.0, y + 21.0), style);
}

/// A row of small discs for the twists that are on.
pub fn icons(pen: &mut Pen, at: V2, set: Mutators) {
    let all: Vec<_> = twists(set).collect();
    let step = 36.0;
    let left = at.x - step * (all.len() as f32 - 1.0) / 2.0;
    for (i, t) in all.iter().enumerate() {
        let c = v2(left + i as f32 * step, at.y);
        pen.circle(c, 16.0, rgb(INK).with_alpha(0.75));
        glyph(pen, t.icon, c, 9.5, rgb(LILAC), rgb(INK));
    }
}

/// What it is about, below "ROUND 1".
pub fn intro(pen: &mut Pen, hud: &HudState, age: f32) {
    let mode = hud.setup.mode;
    let pop = back_out((age - 0.15) / 0.35).max(0.0);
    let title = match hud.setup.teams {
        0 => mode_name(mode).to_uppercase(),
        n => format!("{}  -  {n} TEAMS", mode_name(mode).to_uppercase()),
    };
    let goal = mode_goal(&hud.setup);
    let (big, small) = (display(38.0, rgb(CREAM)).left(), body(27.0, rgb(CREAM)).left());
    let w = pen.width(&title, big).max(pen.width(&goal, small)) + 150.0;
    // Below the digits of the countdown.
    pen.at(v2(W / 2.0, 742.0), 0.0, v2(pop, pop), |pen| {
        let r = rect(-w / 2.0, -52.0, w, 104.0);
        pen.round(r, 34.0, rgb(INK).with_alpha(0.86));
        pen.circle(v2(-w / 2.0 + 56.0, 0.0), 36.0, rgb(ORANGE));
        glyph(pen, mode_icon(mode), v2(-w / 2.0 + 56.0, 0.0), 22.0, rgb(CREAM), rgb(ORANGE));
        pen.text(&title, v2(-w / 2.0 + 112.0, -20.0), big);
        pen.text(&goal, v2(-w / 2.0 + 112.0, 22.0), small);
        // The twists, by name.
        let all: Vec<_> = twists(hud.setup.mutators).collect();
        let style = display(21.0, rgb(YELLOW)).left();
        let gap = 24.0;
        let widths: Vec<f32> = all.iter().map(|t| pen.width(t.name, style) + 52.0).collect();
        let row = 1500.0;
        let (mut from, mut y) = (0, 84.0);
        while from < all.len() {
            let (mut to, mut total) = (from, 0.0);
            while to < all.len() && (to == from || total + widths[to] + gap <= row) {
                total += widths[to] + gap;
                to += 1;
            }
            let mut x = -(total - gap) / 2.0;
            for i in from..to {
                pen.round(rect(x, y - 19.0, widths[i], 38.0), 19.0, rgb(INK).with_alpha(0.8));
                glyph(pen, all[i].icon, v2(x + 22.0, y), 10.0, rgb(YELLOW), rgb(INK));
                pen.text(all[i].name, v2(x + 40.0, y), style);
                x += widths[i] + gap;
            }
            (from, y) = (to, y + 46.0);
        }
    });
}

/// Red edges for whoever has the bomb, and what to do about it.
pub fn alarm(pen: &mut Pen, hud: &HudState) {
    let Some((id, left, seconds)) = hud.bomb().filter(|b| hud.is_local(b.0)) else { return };
    if hud.phase.phase != Phase::Playing {
        return;
    }
    let hurry = 1.0 - left;
    let beat = 0.5 + 0.5 * (time() * (4.0 + 18.0 * hurry * hurry)).sin();
    let color = rgb(0xff3b30).with_alpha((0.10 + 0.22 * hurry) * (0.55 + 0.45 * beat));
    if !hud.couch() {
        for i in 0..4 {
            let d = 22.0 + 26.0 * i as f32;
            pen.fill(rect(0.0, 0.0, d, H), color);
            pen.fill(rect(W - d, 0.0, d, H), color);
            pen.fill(rect(d, H - d, W - 2.0 * d, d), color);
        }
    }
    let k = 1.0 + 0.05 * beat;
    pen.at(v2(W / 2.0, H - 118.0), 0.0, v2(k, k), |pen| {
        let who = if hud.couch() { hud.who(id).name + " has" } else { "You have".into() };
        let text = format!("{who} the bomb! Touch somebody!");
        let style = display(40.0, rgb(CREAM)).left();
        let w = pen.width(&text, style) + 190.0;
        pen.round(rect(-w / 2.0, -38.0, w, 76.0), 38.0, rgb(0xb3202b).with_alpha(0.94));
        glyph(pen, "bomb", v2(-w / 2.0 + 44.0, 0.0), 22.0, rgb(INK), rgb(ORANGE));
        pen.text(&text, v2(-w / 2.0 + 82.0, 0.0), style);
        let digits = display(44.0, rgb(YELLOW)).right();
        pen.text(
            &format!("{seconds:.0}", seconds = seconds.ceil()),
            v2(w / 2.0 - 30.0, 0.0),
            digits,
        );
    });
}

/// What of the round concerns one player, on their entry at the top: lives, the bomb, time on
/// the hill. `r` is the whole entry.
pub fn on_slot(pen: &mut Pen, hud: &HudState, p: &RosterEntry, r: Rect2) {
    if let Some(n) = hud.lives(p.id) {
        let at = v2(r.end().x - 60.0, r.position.y + 45.0);
        glyph(pen, "heart", at, 11.0, rgb(if n > 0 { 0xff5a6e } else { 0x5a4f80 }), rgb(INK));
        let style = display(21.0, rgb(if n > 0 { CREAM } else { GREY })).right();
        pen.text(&n.to_string(), at - v2(16.0, 0.0), style);
    }
    if let Some((id, left, _)) = hud.bomb()
        && id == p.id
    {
        let hot = mix(rgb(RED), rgb(YELLOW), left);
        let beat = 0.5 + 0.5 * (time() * (4.0 + 14.0 * (1.0 - left))).sin();
        pen.round_line(r.grow(5.0), 25.0, 5.0, hot.with_alpha(0.5 + 0.5 * beat));
        let at = v2(r.end().x - 66.0, r.position.y + 45.0);
        pen.circle(at, 18.0, rgb(INK));
        pen.circle(at, 15.0, hot);
        glyph(pen, "bomb", at, 10.0, rgb(INK), hot);
    }
    if hud.setup.mode == Mode::KingOfTheHill && hud.setup.teams == 0 {
        let goal = hud.setup.hold_ticks.max(1) as f32 / TICK_RATE as f32;
        let share = clamp01(hud.held(p.side()) / goal);
        if share > 0.0 {
            let bar = rect(r.position.x + 14.0, r.end().y - 6.0, r.size.x - 28.0, 9.0);
            pen.round(bar.grow(2.0), 6.0, rgb(INK));
            let fill = Rect2::new(bar.position, v2((bar.size.x * share).max(9.0), bar.size.y));
            pen.round(fill, 4.5, player_color(p.look));
        }
    }
}

/// Everybody of a team in a row; for banners and results.
pub fn lineup(pen: &mut Pen, hud: &HudState, team: u8, at: V2, r: f32, hop: f32) {
    let all: Vec<_> = hud.players().filter(|p| p.team == Some(team)).collect();
    let step = r * 2.3;
    for (i, p) in all.iter().enumerate() {
        let x = (i as f32 - (all.len() as f32 - 1.0) / 2.0) * step;
        let h = (hop * 7.0 + i as f32 * 0.9).sin().abs();
        let pose = Pose { squash: 0.9 + 0.15 * h, ..Default::default() };
        blob(pen, at + v2(x, -h * r * 0.4), r, p.look, pose);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock() {
        assert_eq!(super::clock(59.2), "1:00");
        assert_eq!(super::clock(9.0), "0:09");
        assert_eq!(super::clock(-1.0), "0:00");
    }
}
