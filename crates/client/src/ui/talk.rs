//! Quick chat and votes on the screen; what is going on is in [`super::social`].

use super::Shared;
use super::blob::{Pose, blob, player_color};
use super::couch::{CATCH_UP, badge, key_cap, panel_rect};
use super::kit::*;
use super::social::GROUPS;
use super::state::HudState;
use super::teams::emblem;
use crate::controls::Deed;
use crate::style::colors::lettering_on;
use godot::prelude::*;
use tumblefire_core::protocol::*;

const ROW: f32 = 48.0;

fn menu_rect(couch: bool, slot: usize) -> Rect2 {
    let h = 44.0 + 4.0 * ROW + 10.0;
    if couch {
        let r = panel_rect(slot);
        rect(r.position.x, r.position.y - h - 12.0, r.size.x, h)
    } else {
        rect(20.0, H - 110.0 - h, 372.0, h)
    }
}
fn row_rect(menu: Rect2, i: usize) -> Rect2 {
    let at = menu.position + v2(8.0, 42.0 + ROW * i as f32);
    Rect2::new(at, v2(menu.size.x - 16.0, ROW - 4.0))
}

/// Whether the mouse is on somebody's menu.
pub fn on_menu(couch: bool, slot: usize, at: V2) -> bool {
    menu_rect(couch, slot).contains_point(at)
}
/// Which row of somebody's menu is under the mouse.
pub fn row_at(couch: bool, slot: usize, at: V2) -> Option<usize> {
    let menu = menu_rect(couch, slot);
    (0..4).find(|&i| row_rect(menu, i).contains_point(at))
}

pub fn menus(pen: &mut Pen, s: &Shared, hud: &HudState) {
    for (&slot, menu) in &hud.social.menus {
        let r = menu_rect(s.couch(), slot);
        let look = hud.me(Some(slot)).map(|r| r.look).unwrap_or_default();
        pen.glass_rim(r, player_color(look), 5.0);
        let title = menu.group.map_or("Say something", |g| GROUPS[g].0);
        let head = r.position + v2(16.0, 24.0);
        pen.text(&title.to_uppercase(), head, stencil(25.0, rgb(PAPER)).left());
        let hush = hud.social.hush(slot);
        if hush > 0.0 && menu.group.is_some() {
            let bar = rect(r.end().x - 96.0, r.position.y + 20.0, 80.0, 8.0);
            pen.fill(bar.grow(2.0), rgb(PAPER_EDGE));
            pen.fill(bar, rgb(INK));
            pen.fill(Rect2::new(bar.position, v2(80.0 * hush, 8.0)), rgb(ORANGE));
        }
        let mouse = pen.mouse();
        for i in 0..4 {
            let row = row_rect(r, i);
            let hot = row.contains_point(mouse) && !nav();
            pen.round(row, 0.0, rgb(if hot { YELLOW } else { NIGHT }));
            let cap = row.position + v2(24.0, row.size.y / 2.0);
            key_cap(pen, cap, s, s.kind_of(slot), Deed::EMOTES[i], 15.0);
            let at = row.position + v2(50.0, row.size.y / 2.0);
            let room = row.size.x - 60.0;
            match menu.group {
                None => {
                    let (name, lines) = GROUPS[i];
                    let name = name.to_uppercase();
                    let style = stencil(24.0, rgb(if hot { INK } else { PAPER })).left();
                    pen.text(&name, at, style);
                    let w = pen.width(&name, style) + 12.0;
                    let hint = format!("{} ...", CHAT_PRESETS[lines[0]]);
                    let quiet = body(18.0, rgb(if hot { INK } else { QUIET })).left();
                    pen.text_fit(&hint, at + v2(w, 1.0), room - w, quiet);
                }
                Some(g) => {
                    let color = rgb(match (hush > 0.0, hot) {
                        (true, false) => QUIET,
                        (_, true) => INK,
                        _ => PAPER,
                    });
                    let line = CHAT_PRESETS[GROUPS[g].1[i]];
                    pen.text_fit(line, at, room, body(24.0, color).left());
                }
            }
        }
    }
}

