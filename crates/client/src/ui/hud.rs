//! Overlays during a game: scoreboard strip, kill feed, toasts, banners, own status, results.
//! Nothing here reacts to the mouse; it is all drawn from [`HudState`].

use super::blob::{self, Pose, blob};
use super::cards;
use super::couch;
use super::icons::{damage_glyph, glyph};
use super::kit::*;
use super::state::{BannerKind, HudState, REVEAL_LIFE, ToastKind, Who, stacks};
use super::teams::{emblem, team_color, team_title};
use super::{Ctx, Shared};
use super::{howto, modes, profile, range, talk};
use crate::arena::brush::Brush;
use crate::net::online::Role;
use crate::style::colors;
use crate::style::ink::{corners, dots};
use crate::style::surfaces::runs;
use godot::classes::Control;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::*;

/// Order in the strip and in lists of people: by team and id, so that nobody jumps around.
fn in_strip(hud: &HudState) -> Vec<&RosterEntry> {
    let mut all: Vec<_> = hud.players().collect();
    all.sort_by_key(|r| (r.team, r.id));
    all
}
fn strip_slot(hud: &HudState, id: PlayerId) -> Option<(usize, usize)> {
    let all = in_strip(hud);
    let index = all.iter().position(|r| r.id == id)?;
    Some((index, all.len()))
}

fn slot_rect(index: usize, n: usize) -> Rect2 {
    let gap = 10.0;
    let w = ((W - 60.0) / n as f32 - gap).min(262.0);
    let left = (W - n as f32 * (w + gap) + gap) / 2.0;
    rect(left + index as f32 * (w + gap), 14.0, w, 62.0)
}

/// Height of all that belongs to it, cards included.
const STRIP: f32 = 124.0;

/// Where a player's cards are in the strip: the destination of cards that were just picked.
pub fn cards_spot(hud: &HudState, id: PlayerId) -> V2 {
    strip_slot(hud, id).map_or(v2(W / 2.0, 0.0), |(i, n)| {
        let r = slot_rect(i, n);
        v2(r.center().x, r.end().y + 18.0)
    })
}

/// Good news, on top of everything.
pub fn build_party(ctx: &Ctx, root: &Gd<Control>) {
    let c = ctx.clone();
    let mut stages = profile::Stages::new();
    sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
        let s = c.shared.borrow();
        if s.extra.unlocks.is_empty() {
            stages.clear();
        } else if !s.hud.as_ref().is_some_and(|h| h.picking_fullscreen()) {
            profile::celebrate(pen, &s, &mut stages);
        }
    });
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> Gd<Control> {
    let all = layer(root);
    let c = ctx.clone();
    sketch(ctx, &all, rect(0.0, 0.0, W, H), move |pen| {
        let shared = c.shared.borrow();
        let picks = |h: &HudState| h.picking_fullscreen() || h.waiting_for_picks();
        if shared.hud.as_ref().is_some_and(|h| h.result.is_none() && picks(h)) {
            pen.shade(0.78);
        }
    });
    let (c, d) = (ctx.clone(), ctx.clone());
    let shown = move || c.shared.borrow().hud.as_ref().is_some_and(|h| h.result.is_none());
    still(ctx, &all, rect(0.0, 0.0, W, STRIP), shown, move |pen| {
        if let Some(hud) = &d.shared.borrow().hud {
            strip(pen, hud);
        }
    });
    let c = ctx.clone();
    sketch(ctx, &all, rect(0.0, 0.0, W, H), move |pen| {
        let shared = c.shared.borrow();
        if let Some(hud) = &shared.hud {
            draw(pen, &shared, hud);
        }
    });
    all
}

fn draw(pen: &mut Pen, s: &Shared, hud: &HudState) {
    if let Some(result) = &hud.result {
        pen.shade(0.76 * smooth(result.age as f32 * 3.0));
        match_result(pen, s, hud);
        toasts(pen, s, hud);
        talk::log(pen, s, hud);
        talk::menus(pen, s, hud);
        return;
    }
    let choosing = hud.picking_fullscreen();
    let waiting = hud.waiting_for_picks();
    if !waiting && !choosing {
        reveals(pen, hud);
        kill_feed(pen, hud);
    }
    if !(choosing && hud.couch()) {
        toasts(pen, s, hud);
        room_chip(pen, s, hud);
        talk::log(pen, s, hud);
    }
    talk::vote(pen, s, hud);
    if waiting {
        waiting_view(pen, hud);
        talk::menus(pen, s, hud);
    } else if choosing {
        if hud.couch() {
            couch::picks(pen, s, hud);
        }
        picking_status(pen, hud);
    } else {
        if s.couch() {
            couch::panels(pen, s, hud);
        } else {
            status(pen, hud);
        }
        if hud.watching() {
            spectating(pen, s, hud);
        }
        modes::alarm(pen, hud);
        notices(pen, s, hud);
        banner(pen, hud);
        talk::menus(pen, s, hud);
    }
    if let Some(range) = &s.extra.range {
        range::readout(pen, s, range);
    }
    if let Some(coach) = s.extra.coach.as_ref().filter(|_| !s.covered) {
        howto::coach(pen, s, coach);
    }
}

// ---------------------------------------------------------------- scoreboard strip

fn strip(pen: &mut Pen, hud: &HudState) {
    let all = in_strip(hud);
    let n = all.len();
    let fighting = matches!(hud.phase.phase, Phase::Playing | Phase::RoundEnd);
    for (i, r) in all.into_iter().enumerate() {
        let dead = fighting && !hud.states.is_empty() && !hud.alive(r.id);
        pen.faded(if dead { 0.6 } else { 1.0 }, |pen| {
            slot(pen, hud, r, slot_rect(i, n), dead);
        });
    }
}

fn slot(pen: &mut Pen, hud: &HudState, r: &RosterEntry, area: Rect2, dead: bool) {
    let you = hud.is_local(r.id);
    let color = blob::player_color(r.look);
    let match_point = hud.match_point(r);
    let (pos, size) = (area.position, area.size);

    let glow = 0.55 + 0.45 * (time() * 5.0).sin();
    if match_point && r.team.is_none() {
        pen.round(area.grow(8.0), 24.0, rgb(YELLOW).with_alpha(glow.max(0.15)));
    }
    let (rim, width) = if you { (rgb(YELLOW), 5.0) } else { (rgb(PAPER), 3.0) };
    pen.glass_rim(area, rim, width);
    let back = r.team.map_or(color, team_color);
    pen.portrait_plate(rect(pos.x + 2.0, pos.y + 2.0, 60.0, size.y - 4.0), back);
    if hud.round_winner == Some(r.side()) {
        let hop = (time() * 7.0).sin().abs() * 6.0;
        glyph(pen, "crown", pos + v2(size.x - 25.0, 47.0 - hop), 12.0, rgb(YELLOW), rgb(INK));
    }
    let pose = Pose { dead, ..Default::default() };
    blob(pen, pos + v2(34.0, 34.0), 21.0, r.look, pose);
    if let Some(slot) = seat_of(hud, r.id) {
        couch::badge(pen, pos + v2(17.0, 53.0), slot, color, 14.0);
    }
    if let Some(team) = r.team {
        emblem(pen, pos + v2(52.0, 52.0), 8.5, team);
    }
    modes::on_slot(pen, hud, r, area);

    let x = pos.x + 64.0;
    let tag = r.bot as u8 as f32 * 36.0;
    let name = stencil(23.0, rgb(if you { YELLOW } else { PAPER })).left();
    pen.text_fit(&r.name, v2(x + 4.0, pos.y + 21.0), size.x - 82.0 - tag, name);
    if r.bot {
        let t = rect(area.end().x - 43.0, pos.y + 12.0, 33.0, 17.0);
        pen.fill(t, rgb(PAPER_EDGE));
        pen.text("BOT", t.center(), display(13.0, rgb(INK)));
    }
    if let Some(level) = r.bot_level {
        let at = v2(area.end().x - 26.0, pos.y + 34.0);
        tier_dots(pen, at, level);
    }
    // One pip per round needed to win. Teams have theirs below.
    let need = if r.team.is_some() { 0 } else { hud.settings.points_to_win.max(1) };
    if r.team.is_some() {
        let line = format!("{} KO", r.kills);
        pen.text(&line, v2(x, pos.y + 45.0), body(16.0, rgb(QUIET)).left());
    }
    let size = v2(size.x - if hud.lives(r.id).is_some() { 80.0 } else { 0.0 }, size.y);
    let step = ((size.x - 80.0) / need as f32).min(20.0);
    let won = if match_point { rgb(YELLOW) } else { color };
    pen.tally(v2(x - 2.0, pos.y + 45.0), step, r.score, need, won);
    // Cards
    let size = area.size;
    let owned = stacks(&r.cards);
    let (chip, gap) = (25.0, 4.0);
    let fits = (((size.x - 10.0) / (chip + gap)) as usize).max(1);
    let shown = if owned.len() > fits { fits - 1 } else { owned.len() };
    let total = shown + (owned.len() > shown) as usize;
    let left = area.center().x - (total as f32 * (chip + gap) - gap) / 2.0 + chip / 2.0;
    for (i, &(id, count)) in owned.iter().take(shown).enumerate() {
        let at = v2(left + i as f32 * (chip + gap), area.end().y + 19.0);
        cards::chip(pen, id, at, chip, count);
    }
    if owned.len() > shown {
        let at = v2(left + shown as f32 * (chip + gap), area.end().y + 19.0);
        let style = display(17.0, rgb(PAPER)).outline(3.0);
        pen.text(&format!("+{}", owned.len() - shown), at, style);
    }
}

