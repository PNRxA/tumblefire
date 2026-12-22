//! Quick chat and votes on the screen; what is going on is in [`super::social`].

use super::Shared;
use super::blob::{Pose, blob, player_color};
use super::couch::{badge, key_cap, panel_rect};
use super::icons::glyph;
use super::kit::*;
use super::social::GROUPS;
use super::state::HudState;
use super::teams::emblem;
use crate::controls::Deed;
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
        pen.boxed(
            r,
            22.0,
            Some(rgb(PANEL).with_alpha(0.95)),
            Some((4.0, player_color(look))),
            None,
        );
        let title = menu.group.map_or("Say something", |g| GROUPS[g].0);
        let head = r.position + v2(16.0, 24.0);
        pen.text(title, head, display(22.0, rgb(YELLOW)).left());
        let hush = hud.social.hush(slot);
        if hush > 0.0 && menu.group.is_some() {
            let bar = rect(r.end().x - 96.0, r.position.y + 20.0, 80.0, 8.0);
            pen.round(bar, 4.0, rgb(INK));
            pen.round(Rect2::new(bar.position, v2((80.0 * hush).max(8.0), 8.0)), 4.0, rgb(GREY));
        }
        let mouse = pen.mouse();
        for i in 0..4 {
            let row = row_rect(r, i);
            let hot = row.contains_point(mouse) && !nav();
            pen.round(row, 14.0, rgb(if hot { 0x5b4b92 } else { NIGHT }));
            let cap = row.position + v2(24.0, row.size.y / 2.0);
            key_cap(pen, cap, s, s.kind_of(slot), Deed::EMOTES[i], 15.0);
            let at = row.position + v2(50.0, row.size.y / 2.0);
            let room = row.size.x - 60.0;
            match menu.group {
                None => {
                    let (name, lines) = GROUPS[i];
                    let style = display(21.0, rgb(CREAM)).left();
                    pen.text(name, at, style);
                    let w = pen.width(name, style) + 12.0;
                    let hint = format!("{} ...", CHAT_PRESETS[lines[0]]);
                    let quiet = body(16.0, rgb(LILAC)).left();
                    pen.text_fit(&hint, at + v2(w, 1.0), room - w, quiet);
                }
                Some(g) => {
                    let color = if hush > 0.0 { rgb(GREY) } else { rgb(CREAM) };
                    let line = CHAT_PRESETS[GROUPS[g].1[i]];
                    pen.text_fit(line, at, room, body(22.0, color).left());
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
    let (bottom, most) = if s.couch() { (H - 350.0, 3) } else { (H - 134.0, 6) };
    for (i, line) in hud.social.log.iter().rev().take(most).enumerate() {
        let y = bottom - 38.0 * i as f32;
        let alpha = smooth((9.0 - line.age) as f32 / 0.8) * smooth(line.age as f32 / 0.15);
        let name = display(19.0, mix(player_color(line.who.look), Color::WHITE, 0.35)).left();
        let text = body(20.0, rgb(CREAM)).left();
        let words = CHAT_PRESETS[line.preset];
        let nw = pen.width(&line.who.name, name);
        let w = nw + pen.width(words, text) + 62.0;
        pen.faded(alpha, |pen| {
            pen.glass(rect(20.0, y - 17.0, w, 34.0), 13.0);
            blob(pen, v2(38.0, y), 11.0, PlayerLook { hat: 0, ..line.who.look }, Pose::default());
            pen.text(&line.who.name, v2(56.0, y), name);
            pen.text(words, v2(64.0 + nw, y), text);
        });
    }
}

/// "Remove Bao?"
pub fn vote(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let Some(v) = &hud.social.vote else { return };
    let voters: Vec<_> =
        hud.locals.iter().filter(|l| hud.roster.get(&l.id).is_some_and(|r| !r.spectator)).collect();
    let per_seat = if hud.couch() { 34.0 * voters.len() as f32 } else { 0.0 };
    let r = rect(20.0, 424.0, 412.0, 168.0 + per_seat);
    let (x, y) = (r.position.x, r.position.y);
    pen.boxed(r, 24.0, Some(rgb(PANEL).with_alpha(0.95)), Some((4.0, rgb(ORANGE))), None);
    blob(pen, v2(x + 46.0, y + 48.0), 26.0, v.target.look, Pose::default());
    if let Some(t) = v.target.team {
        emblem(pen, v2(x + 26.0, y + 68.0), 9.0, t);
    }
    let title = format!("Remove {}?", v.target.name);
    pen.text_fit(&title, v2(x + 86.0, y + 34.0), 310.0, display(29.0, rgb(CREAM)).left());
    let by = format!("{} has called a vote", v.by.name);
    pen.text_fit(&by, v2(x + 86.0, y + 64.0), 310.0, body(18.0, rgb(LILAC)).left());

    // One box per vote it takes.
    let bar = rect(x + 20.0, y + 88.0, r.size.x - 40.0, 14.0);
    let need = v.needed.max(1);
    let step = bar.size.x / need as f32;
    for i in 0..need {
        let cell = rect(bar.position.x + step * i as f32, bar.position.y, step - 4.0, 14.0);
        pen.round(cell, 7.0, rgb(if i < v.yes { GREEN } else { INK }));
    }
    let mid = y + 128.0;
    if let Some((result, _)) = v.verdict {
        let (text, color) = match result {
            VoteResult::Passed => ("Voted out", 0x8fe57f),
            VoteResult::Failed | VoteResult::TimedOut => ("May stay", YELLOW),
            _ => ("Called off", LILAC),
        };
        pen.text(text, v2(r.center().x, mid + 6.0), display(30.0, rgb(color)));
        return;
    }
    let mut answer = |kind, at: V2, said: Option<bool>| {
        for (yes, dx) in [(true, 0.0), (false, 150.0)] {
            let deed = if yes { Deed::VoteYes } else { Deed::VoteNo };
            let chosen = said == Some(yes);
            let color = rgb(if yes { 0x8fe57f } else { 0xff8f8f });
            let c = at + v2(dx, 0.0);
            let word = s.settings.controls.label(kind, deed);
            // The names of stick buttons are long.
            let long = pen.width(&word, display(14.0, rgb(INK))) + 9.0;
            let half = (long / 2.0).max(13.0);
            if chosen {
                pen.round(
                    rect(c.x - half - 6.0, c.y - 18.0, half * 2.0 + 66.0, 36.0),
                    14.0,
                    rgb(NIGHT),
                );
                glyph(pen, "check", c + v2(half + 44.0, 0.0), 8.0, color, rgb(NIGHT));
            }
            key_cap(pen, c, s, kind, deed, 13.0);
            let style = display(20.0, if said.is_none() || chosen { color } else { rgb(GREY) });
            pen.text(if yes { "Yes" } else { "No" }, c + v2(half + 7.0, 0.0), style.left());
        }
    };
    if hud.couch() {
        for (i, l) in voters.iter().enumerate() {
            let y = y + 124.0 + 38.0 * i as f32;
            let said = v.said.get(&l.slot).copied();
            answer(s.kind_of(l.slot), v2(x + 160.0, y), said);
        }
        for (i, l) in voters.iter().enumerate() {
            let look = hud.roster[&l.id].look;
            badge(pen, v2(x + 42.0, y + 124.0 + 38.0 * i as f32), l.slot, player_color(look), 17.0);
        }
    } else if let Some(l) = voters.first() {
        answer(s.kind_of(l.slot), v2(x + 64.0, mid), v.said.get(&l.slot).copied());
    }
    let left = format!("{:.0} s", v.left.ceil());
    pen.text(&left, v2(r.end().x - 20.0, mid), display(20.0, rgb(LILAC)).right());
    if v.no > 0 {
        let no = format!("{} against", v.no);
        pen.text(&no, v2(r.end().x - 20.0, r.end().y - 16.0), body(15.0, rgb(LILAC)).right());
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