/// What people have said lately, newest at the bottom.
pub fn log(pen: &mut Pen, s: &Shared, hud: &HudState) {
    if hud.social.menus.keys().any(|&k| !s.couch() || k < 2) {
        return; // In the same place.
    }
    // Above the cards that somebody may still have to choose from.
    let couch = panel_rect(0).position.y - CATCH_UP.y - 40.0;
    let (bottom, most) = if s.couch() { (couch, 3) } else { (H - 134.0, 6) };
    for (i, line) in hud.social.log.iter().rev().take(most).enumerate() {
        let y = bottom - 38.0 * i as f32;
        let alpha = smooth((9.0 - line.age) as f32 / 0.8) * smooth(line.age as f32 / 0.15);
        let color = player_color(line.who.look);
        let name = display(21.0, lettering_on(color)).left();
        let text = body(24.0, rgb(INK)).left();
        let words = CHAT_PRESETS[line.preset];
        let nw = pen.width(&line.who.name, name);
        let w = nw + pen.width(words, text) + 66.0;
        pen.faded(alpha, |pen| {
            // A label in their colour, and what they said on a strip of paper.
            pen.fill(rect(24.0, y - 13.0, w, 34.0), rgb(INK));
            pen.fill(rect(20.0, y - 17.0, w, 34.0), rgb(PAPER));
            pen.fill(rect(20.0, y - 17.0, nw + 44.0, 34.0), color);
            blob(pen, v2(38.0, y), 11.0, PlayerLook { hat: 0, ..line.who.look }, Pose::default());
            pen.text(&line.who.name, v2(56.0, y), name);
            pen.text(words, v2(72.0 + nw, y), text);
        });
    }
}

/// Half the height of the keys to vote with.
const KEY: f32 = 13.0;