/// The seat of a local player, if there are several.
fn seat_of(hud: &HudState, id: PlayerId) -> Option<usize> {
    hud.locals.iter().find(|l| l.id == id && hud.couch()).map(|l| l.slot)
}

/// What people just picked, hanging below their entry.
fn reveals(pen: &mut Pen, hud: &HudState) {
    // Below the plates of the teams, and the word about the hill.
    let hill = hud.setup.mode == Mode::KingOfTheHill;
    let down = if hud.setup.teams == 0 {
        44.0
    } else if hill {
        152.0
    } else {
        106.0
    };
    for reveal in &hud.reveals {
        let spot = cards_spot(hud, reveal.id);
        // Neighbours with long names need two rows.
        let (index, n) = strip_slot(hud, reveal.id).unwrap_or((0, 1));
        let down = down + if n > 5 { (index % 2) as f32 * 50.0 } else { 0.0 };
        let (age, left) = (reveal.age as f32, (REVEAL_LIFE - reveal.age) as f32);
        let grow = back_out(age / 0.3).min(smooth(left / 0.25)).max(0.0);
        let name = cards::card_name(reveal.card).to_uppercase();
        let style = stencil(23.0, rgb(INK)).left();
        let w = pen.width(&name, style) + 66.0;
        // Narrow entries sit close to the edge of the screen.
        let x = spot.x.clamp(w / 2.0 + 10.0, W - w / 2.0 - 10.0);
        let y = spot.y + down;
        // Who knocked out whom is news by now.
        let rows = hud.feed.len() as f32 * 46.0;
        if rows > 0.0 && x + w / 2.0 > W - 400.0 && y + 22.0 > 133.0 && y - 22.0 < 133.0 + rows {
            continue;
        }
        pen.at(v2(x, y), 0.0, v2(grow, grow), |pen| {
            let r = rect(-w / 2.0, -22.0, w, 44.0);
            pen.note(r, rgb(PAPER));
            cards::chip(pen, reveal.card, v2(-w / 2.0 + 25.0, 0.0), 32.0, 1);
            pen.text(&name, v2(-w / 2.0 + 50.0, 0.0), style);
        });
    }
}

// ---------------------------------------------------------------- feed and toasts

/// Slides in from `from` pixels away, and fades out.
fn come_and_go(age: f32, left: f32, from: f32) -> (f32, f32) {
    (from * (1.0 - back_out(age / 0.28)), smooth(left / 0.4).min(smooth(age / 0.12)))
}

fn kill_feed(pen: &mut Pen, hud: &HudState) {
    // With a couch, votes are below it.
    let most = if hud.couch() && hud.social.vote.is_some() { 4 } else { usize::MAX };
    // The scores of three teams or more reach over there.
    let top = if hud.settings.teams > 2 { 178.0 } else { 152.0 };
    for (i, k) in hud.feed.iter().rev().take(most).enumerate() {
        let (dx, alpha) = come_and_go(k.age as f32, 6.0 - k.age as f32, 120.0);
        let y = top + i as f32 * 46.0;
        let style = display(21.0, rgb(PAPER)).left();
        let involved = |w: &Who| hud.is_local(w.id);
        let mine = involved(&k.victim) || k.killer.as_ref().is_some_and(involved);
        let victim_w = pen.width(&k.victim.name, style);
        let killer_w = k.killer.as_ref().map_or(0.0, |w| pen.width(&w.name, style) + 42.0);
        let w = killer_w + 56.0 + 34.0 + victim_w + 22.0;
        pen.faded(alpha, |pen| {
            let r = rect(W - 20.0 - w + dx, y - 19.0, w, 38.0);
            let rim = if mine { YELLOW } else { PAPER };
            pen.glass_rim(r, rgb(rim), if mine { 4.0 } else { 2.5 });
            let mut x = r.position.x + 12.0;
            // With teams, their colours and emblems.
            let name = |w: &Who| {
                let own = blob::player_color(w.look);
                let color = w.team.map_or(own, team_color);
                Text { color: mix(color, Color::WHITE, 0.35), ..style }
            };
            let sign = |pen: &mut Pen, w: &Who, at: V2| {
                if let Some(t) = w.team {
                    emblem(pen, at + v2(-9.0, 10.0), 5.5, t);
                }
            };
            if let Some(who) = &k.killer {
                blob(
                    pen,
                    v2(x + 14.0, y),
                    13.0,
                    PlayerLook { hat: 0, ..who.look },
                    Pose::default(),
                );
                sign(pen, who, v2(x + 14.0, y));
                pen.text(&who.name, v2(x + 34.0, y), name(who));
                x += killer_w;
            }
            let (icon, color) = damage_glyph(k.cause);
            glyph(pen, icon, v2(x + 22.0, y), 13.0, rgb(color), rgb(INK));
            x += 50.0;
            let dead = Pose { dead: true, ..Default::default() };
            blob(pen, v2(x + 12.0, y), 13.0, PlayerLook { hat: 0, ..k.victim.look }, dead);
            sign(pen, &k.victim, v2(x + 12.0, y));
            pen.text(&k.victim.name, v2(x + 32.0, y), name(&k.victim));
        });
    }
}

fn toasts(pen: &mut Pen, s: &Shared, hud: &HudState) {
    // On the practice range, the numbers are there.
    let top = if s.extra.range.is_some() { 160.0 + 142.0 * hud.locals.len() as f32 } else { 133.0 };
    for (i, t) in hud.toasts.iter().enumerate() {
        let (dx, alpha) = come_and_go(t.age as f32, (t.life - t.age) as f32, -160.0);
        let y = top + 19.0 + i as f32 * 54.0;
        let text = body(24.0, rgb(PAPER)).left();
        let name = display(24.0, rgb(PAPER)).left();
        let name_w = t.who.as_ref().map_or(0.0, |w| pen.width(&w.name, name) + 8.0);
        let w = 60.0 + name_w + pen.width(&t.text, text) + 20.0;
        let (icon, color) = match t.kind {
            ToastKind::Join => ("plus", GREEN),
            ToastKind::Leave => ("cross", GREY),
            ToastKind::Info => ("star", BLUE),
            ToastKind::Life => ("life", YELLOW),
            ToastKind::Cards => ("cards", ORANGE),
            ToastKind::Rules => ("crown", YELLOW),
        };
        pen.faded(alpha, |pen| {
            let r = rect(20.0 + dx, y - 22.0, w, 44.0);
            pen.toast(r, rgb(color));
            let at = v2(r.position.x + 32.0, y);
            match &t.who {
                Some(who) => {
                    let dead = t.kind == ToastKind::Leave;
                    blob(pen, at, 15.0, who.look, Pose { dead, ..Default::default() });
                    let color = mix(blob::player_color(who.look), Color::WHITE, 0.35);
                    pen.text(&who.name, at + v2(26.0, 0.0), Text { color, ..name });
                }
                None => glyph(pen, icon, at, 15.0, rgb(color), rgb(INK)),
            }
            pen.text(&t.text, at + v2(26.0 + name_w, 0.0), text);
        });
    }
}

// ---------------------------------------------------------------- corners

fn room_chip(pen: &mut Pen, s: &Shared, hud: &HudState) {
    // Between fights, tell whoever is watching how easy it is.
    let quiet = hud.phase.phase != Phase::Playing;
    let invite = quiet && s.free_pads && s.seats.len() < crate::couch::SEATS;
    if s.couch() {
        // The corners are taken; so is the middle, while people choose their cards.
        if hud.phase.phase == Phase::CardPick {
            return;
        }
        let ticket = super::online::ticket(s).map(|(title, more)| match s.online.role {
            Role::Guest => more,
            _ => title,
        });
        let text = match &ticket {
            _ if s.offline => "OFFLINE",
            Some(text) => text,
            None => &hud.room.code,
        };
        let style = display(20.0, rgb(if s.offline { QUIET } else { YELLOW }));
        let w = pen.width(text, style).max(80.0) + 50.0;
        let r = rect(W / 2.0 - w / 2.0, H - 48.0, w, 34.0);
        pen.glass(r, 14.0);
        pen.text(text, r.center(), style);
        if invite {
            let at = v2(W / 2.0, H - 68.0);
            pen.text("PRESS A TO JOIN", at, display(23.0, rgb(PAPER)).outline(4.0));
        }
        return;
    }
    if invite {
        let r = rect(W - 20.0 - 230.0, H - 170.0, 230.0, 42.0);
        pen.glass(r, 16.0);
        let icon = r.position + v2(30.0, 21.0);
        couch::device_glyph(pen, icon, 12.0, crate::couch::Device::Pad(0), rgb(GREEN));
        let at = r.position + v2(54.0, 21.0);
        pen.text("PRESS A TO JOIN", at, display(22.0, rgb(PAPER)).left());
    }
    let humans = hud.roster.values().filter(|r| !r.bot).count();
    if s.offline {
        let r = rect(W - 20.0 - 170.0, H - 20.0 - 42.0, 170.0, 42.0);
        pen.glass(r, 16.0);
        pen.text("OFFLINE", r.center(), display(21.0, rgb(QUIET)));
        return;
    }
    let ticket = super::online::ticket(s);
    let hint = match &ticket {
        Some((_, more)) if !more.is_empty() => more,
        _ if humans < 2 => "Tell your friends the code: they drop right in",
        _ => "",
    };
    let (w, h) = (366.0, if hint.is_empty() { 58.0 } else { 98.0 });
    let r = rect(W - 20.0 - w, H - 20.0 - h, w, h);
    pen.glass(r, 18.0);
    let y = r.position.y + 29.0;
    let x = r.position.x + 18.0;
    // The code is what people are asked for: a ticket.
    let paper = rect(r.position.x - 4.0, r.position.y - 3.0, 168.0, 63.0);
    pen.round(paper, 0.0, rgb(PAPER));
    match &ticket {
        None => {
            pen.text("ROOM", v2(x - 6.0, y), body(19.0, rgb(INK)).left());
            pen.text(&hud.room.code, v2(x + 40.0, y), stencil(37.0, rgb(INK)).left());
        }
        Some((title, _)) => {
            let at = v2(paper.center().x, y);
            pen.text_fit(title, at, paper.size.x - 16.0, stencil(33.0, rgb(INK)));
        }
    }
    glyph(pen, "people", v2(x + 174.0, y), 11.0, rgb(QUIET), rgb(INK));
    let count = format!("{}/{}", hud.players().count(), hud.room.max_players);
    pen.text(&count, v2(x + 192.0, y), display(21.0, rgb(PAPER)).left());
    let watching = hud.spectators().count();
    if watching > 0 {
        let at = r.position + v2(r.size.x - 40.0, -24.0);
        pen.glass(rect(at.x - 34.0, at.y - 18.0, 74.0, 36.0), 14.0);
        glyph(pen, "eye", at - v2(12.0, 0.0), 10.0, rgb(QUIET), rgb(INK));
        pen.text(&watching.to_string(), at + v2(10.0, 0.0), display(21.0, rgb(PAPER)).left());
    }
    if let Some(ping) = s.ping {
        let color = rgb(if ping < 80 {
            GREEN
        } else if ping < 160 {
            YELLOW
        } else {
            RED
        });
        for i in 0..3 {
            let on = i == 0 || (i == 1 && ping < 160) || (i == 2 && ping < 80);
            let h = 7.0 + 5.0 * i as f32;
            let bar = rect(x + 244.0 + i as f32 * 7.0, y + 8.0 - h, 5.0, h);
            pen.fill(bar, if on { color } else { rgb(DIM) });
        }
        pen.text(&format!("{ping} ms"), v2(r.end().x - 14.0, y), body(20.0, color).right());
    }
    if !hint.is_empty() {
        pen.text(hint, v2(r.center().x, y + 46.0), body(19.0, rgb(PAPER)));
    }
}

/// Where somebody who watches can click to play.
pub fn join_rect() -> Rect2 {
    rect(W / 2.0 + 20.0, H - 92.0, 290.0, 58.0)
}

/// Nobody here plays: says so, and how to change that.
fn spectating(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let r = rect(W / 2.0 - 330.0, H - 104.0, 660.0, 82.0);
    pen.glass(r, 26.0);
    let y = r.center().y;
    let blink = 0.6 + 0.4 * (time() * 2.5).sin();
    pen.stamp("eye", v2(r.position.x + 46.0, y), 31.0, rgb(INK), rgb(PAPER_EDGE));
    pen.text("SPECTATING", v2(r.position.x + 96.0, y), stencil(38.0, rgb(PAPER)).left());
    let dot = v2(r.position.x + 308.0, y);
    pen.fill(Rect2::new(dot - v2(7.0, 7.0), v2(14.0, 14.0)), rgb(RED).with_alpha(blink));
    let coming = hud.locals.iter().any(|l| l.changing == Some(false));
    let button = join_rect();
    if coming {
        pen.text("You are in next round", button.center(), body(27.0, rgb(YELLOW)));
        return;
    }
    let hot = button.contains_point(pen.mouse()) && !nav();
    pen.note(button, rgb(if hot { GREEN } else { GO }));
    let kind = hud.locals.first().map_or(crate::controls::Kind::Keyboard, |l| s.kind_of(l.slot));
    let cap = button.position + v2(48.0, 27.0);
    couch::key_cap(pen, cap, s, kind, crate::controls::Deed::Jump, 14.0);
    let at = button.position + v2(98.0, 27.0);
    pen.text_fit("JOIN THE GAME", at, 180.0, label_style(28.0).left());
}