/// "Remove Bao?"
pub fn vote(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let Some(v) = &hud.social.vote else { return };
    let voters: Vec<_> =
        hud.locals.iter().filter(|l| hud.roster.get(&l.id).is_some_and(|r| !r.spectator)).collect();
    let per_seat =
        if hud.couch() && v.verdict.is_none() { 34.0 * voters.len() as f32 } else { 0.0 };
    // Out of the way of the cards. All panels of a couch leave only a line for it, until they
    // are done.
    let picking = hud.phase.phase == Phase::CardPick;
    let slim = picking && hud.couch();
    let r = match (picking, slim) {
        (_, true) => rect(1290.0, 120.0, 612.0, 92.0),
        (true, _) => rect(1488.0, 128.0, 412.0, 168.0),
        // On the left is what people say, and cards that somebody still has to choose from.
        _ if hud.couch() => rect(1488.0, 362.0, 412.0, 168.0 + per_seat),
        _ => rect(20.0, 424.0, 412.0, 168.0 + per_seat),
    };
    let (x, y) = (r.position.x, r.position.y);
    pen.glass_rim(r, rgb(ORANGE), 5.0);
    // A wanted poster, nearly.
    let photo = rect(x + 14.0, y + 14.0, 64.0, 64.0);
    pen.portrait_plate(photo, player_color(v.target.look));
    pen.photo(photo, false, true);
    blob(pen, v2(x + 46.0, y + 48.0), 24.0, v.target.look, Pose::default());
    if let Some(t) = v.target.team {
        emblem(pen, v2(x + 26.0, y + 68.0), 9.0, t);
    }
    let title = format!("REMOVE {}?", v.target.name);
    pen.text_fit(&title, v2(x + 92.0, y + 34.0), 306.0, stencil(33.0, rgb(PAPER)).left());
    if !slim {
        let by = format!("{} has called a vote", v.by.name);
        pen.text_fit(&by, v2(x + 92.0, y + 65.0), 240.0, body(21.0, rgb(PAPER_EDGE)).left());
    }

    // One box per vote it takes.
    let bar = if slim {
        rect(x + 92.0, y + 60.0, 306.0, 14.0)
    } else {
        rect(x + 20.0, y + 88.0, r.size.x - 40.0, 14.0)
    };
    let need = v.needed.max(1);
    let step = bar.size.x / need as f32;
    for i in 0..need {
        let cell = rect(bar.position.x + step * i as f32, bar.position.y, step - 4.0, 14.0);
        pen.fill(cell, rgb(PAPER_EDGE));
        pen.fill(cell.grow(-2.5), rgb(if i < v.yes { GREEN } else { NIGHT }));
    }
    let mid = y + 128.0;
    if let Some((result, _)) = v.verdict {
        let (text, color) = match result {
            VoteResult::Passed => ("VOTED OUT", RED),
            VoteResult::Failed | VoteResult::TimedOut => ("MAY STAY", GOOD),
            _ => ("CALLED OFF", QUIET),
        };
        let at = if slim { v2(x + 508.0, y + 46.0) } else { v2(r.center().x, mid + 6.0) };
        pen.stamped(text, at, if slim { 26.0 } else { 34.0 }, rgb(color), -0.05);
        return;
    }
    let left = format!("{:.0} s", v.left.ceil());
    if slim {
        pen.text(&left, v2(r.end().x - 20.0, y + 46.0), stencil(26.0, rgb(PAPER)).right());
        return;
    }
    // From the left edge of the first key.
    let mut answer = |kind, at: V2, said: Option<bool>| {
        for (yes, dx) in [(true, 0.0), (false, 170.0)] {
            let deed = if yes { Deed::VoteYes } else { Deed::VoteNo };
            let chosen = said == Some(yes);
            let color = rgb(if yes { GOOD } else { BAD });
            let c = at + v2(dx, 0.0);
            let word = s.settings.controls.label(kind, deed);
            // The names of stick buttons are long.
            let half =
                (pen.width(&word, stencil(KEY * 1.3, rgb(INK))) + KEY * 0.7).max(KEY * 2.0) / 2.0;
            let style = stencil(23.0, if said.is_none() || chosen { color } else { rgb(GREY) });
            let word = if yes { "YES" } else { "NO" };
            if chosen {
                // No need for the key any more.
                let w = pen.width(word, style) + 48.0;
                pen.fill(rect(c.x - 6.0, c.y - 18.0, w, 36.0), rgb(NIGHT));
                pen.tick(c + v2(12.0, 0.0), 10.0, true, false);
                pen.text(word, c + v2(32.0, 0.0), style.left());
            } else {
                key_cap(pen, c + v2(half, 0.0), s, kind, deed, KEY);
                pen.text(word, c + v2(half * 2.0 + 8.0, 0.0), style.left());
            }
        }
    };
    if hud.couch() {
        for (i, l) in voters.iter().enumerate() {
            let y = y + 124.0 + 38.0 * i as f32;
            let said = v.said.get(&l.slot).copied();
            answer(s.kind_of(l.slot), v2(x + 70.0, y), said);
        }
        for (i, l) in voters.iter().enumerate() {
            let look = hud.roster[&l.id].look;
            badge(pen, v2(x + 42.0, y + 124.0 + 38.0 * i as f32), l.slot, player_color(look), 17.0);
        }
    } else if let Some(l) = voters.first() {
        answer(s.kind_of(l.slot), v2(x + 28.0, mid), v.said.get(&l.slot).copied());
    }
    // The rows of a couch are full.
    let clock = v2(r.end().x - 20.0, if hud.couch() { y + 65.0 } else { mid });
    pen.text(&left, clock, stencil(23.0, rgb(PAPER)).right());
    if v.no > 0 {
        let no = format!("{} against", v.no);
        pen.text(&no, v2(r.end().x - 20.0, r.end().y - 16.0), body(18.0, rgb(QUIET)).right());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_fit_and_can_be_clicked() {
        let screen = rect(0.0, 0.0, W, H);
        for (couch, slot) in [(false, 0), (true, 0), (true, 1), (true, 2), (true, 3)] {
            let menu = menu_rect(couch, slot);
            assert!(screen.encloses(menu));
            for i in 0..4 {
                let row = row_rect(menu, i);
                assert!(menu.encloses(row));
                assert_eq!(row_at(couch, slot, row.center()), Some(i));
            }
            assert_eq!(row_at(couch, slot, v2(W / 2.0, 10.0)), None);
        }
    }
}