fn status(pen: &mut Pen, hud: &HudState) {
    let Some(me) = hud.locals.first().and_then(|l| hud.states.get(&l.id)).filter(|p| p.alive())
    else {
        return;
    };
    let r = rect(20.0, H - 20.0 - 78.0, 372.0, 78.0);
    pen.glass(r, 20.0);
    let (x, y) = (r.position.x + 16.0, r.position.y);

    let share = clamp01(me.hp as f32 / me.max_hp.max(1) as f32);
    let color = if share > 0.55 {
        rgb(GREEN)
    } else if share > 0.28 {
        rgb(YELLOW)
    } else {
        rgb(RED)
    };
    let bar = rect(x, y + 11.0, 262.0, 28.0);
    pen.progress(bar, share, color, 4);
    let hp = format!("{} / {}", me.hp, me.max_hp);
    pen.text(&hp, bar.center(), stencil(20.0, rgb(PAPER_WHITE)).outline(4.0));

    // Bullets, or the progress of reloading.
    if !me.reload.is_zero() || me.ammo == 0 {
        let bar = rect(x, y + 48.0, 262.0, 18.0);
        pen.progress(bar, 1.0 - me.reload.get(), rgb(ORANGE), 1);
        pen.text("RELOADING", bar.center(), display(15.0, rgb(PAPER)).outline(3.0));
    } else {
        let max = me.max_ammo.max(1);
        let step = (262.0 / max as f32).min(24.0);
        for i in 0..max {
            let c = rgb(if i < me.ammo { PAPER } else { DIM });
            let b = rect(x + i as f32 * step, y + 46.0, (step - 4.0).max(2.0), 18.0);
            pen.round(b, 5.0, c);
        }
    }

    let c = v2(r.end().x - 45.0, r.center().y);
    let left = me.pulse_cooldown.get();
    pen.circle(c, 29.0, rgb(INK));
    if me.pulse_cooldown.is_zero() {
        pen.circle(c, 25.0 + (time() * 4.0).sin(), rgb(BLUE));
        glyph(pen, "pulse", c, 16.0, Color::WHITE, rgb(BLUE));
    } else {
        glyph(pen, "pulse", c, 14.0, rgb(DIM), rgb(INK));
        pen.arc(c, 25.0, -PI / 2.0, -PI / 2.0 + TAU * (1.0 - left), 6.0, rgb(BLUE));
    }
}

/// Pills at the bottom and top that explain the situation.
fn notices(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let below = modes::bar(pen, hud);
    let mut pill = |text: &str, at: V2, icon: &str, color: u32| {
        pen.plaque(at, 54.0, icon, &text.to_uppercase(), rgb(color));
    };
    let only = hud.locals.first().filter(|_| !s.couch());
    if s.seats.iter().any(|x| x.lost.is_some()) && !s.couch() {
        pill("Reconnect your controller", v2(W / 2.0, H - 54.0), "bolt", RED);
    } else if let Some((text, l)) = only.and_then(|l| Some((hud.sidelined(l)?, l))) {
        let soon = l.respawning().map(|s| format!("Back in {s:.1}"));
        let text = soon.as_deref().unwrap_or(text);
        pill(text, v2(W / 2.0, H - 54.0), "eye", PAPER_EDGE);
    } else if let Some(true) = only.and_then(|l| l.changing) {
        pill("You will watch after this round", v2(W / 2.0, H - 54.0), "eye", PAPER_EDGE);
    }
    let top = v2(W / 2.0, below.max(118.0) + 34.0);
    if let Some(names) = hud.on_hold() {
        let text = match names.as_slice() {
            [] => "On hold: waiting for another player".to_string(),
            names => format!("On hold: waiting for {} to come back", names.join(" or ")),
        };
        pill(&text, top, "clock", ORANGE);
    } else if hud.phase.phase == Phase::Warmup && !s.covered && s.extra.coach.is_none() {
        let few = hud.players().count() < 2;
        let text = if few { "Warm-up: waiting for a second blob" } else { "Warm-up" };
        pill(text, top, "clock", ORANGE);
    } else if hud.sudden_death
        && !matches!(&hud.banner, Some(b) if b.kind == BannerKind::SuddenDeath)
    {
        pill("SUDDEN DEATH", top, "skull", RED);
    }
}

// ---------------------------------------------------------------- banners

/// A band across the screen, `t` = 0..1 how far it has opened.
fn band(pen: &mut Pen, y: f32, h: f32, t: f32, color: Color) {
    let h = h * back_out(t).max(0.0);
    let slant = 24.0;
    let shape = |grow: f32| {
        let h = h / 2.0 + grow;
        [v2(0.0, y - h + slant), v2(W, y - h - slant), v2(W, y + h - slant), v2(0.0, y + h + slant)]
    };
    // A strip torn off a roll: a rim of paper, ink, and the colour with dots.
    let mut b = Brush::default();
    b.poly(&shape(12.0), rgb(INK));
    b.rough(&shape(7.0), 5.0, 3, rgb(PAPER));
    b.poly(&shape(0.0), rgb(INK));
    b.rough(&shape(-4.0), 4.0, 5, color);
    pen.mesh(&b);
}

fn shout(size: f32) -> Text {
    display(size, rgb(PAPER_WHITE)).outline(6.0 + size * 0.05)
}

fn banner(pen: &mut Pen, hud: &HudState) {
    let Some(b) = hud.banner.as_ref().filter(|b| b.age >= 0.0) else { return };
    let (age, left) = (b.age as f32, (b.life - b.age) as f32);
    let open = smooth(age / 0.22).min(smooth(left / 0.25));
    match &b.kind {
        BannerKind::Round => {
            let left = hud.phase_left.unwrap_or(0.0) as f32;
            let title = format!("ROUND {}", hud.phase.round);
            let pop = back_out(age / 0.35);
            pen.at(v2(W / 2.0, 330.0), -0.02, v2(pop, pop), |pen| {
                pen.text(&title, V2::ZERO, shout(110.0));
                let goal = format!("{} - first to {}", hud.map, hud.settings.points_to_win);
                let style = stencil(32.0, rgb(INK));
                let w = pen.width(&goal, style) + 44.0;
                pen.note(rect(-w / 2.0, 62.0, w, 48.0), rgb(YELLOW));
                pen.text(&goal, v2(0.0, 86.0), style);
            });
            modes::intro(pen, hud, age);
            if left > 0.0 && left <= 3.0 {
                let digit = left.ceil();
                let part = digit - left;
                let k = 0.6 + 0.4 * back_out(part / 0.25) + 0.12 * part;
                let color = rgb([RED, YELLOW, PAPER_WHITE][(digit as usize).clamp(1, 3) - 1]);
                pen.faded(1.0 - smooth((part - 0.75) / 0.25), |pen| {
                    pen.at(v2(W / 2.0, 560.0), 0.0, v2(k, k), |pen| {
                        pen.text(&format!("{digit}"), V2::ZERO, Text { color, ..shout(230.0) });
                    });
                });
            }
        }
        BannerKind::Tumble => {
            let k = back_out(age / 0.2) + age * 0.25;
            pen.faded(smooth(left / 0.35), |pen| {
                pen.at(v2(W / 2.0, 480.0), -0.05, v2(k, k), |pen| {
                    pen.text("TUMBLE!", V2::ZERO, Text { color: rgb(YELLOW), ..shout(210.0) });
                });
            });
        }
        BannerKind::RoundWon { who, match_point } => {
            let color = blob::player_color(who.look);
            let y = 420.0;
            band(pen, y, 190.0, open, color.darkened(0.12));
            let text = if hud.is_you(who.id) {
                "YOU WIN THE ROUND!".to_string()
            } else {
                format!("{} wins the round!", who.name)
            };
            pen.faded(open, |pen| {
                let style = shout(92.0);
                let w = pen.width(&text, style).min(1400.0);
                let slide = (1.0 - smooth(age / 0.35)) * -300.0;
                let hop = (age * 7.0).sin().abs();
                let at = v2(W / 2.0 - w / 2.0 - 60.0 + slide, y - hop * 30.0);
                let pose = Pose { squash: 0.9 + 0.15 * hop, ..Default::default() };
                blob(pen, at, 74.0, who.look, pose);
                pen.at(v2(W / 2.0 + 60.0 - slide, y), -0.025, V2::ONE, |pen| {
                    pen.text_fit(&text, V2::ZERO, 1400.0, style);
                });
                if *match_point {
                    let k = back_out((age - 0.45) / 0.3).max(0.0);
                    pen.at(v2(W / 2.0, y + 150.0), -0.025, v2(k, k), |pen| {
                        pen.note(rect(-190.0, -34.0, 380.0, 68.0), rgb(YELLOW));
                        pen.text("MATCH POINT", V2::ZERO, stencil(38.0, rgb(INK)));
                    });
                }
            });
        }
        BannerKind::TeamWon { team, ours, match_point } => {
            let y = 420.0;
            band(pen, y, 190.0, open, team_color(*team).darkened(0.2));
            pen.faded(open, |pen| {
                let slide = (1.0 - smooth(age / 0.35)) * -300.0;
                let text = if *ours && !hud.couch() {
                    "YOUR TEAM WINS THE ROUND!".to_string()
                } else {
                    format!("TEAM {} WINS THE ROUND!", team_title(*team))
                };
                let style = shout(78.0);
                let w = pen.width(&text, style).min(1300.0);
                emblem(pen, v2(W / 2.0 - w / 2.0 - 90.0 + slide, y + 30.0), 44.0, *team);
                pen.at(v2(W / 2.0 - slide, y + 34.0), -0.025, V2::ONE, |pen| {
                    pen.text_fit(&text, V2::ZERO, 1300.0, style);
                });
                modes::lineup(pen, hud, *team, v2(W / 2.0, y - 66.0), 44.0, age);
                if *match_point {
                    let k = back_out((age - 0.45) / 0.3).max(0.0);
                    pen.at(v2(W / 2.0, y + 156.0), -0.025, v2(k, k), |pen| {
                        pen.note(rect(-190.0, -34.0, 380.0, 68.0), rgb(YELLOW));
                        pen.text("MATCH POINT", V2::ZERO, stencil(38.0, rgb(INK)));
                    });
                }
            });
        }
        BannerKind::Draw => {
            band(pen, 420.0, 170.0, open, rgb(PLAIN));
            pen.faded(open, |pen| {
                pen.text("DRAW!", v2(W / 2.0, 400.0), shout(110.0));
                let line = "Nobody left to be proud of it";
                pen.text(line, v2(W / 2.0, 476.0), body(28.0, rgb(PAPER)));
            });
        }
        BannerKind::SuddenDeath => {
            // The fight goes on: stay near the top.
            let y = 232.0;
            band(pen, y, 128.0, open, rgb(RED));
            pen.faded(open, |pen| {
                let k = 1.0 + 0.03 * (age * 16.0).sin();
                pen.at(v2(W / 2.0, y - 12.0), -0.025, v2(k, k), |pen| {
                    pen.text("SUDDEN DEATH", V2::ZERO, shout(84.0));
                    for x in [-412.0, 412.0] {
                        glyph(pen, "skull", v2(x, 0.0), 44.0, rgb(INK), rgb(INK));
                        glyph(pen, "skull", v2(x, 0.0), 38.0, rgb(PAPER), rgb(INK));
                    }
                });
                pen.text("Stay inside!", v2(W / 2.0, y + 44.0), body(26.0, rgb(PAPER)));
            });
        }
    }
}

// ---------------------------------------------------------------- waiting for others to pick

/// While you choose: how the others are doing, along the bottom.
fn picking_status(pen: &mut Pen, hud: &HudState) {
    let others: Vec<_> = hud.pickers.iter().filter(|p| !hud.is_local(p.id)).collect();
    if others.is_empty() {
        return;
    }
    let step = 190.0;
    let left = W / 2.0 - step * (others.len() - 1) as f32 / 2.0;
    for (i, p) in others.iter().enumerate() {
        let Some(r) = hud.roster.get(&p.id) else { continue };
        let at = v2(left + i as f32 * step, 1006.0);
        pen.glass(rect(at.x - 85.0, at.y - 36.0, 170.0, 72.0), 20.0);
        blob(pen, at - v2(48.0, -4.0), 22.0, r.look, Pose::default());
        pen.text_fit(&r.name, at + v2(-18.0, -15.0), 92.0, stencil(21.0, rgb(PAPER)).left());
        match p.picked {
            Some((card, ..)) => cards::chip(pen, card, at + v2(0.0, 14.0), 30.0, 1),
            None => thinking(pen, at + v2(6.0, 14.0), 5.0),
        }
    }
}

fn thinking(pen: &mut Pen, at: V2, r: f32) {
    for i in 0..3 {
        let k = (time() * 6.0 - i as f32 * 0.9).sin().max(0.0);
        let p = at + v2(i as f32 * r * 3.0, -k * r);
        let r = r * (0.75 + 0.25 * k);
        pen.fill(Rect2::new(p - v2(r, r), v2(r, r) * 2.0), mix(rgb(GREY), rgb(PAPER), k));
    }
}

fn waiting_view(pen: &mut Pen, hud: &HudState) {
    let left = hud.pickers.iter().filter(|p| p.picked.is_none()).count();
    let mine = hud.pickers.iter().any(|p| hud.is_local(p.id));
    let winner = match hud.round_winner {
        Some(Side::Player(id)) if hud.is_local(id) && hud.couch() => hud.roster.get(&id),
        _ => None,
    };
    let title = if left == 0 {
        "Everyone is ready!".to_string()
    } else if mine {
        "Waiting for the others".to_string()
    } else if let Some(winner) = winner {
        format!("{} won! The others get stronger...", winner.name)
    } else if let Some(Side::Team(t)) = hud.round_winner {
        format!("Team {} won! The others get stronger...", super::teams::team(t).name)
    } else if hud.couch() || hud.watching() {
        "The others get stronger...".to_string()
    } else {
        "You won! The others get stronger...".to_string()
    };
    pen.text(&title, v2(W / 2.0, 206.0), shout(60.0));
    if let Some(t) = hud.phase_left.filter(|_| left > 0) {
        let line = format!("{left} still choosing, {:.0} s left", t.ceil());
        pen.text(&line, v2(W / 2.0, 268.0), body(30.0, rgb(PAPER)));
    }
    let n = hud.pickers.len();
    let k = (1720.0 / (n as f32 * 290.0)).min(1.0);
    let step = 290.0 * k;
    for (i, p) in hud.pickers.iter().enumerate() {
        let Some(r) = hud.roster.get(&p.id) else { continue };
        let x = W / 2.0 + (i as f32 - (n - 1) as f32 / 2.0) * step;
        pen.at(v2(x, 640.0), 0.0, v2(k, k), |pen| {
            let done = p.picked.is_some();
            let sway = if done { 0.0 } else { (time() * 2.0 + i as f32).sin() };
            let small = 0.62;
            pen.at(v2(0.0, -40.0 + sway * 6.0), sway * 0.025, v2(small, small), |pen| {
                match p.picked {
                    Some((card, _, age)) => {
                        let owned = r.cards.iter().filter(|&&c| c == card).count();
                        cards::flipping(pen, card, age as f32 / 0.5, 0.0, owned.saturating_sub(1));
                    }
                    None => cards::back(pen),
                }
            });
            blob(pen, v2(-84.0, 184.0), 28.0, r.look, Pose::default());
            pen.text_fit(&r.name, v2(-46.0, 172.0), 160.0, display(26.0, rgb(PAPER)).left());
            match p.picked {
                Some((_, auto, _)) => {
                    let text = if auto { "out of time" } else { "picked" };
                    pen.text(text, v2(-46.0, 201.0), body(20.0, rgb(GOOD)).left());
                }
                None => thinking(pen, v2(-38.0, 202.0), 5.0),
            }
        });
        // The new card travels to its owner's collection.
        if let Some((card, _, age)) = p.picked {
            let t = (age as f32 - 1.3) / 0.55;
            if (0.0..1.0).contains(&t) {
                let from = v2(x, 520.0);
                let at =
                    from.lerp(cards_spot(hud, p.id), smooth(t)) + v2((t * PI).sin() * 60.0, 0.0);
                cards::chip(pen, card, at, 120.0 - 92.0 * t, 1);
            }
        }
    }
}

// ---------------------------------------------------------------- end of the match

fn confetti(pen: &mut Pen, age: f32) {
    for i in 0..110u32 {
        let speed = 150.0 + 170.0 * hash(i * 5 + 1);
        let start = -40.0 - 900.0 * hash(i * 5 + 2);
        let y = start + age * speed;
        // The first shower is dense; later only some pieces come round again.
        let y = if i % 3 == 0 { (y + 60.0).rem_euclid(H + 120.0) - 60.0 } else { y };
        if !(-30.0..H + 30.0).contains(&y) || age * speed < 0.0 {
            continue;
        }
        let sway = (age * (1.5 + hash(i) * 2.0) + i as f32).sin();
        let x = hash(i * 5 + 3) * W + sway * 40.0;
        // Bills, most of them, and some of everybody's colour.
        let color = if i % 3 == 0 { colors::player(i as u8 / 3) } else { rgb(PAPER_EDGE) };
        let turn = (age * (3.0 + 4.0 * hash(i + 77)) + i as f32).cos();
        pen.at(v2(x, y), sway + i as f32, v2(1.0, turn), |pen| {
            pen.fill(rect(-9.0, -6.0, 18.0, 12.0), color);
        });
    }
}

/// A step of the podium: concrete, with a coat of paint on top that ran.
fn block(pen: &mut Pen, r: Rect2, paint: Color) {
    let mut b = Brush::default();
    let bits = [paint.r, paint.g, paint.b].map(|c| (c * 255.0) as u32);
    let seed = bits[0] * 3 + bits[1] * 5 + bits[2] * 7;
    b.rough(&corners(r.grow(4.0)), 2.0, seed, rgb(INK));
    let (light, dark) = (rgb(colors::CONCRETE), rgb(NIGHT));
    b.poly_with(&corners(r), |p| mix(light, dark, clamp01((p.y - r.position.y) / 420.0)));
    // Dots, larger towards the foot.
    let lower = rect(r.position.x, r.position.y + 60.0, r.size.x, (r.size.y - 60.0).max(0.0));
    let deep = lower.size.y / 420.0;
    dots(&mut b, lower.grow(-4.0), 11.0, rgb(INK), |_, y| y * deep * 0.75);
    let coat = 30.0f32.min(r.size.y);
    b.poly(&corners(Rect2::new(r.position, v2(r.size.x, coat))), paint);
    let (left, y) = (r.position.x + 12.0, r.position.y + coat - 2.0);
    let long = (r.size.y - coat - 8.0).clamp(0.0, 54.0);
    runs(&mut b, (v2(left, y), v2(r.end().x - 12.0, y)), 5, (long, 9.0), paint, seed);
    b.poly(&corners(Rect2::new(r.position, v2(r.size.x, 5.0))), rgb(PAPER_WHITE));
    pen.mesh(&b);
}

fn match_result(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let Some(result) = &hud.result else { return };
    let age = result.age as f32;
    if result.cut_short {
        return cut_short(pen, hud, age);
    }
    let Some((winner, _)) = result.rows.first() else { return };

    let (title, color) = if let Some(best) = result.teams.first() {
        let text = if hud.is_ours(Side::Team(best.team)) && !hud.couch() {
            "YOUR TEAM WINS THE MATCH!".to_string()
        } else {
            format!("TEAM {} WINS THE MATCH!", team_title(best.team))
        };
        (text, team_color(best.team))
    } else if hud.is_you(winner.id) {
        ("YOU WIN THE MATCH!".to_string(), rgb(YELLOW))
    } else {
        (format!("{} wins the match!", winner.name), blob::player_color(winner.look))
    };
    // Rays behind the winner
    let stage = v2(520.0, 480.0);
    for i in 0..14 {
        let a = i as f32 / 14.0 * TAU + age * 0.15;
        let (l, r) = (V2::from_angle(a), V2::from_angle(a + TAU / 28.0));
        let reach = 640.0 * smooth(age * 1.5);
        pen.poly(&[stage, stage + l * reach, stage + r * reach], color.with_alpha(0.16));
    }
    confetti(pen, age);
    let pop = back_out(age / 0.4);
    pen.at(v2(W / 2.0, 136.0), -0.015, v2(pop, pop), |pen| {
        pen.text_fit(&title, V2::ZERO, 1600.0, Text { color, ..shout(116.0) });
    });

    let on_teams = !result.teams.is_empty();
    if on_teams {
        team_podium(pen, hud, result, age);
    }
    // Podium: second, first, third
    let base = 930.0;
    let places = [
        (1, 290.0, 250.0, colors::STEEL_LIGHT),
        (0, 520.0, 350.0, YELLOW),
        (2, 750.0, 170.0, colors::RUST),
    ];
    for (place, x, height, metal) in places {
        let Some((who, s)) = result.rows.get(place).filter(|_| !on_teams) else { continue };
        let rise = back_out((age - 0.35 - 0.25 * (2 - place) as f32) / 0.45).max(0.0);
        let h = height * rise;
        if h < 1.0 {
            continue;
        }
        let top = base - h;
        block(pen, rect(x - 108.0, top, 216.0, h), rgb(metal));
        if h > 130.0 {
            let style = stencil((h * 0.42).min(96.0), rgb(PAPER_WHITE)).outline(7.0);
            pen.text(&(place + 1).to_string(), v2(x, top + (h * 0.5).min(98.0)), style);
        }
        let hop =
            if place == 0 { (age * 5.5).sin().abs() } else { (age * 2.2 + x).sin().abs() * 0.25 };
        let r = if place == 0 { 82.0 } else { 62.0 };
        let pose = Pose {
            squash: 0.9 + 0.14 * hop,
            look: v2(0.2, -0.1),
            cheer: (place == 0).then_some(age),
            ..Default::default()
        };
        blob(pen, v2(x, top + 14.0 - r - hop * 40.0), r, who.look, pose);
        if place == 0 && who.look.known().hat == 0 {
            glyph(pen, "crown", v2(x, top - r * 2.05 - hop * 40.0), 34.0, rgb(YELLOW), rgb(INK));
        }
        let name = display(28.0, rgb(PAPER)).outline(4.0);
        let y = base - 24.0;
        pen.text_fit(&who.name, v2(x, y), 196.0, name);
        let _ = s;
    }

    // Standings
    let rows = result.rows.len();
    let recap = rect(960.0, 780.0, 860.0, 188.0);
    let room = if s.extra.summaries.is_empty() { 600.0 } else { 430.0 };
    let step = (room / rows.max(1) as f32).min(84.0);
    let table = rect(960.0, 250.0, 860.0, 84.0 + step * rows as f32);
    let slide = 400.0 * (1.0 - smooth((age - 0.5) / 0.4));
    pen.faded(smooth((age - 0.5) / 0.3), |pen| {
        pen.at(v2(slide, 0.0), 0.0, V2::ONE, |pen| {
            pen.panel(table, 30.0);
            let head = body(20.0, rgb(QUIET));
            let y = table.position.y + 38.0;
            let columns =
                [("ROUNDS", 460.0), ("KILLS", 575.0), ("DEATHS", 675.0), ("DAMAGE", 780.0)];
            for (t, x) in columns {
                pen.text(t, v2(table.position.x + x, y), head);
            }
            for (i, (who, s)) in result.rows.iter().enumerate() {
                let y = table.position.y + 66.0 + step * i as f32;
                let r = rect(table.position.x + 16.0, y, table.size.x - 32.0, step - 8.0);
                let you = hud.is_local(who.id);
                pen.list_row(r, you, Touch::default());
                let (x, y) = (table.position.x, r.center().y);
                match who.team {
                    Some(t) => emblem(pen, v2(x + 48.0, y), 14.0, t),
                    None => {
                        let style = display(28.0, rgb(QUIET));
                        pen.text(&format!("{}", i + 1), v2(x + 48.0, y), style);
                    }
                }
                blob(
                    pen,
                    v2(x + 100.0, y + 3.0),
                    (step * 0.27).min(23.0),
                    who.look,
                    Pose::default(),
                );
                pen.text_fit(&who.name, v2(x + 140.0, y), 260.0, display(28.0, rgb(PAPER)).left());
                if let Some(slot) = seat_of(hud, who.id) {
                    let color = blob::player_color(who.look);
                    couch::badge(pen, v2(x + 84.0, y + 16.0), slot, color, 15.0);
                }
                let values = [s.score as u32, s.kills as u32, s.deaths as u32, s.damage];
                for (j, (v, (_, cx))) in values.iter().zip(columns).enumerate() {
                    let color = if j == 0 { YELLOW } else { PAPER };
                    pen.text(&v.to_string(), v2(x + cx, y), display(28.0, rgb(color)));
                }
            }
        });
    });
    profile::summaries(pen, s, recap, age);
    if let Some(left) = hud.phase_left {
        let text = format!("Next match in {:.0}", left.ceil());
        pen.text(&text, v2(1390.0, 1010.0), display(38.0, rgb(PAPER)).outline(5.0));
    }
}

/// The host has changed something that starts a new match.
fn cut_short(pen: &mut Pen, hud: &HudState, age: f32) {
    let pop = back_out(age / 0.35);
    pen.at(v2(W / 2.0, 430.0), -0.015, v2(pop, pop), |pen| {
        pen.text("NEW RULES!", V2::ZERO, shout(130.0));
        pen.text("The host has changed the game", v2(0.0, 110.0), body(34.0, rgb(QUIET)));
        let mode = super::rules::mode_name(hud.settings.mode);
        let line = format!("Next: {mode} - {}", super::rules::teams_text(hud.settings.teams));
        pen.text(&line, v2(0.0, 190.0), display(48.0, rgb(YELLOW)).outline(6.0));
    });
}

/// One step per team, with everybody on it.
fn team_podium(pen: &mut Pen, hud: &HudState, result: &super::state::MatchResult, age: f32) {
    let base = 930.0;
    let n = result.teams.len();
    let w = (800.0 / n as f32).min(330.0) - 16.0;
    // The best in the middle, or on the left of two.
    let order: &[usize] = match n {
        0 | 1 => &[0],
        2 => &[0, 1],
        3 => &[1, 0, 2],
        _ => &[2, 0, 1, 3],
    };
    for (i, &place) in order.iter().enumerate() {
        let Some(t) = result.teams.get(place) else { continue };
        let x = 500.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * (w + 16.0);
        let height = [330.0, 230.0, 170.0, 130.0][place.min(3)];
        let rise = back_out((age - 0.35 - 0.2 * place as f32) / 0.45).max(0.0);
        let (h, color) = (height * rise, team_color(t.team));
        if h < 1.0 {
            continue;
        }
        let (top, half) = (base - h, w / 2.0);
        block(pen, rect(x - half, top, w, h), color);
        if h > 100.0 {
            emblem(pen, v2(x, top + 78.0), 24.0, t.team);
            let name = display(30.0, rgb(PAPER)).outline(4.0);
            pen.text_fit(&team_title(t.team), v2(x, base - 30.0), w - 20.0, name);
        }
        if h > 180.0 {
            let score = display(64.0, rgb(PAPER)).outline(5.0);
            pen.text(&t.score.to_string(), v2(x, top + 146.0), score);
        }
        let members = result.rows.iter().filter(|r| r.0.team == Some(t.team));
        let members: Vec<_> = members.map(|r| &r.0).collect();
        let per_row = if members.len() > 3 { members.len().div_ceil(2) } else { members.len() };
        let r: f32 = if place == 0 { 44.0 } else { 34.0 };
        let r = r.min(w / per_row.max(1) as f32 / 2.2);
        for (k, who) in members.iter().enumerate() {
            let (col, row) = (k % per_row, k / per_row);
            let hop = (age * if place == 0 { 5.5 } else { 2.0 } + k as f32).sin().abs();
            let up = hop * if place == 0 { 26.0 } else { 5.0 };
            let in_row = (members.len() - row * per_row).min(per_row);
            let dx = (col as f32 - (in_row as f32 - 1.0) / 2.0) * r * 2.2;
            let at = v2(x + dx, top + 4.0 - r - up - row as f32 * r * 2.0);
            blob(pen, at, r, who.look, Pose { squash: 0.9 + 0.14 * hop, ..Default::default() });
            if hud.is_local(who.id) {
                let tip = at - v2(0.0, r + 22.0);
                let arrow = [tip + v2(-10.0, -12.0), tip + v2(10.0, -12.0), tip + v2(0.0, 4.0)];
                pen.poly_outlined(&arrow, rgb(PAPER), 3.0, rgb(INK));
            }
        }
        if place == 0 {
            let rows = members.len().div_ceil(per_row.max(1)) as f32;
            let hop = (age * 5.5).sin().abs() * 26.0;
            let at = v2(x, top - r * 2.0 * rows - 46.0 - hop);
            glyph(pen, "crown", at, 30.0, rgb(YELLOW), rgb(INK));
        }
    }
}

/// How good a bot is, in dots.
pub fn tier_dots(pen: &mut Pen, at: V2, level: BotLevel) {
    let n = level as usize + 1;
    for i in 0..5 {
        let c = if i < n { rgb(super::rules::level_color(level)) } else { rgb(NIGHT) };
        pen.circle(at + v2((i as f32 - 2.0) * 6.6, 0.0), 2.6, c);
    }
}
/// BOT, and which kind.
pub fn tier_tag(pen: &mut Pen, at: V2, level: Option<BotLevel>) {
    let (name, color) = level
        .map_or(("BOT", PANEL_HI), |l| (super::rules::level_name(l), super::rules::level_color(l)));
    let style = display(15.0, rgb(PAPER));
    let name = name.to_uppercase();
    let w = pen.width("BOT", style) + 14.0;
    let more = if level.is_some() { pen.width(&name, style) + 14.0 } else { 0.0 };
    pen.round(rect(at.x, at.y - 11.0, w + more, 22.0), 8.0, rgb(color).darkened(0.25));
    pen.round(rect(at.x, at.y - 11.0, w, 22.0), 8.0, rgb(PANEL_HI));
    pen.text("BOT", at + v2(w / 2.0, 0.0), Text { color: rgb(QUIET), ..style });
    if level.is_some() {
        pen.text(&name, at + v2(w + more / 2.0, 0.0), style);
    }
}

// ---------------------------------------------------------------- full scoreboard

pub fn build_scoreboard(ctx: &Ctx, root: &Gd<Control>) {
    let c = ctx.clone();
    let mut shown = 0.0f32;
    sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
        let s = c.shared.borrow();
        let on = s.scoreboard && !s.covered && s.hud.as_ref().is_some_and(|h| h.result.is_none());
        ease_to(&mut shown, on as u8 as f32, 26.0);
        if shown < 0.02 {
            return;
        }
        if let Some(hud) = &s.hud {
            pen.faded(shown, |pen| {
                pen.at(v2(0.0, (1.0 - shown) * -40.0), 0.0, V2::ONE, |pen| {
                    scoreboard(pen, &s, hud)
                });
            });
        }
    });
}

fn scoreboard(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let ranked = hud.ranked();
    let mine = hud.me(None).filter(|_| !hud.couch()).map(|r| stacks(&r.cards)).unwrap_or_default();
    let step = 78.0;
    let build_h = if mine.is_empty() { 0.0 } else { 136.0 };
    let watching: Vec<_> = hud.spectators().collect();
    let watch_h = if watching.is_empty() { 0.0 } else { 56.0 };
    let step = if ranked.len() > 7 { 74.0 } else { step };
    let h = 130.0 + step * ranked.len() as f32 + watch_h + build_h + 12.0;
    let r = rect(210.0, ((H - h) / 2.0).max(20.0), 1500.0, h);
    let (x, y) = (r.position.x, r.position.y);
    pen.shade(0.55);
    pen.panel(r, 36.0);
    let title =
        if hud.phase.round > 0 { format!("ROUND {}", hud.phase.round) } else { "WARM-UP".into() };
    // Clear of the tape.
    let x = x + 44.0;
    pen.text(&title, v2(x + 40.0, y + 48.0), display(44.0, rgb(PAPER)).left());
    let w = pen.width(&title, display(44.0, rgb(PAPER)));
    let mode = super::rules::mode_name(hud.setup.mode);
    let mut info = format!("{mode}   |   first to {}", hud.settings.points_to_win);
    if let Some(room) = s.room_name() {
        info += &format!("   |   {room}");
    }
    pen.text(&info, v2(x + 60.0 + w, y + 52.0), body(25.0, rgb(PAPER_EDGE)).left());
    let x = r.position.x;
    let mut right = r.end().x - 40.0;
    if hud.setup.teams > 0 {
        for (team, score) in hud.teams().into_iter().rev() {
            let c = v2(right - 60.0, y + 48.0);
            emblem(pen, c, 15.0, team);
            pen.text(&score.to_string(), c + v2(28.0, 0.0), display(34.0, rgb(PAPER)).left());
            right -= 104.0;
        }
        if hud.setup.friendly_fire {
            pen.text("friendly fire", v2(right - 10.0, y + 50.0), body(20.0, rgb(BAD)).right());
        }
    } else if !hud.setup.mutators.is_empty() {
        let n = super::rules::twists(hud.setup.mutators).count() as f32;
        modes::icons(pen, v2(right - 18.0 * n, y + 48.0), hud.setup.mutators);
    }
    let columns = [("KILLS", 760.0), ("DEATHS", 855.0), ("DAMAGE", 960.0)];
    for (t, cx) in columns {
        pen.text(t, v2(x + cx, y + 98.0), body(18.0, rgb(QUIET)));
    }
    pen.text("CARDS", v2(x + 1040.0, y + 98.0), body(18.0, rgb(QUIET)).left());

    for (i, p) in ranked.iter().enumerate() {
        let row = rect(x + 20.0, y + 116.0 + step * i as f32, r.size.x - 40.0, step - 8.0);
        let you = hud.is_local(p.id);
        pen.list_row(row, you, Touch::default());
        let cy = row.center().y;
        let dead = !hud.states.is_empty() && !hud.alive(p.id);
        blob(pen, v2(x + 66.0, cy + 3.0), 24.0, p.look, Pose { dead, ..Default::default() });
        if let Some(slot) = seat_of(hud, p.id) {
            let color = blob::player_color(p.look);
            couch::badge(pen, v2(x + 48.0, cy + 20.0), slot, color, 15.0);
        }
        let name = display(28.0, rgb(PAPER)).left();
        if let Some(team) = p.team {
            pen.round_line(
                row,
                20.0,
                3.0,
                team_color(team).with_alpha(if you { 1.0 } else { 0.7 }),
            );
            emblem(pen, v2(x + 40.0, cy), 12.0, team);
        }
        if p.bot {
            pen.text_fit(&p.name, v2(x + 108.0, cy - 13.0), 330.0, name);
            tier_tag(pen, v2(x + 108.0, cy + 17.0), p.bot_level);
        } else {
            pen.text_fit(&p.name, v2(x + 108.0, cy), 330.0, name);
        }
        if Some(p.id) == hud.host && !s.offline {
            glyph(pen, "crown", v2(x + 66.0, cy - 27.0), 9.0, rgb(YELLOW), rgb(INK));
        }
        let need = hud.settings.points_to_win.max(1);
        let gap = (230.0 / need as f32).min(34.0);
        for k in 0..need {
            let at = v2(x + 460.0 + gap * (k as f32 + 0.5), cy);
            let radius = (gap * 0.36).min(11.0);
            pen.circle(at, radius, rgb(DIM));
            let own = p.team.map_or(blob::player_color(p.look), team_color);
            let inner = if k < p.score { own } else { rgb(INK) };
            pen.circle(at, radius - if k < p.score { 0.0 } else { 3.0 }, inner);
        }
        let damage = hud.damage.get(&p.id).copied().unwrap_or(0);
        let values = [p.kills as u32, p.deaths as u32, damage];
        for (v, (_, cx)) in values.iter().zip(columns) {
            pen.text(&v.to_string(), v2(x + cx, cy), display(28.0, rgb(PAPER)));
        }
        let owned = stacks(&p.cards);
        // One row of large tiles, or two of smaller ones.
        let (size, gap, per_row) =
            if owned.len() <= 9 { (40.0, 48.0, 9) } else { (29.0, 33.0, 13) };
        let rows = owned.len().div_ceil(per_row).min(2);
        for (k, &(id, n)) in owned.iter().take(per_row * 2).enumerate() {
            let row = (k / per_row) as f32 - (rows - 1) as f32 / 2.0;
            let at = v2(x + 1040.0 + size / 2.0 + gap * (k % per_row) as f32, cy + row * 33.0);
            cards::chip(pen, id, at, size, n);
        }
    }
    if !watching.is_empty() {
        let y = y + 116.0 + step * ranked.len() as f32 + 22.0;
        glyph(pen, "eye", v2(x + 52.0, y), 13.0, rgb(QUIET), rgb(PANEL));
        pen.text("WATCHING", v2(x + 78.0, y), body(18.0, rgb(QUIET)).left());
        let step = ((r.size.x - 240.0) / watching.len() as f32).min(260.0);
        for (i, p) in watching.iter().enumerate() {
            let at = v2(x + 210.0 + step * i as f32, y);
            blob(pen, at, 15.0, p.look, Pose::default());
            let style = display(22.0, rgb(PAPER)).left();
            pen.text_fit(&p.name, at + v2(24.0, 0.0), step - 50.0, style);
        }
    }
    if mine.is_empty() {
        return;
    }
    let top = r.end().y - build_h - 6.0;
    pen.text("YOUR BUILD", v2(x + 40.0, top + 18.0), body(18.0, rgb(QUIET)).left());
    let step = ((r.size.x - 80.0) / mine.len() as f32).min(230.0);
    for (i, &(id, n)) in mine.iter().enumerate() {
        let cx = x + 40.0 + step * i as f32;
        let size = (step - 4.0).min(56.0);
        cards::chip(pen, id, v2(cx + 28.0, top + 72.0), size, n);
        let style = display(22.0, rgb(PAPER)).left();
        if step > 150.0 {
            for (j, line) in
                pen.wrap(cards::card_name(id), step - 76.0, style).iter().enumerate().take(2)
            {
                let lines = pen.wrap(cards::card_name(id), step - 76.0, style).len().min(2);
                let y = top + 72.0 + (j as f32 - (lines - 1) as f32 / 2.0) * 26.0;
                pen.text_fit(line, v2(cx + 66.0, y), step - 76.0, style);
            }
        }
    }
}

// ---------------------------------------------------------------- crosshair

/// For gamepads (and automated play); the mouse has a real cursor.
pub fn build_crosshair(ctx: &Ctx, root: &Gd<Control>) {
    let c = ctx.clone();
    sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
        let s = c.shared.borrow();
        for &(at, color) in &s.reticles {
            let ring = color.unwrap_or(rgb(PAPER));
            for (r, width, color) in [(17.0, 9.0, rgb(INK)), (17.0, 4.5, ring)] {
                pen.ring(at, r, width, color);
            }
            pen.circle(at, 6.0, rgb(INK));
            pen.circle(at, 3.5, color.map_or(rgb(ORANGE), |_| rgb(PAPER)));
        }
    });
}
