//! Overlays during a game: scoreboard strip, kill feed, toasts, banners, own status, results.
//! Nothing here reacts to the mouse; it is all drawn from [`HudState`].

use super::blob::{self, Pose, blob};
use super::cards;
use super::couch;
use super::icons::{damage_glyph, glyph, star};
use super::kit::*;
use super::state::{BannerKind, HudState, REVEAL_LIFE, ToastKind, Who, stacks};
use super::{Ctx, Shared, howto, profile, range};
use godot::classes::Control;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::*;

/// Order in the strip and in lists of people: by id, so that nobody jumps around.
fn strip_slot(hud: &HudState, id: PlayerId) -> Option<(usize, usize)> {
    let index = hud.roster.keys().position(|&k| k == id)?;
    Some((index, hud.roster.len()))
}

fn slot_rect(index: usize, n: usize) -> Rect2 {
    let gap = 10.0;
    let w = ((W - 60.0) / n as f32 - gap).min(262.0);
    let left = (W - n as f32 * (w + gap) + gap) / 2.0;
    rect(left + index as f32 * (w + gap), 14.0, w, 62.0)
}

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
    let c = ctx.clone();
    sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
        let shared = c.shared.borrow();
        if let Some(hud) = &shared.hud {
            draw(pen, &shared, hud);
        }
    })
}

fn draw(pen: &mut Pen, s: &Shared, hud: &HudState) {
    if let Some(result) = &hud.result {
        pen.fill(
            rect(0.0, 0.0, W, H),
            rgb(0x120d20).with_alpha(0.76 * smooth(result.age as f32 * 3.0)),
        );
        match_result(pen, s, hud);
        toasts(pen, hud);
        return;
    }
    let choosing = hud.picking_fullscreen();
    let waiting = hud.waiting_for_picks();
    if choosing || waiting {
        pen.fill(rect(0.0, 0.0, W, H), rgb(0x120d20).with_alpha(0.78));
    }
    strip(pen, hud);
    if !waiting && !choosing {
        reveals(pen, hud);
        kill_feed(pen, hud);
    }
    if !(choosing && hud.couch()) {
        toasts(pen, hud);
        room_chip(pen, s, hud);
    }
    if waiting {
        waiting_view(pen, hud);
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
        notices(pen, s, hud);
        banner(pen, hud);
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
    let n = hud.roster.len();
    let fighting = matches!(hud.phase.phase, Phase::Playing | Phase::RoundEnd);
    for (i, r) in hud.roster.values().enumerate() {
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

    pen.round(area, 20.0, rgb(INK).with_alpha(0.84));
    if match_point {
        let glow = 0.55 + 0.45 * (time() * 5.0).sin();
        pen.round_line(area.grow(4.0), 24.0, 4.0, rgb(YELLOW).with_alpha(glow.max(0.15)));
    }
    if you {
        pen.round_line(area, 20.0, 3.0, rgb(CREAM));
    }
    if hud.round_winner == Some(r.id) {
        let hop = (time() * 7.0).sin().abs() * 6.0;
        glyph(pen, "crown", pos + v2(size.x - 25.0, 47.0 - hop), 12.0, rgb(YELLOW), rgb(INK));
    }
    let pose = Pose { dead, ..Default::default() };
    blob(pen, pos + v2(34.0, 34.0), 21.0, r.look, pose);
    if let Some(slot) = seat_of(hud, r.id) {
        couch::badge(pen, pos + v2(17.0, 53.0), slot, color, 14.0);
    }

    let x = pos.x + 64.0;
    let tag = r.bot as u8 as f32 * 36.0;
    let name = display(22.0, rgb(if you { 0xffe9a8 } else { CREAM })).left();
    pen.text_fit(&r.name, v2(x, pos.y + 21.0), size.x - 76.0 - tag, name);
    if r.bot {
        let t = rect(area.end().x - 43.0, pos.y + 12.0, 33.0, 17.0);
        pen.round(t, 6.0, rgb(PANEL_HI));
        pen.text("BOT", t.center(), display(12.0, rgb(LILAC)));
    }
    // One pip per round needed to win.
    let need = hud.room.points_to_win.max(1);
    let step = ((size.x - 80.0) / need as f32).min(20.0);
    let radius = (step * 0.36).min(7.0);
    for p in 0..need {
        let at = v2(x + step * (p as f32 + 0.5) - 2.0, pos.y + 45.0);
        if p < r.score {
            pen.circle(at, radius, if match_point { rgb(YELLOW) } else { color });
        } else {
            pen.circle(at, radius, rgb(0x5a4f80));
            pen.circle(at, radius - 2.0, rgb(INK));
        }
    }
    // Cards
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
        let style = display(17.0, rgb(CREAM)).outline(3.0);
        pen.text(&format!("+{}", owned.len() - shown), at, style);
    }
}

/// The seat of a local player, if there are several.
fn seat_of(hud: &HudState, id: PlayerId) -> Option<usize> {
    hud.locals.iter().find(|l| l.id == id && hud.couch()).map(|l| l.slot)
}

/// What people just picked, hanging below their entry.
fn reveals(pen: &mut Pen, hud: &HudState) {
    for reveal in &hud.reveals {
        let spot = cards_spot(hud, reveal.id);
        let (age, left) = (reveal.age as f32, (REVEAL_LIFE - reveal.age) as f32);
        let grow = back_out(age / 0.3).min(smooth(left / 0.25)).max(0.0);
        let name = cards::card_name(reveal.card);
        let style = display(20.0, rgb(CREAM)).left();
        let w = pen.width(name, style) + 66.0;
        // Narrow entries sit close to the edge of the screen.
        let x = spot.x.clamp(w / 2.0 + 10.0, W - w / 2.0 - 10.0);
        pen.at(v2(x, spot.y + 44.0), 0.0, v2(grow, grow), |pen| {
            let r = rect(-w / 2.0, -22.0, w, 44.0);
            pen.boxed(r, 16.0, Some(rgb(INK).with_alpha(0.88)), Some((3.0, rgb(PANEL_HI))), None);
            cards::chip(pen, reveal.card, v2(-w / 2.0 + 25.0, 0.0), 32.0, 1);
            pen.text(name, v2(-w / 2.0 + 50.0, 0.0), style);
        });
    }
}

// ---------------------------------------------------------------- feed and toasts

/// Slides in from `from` pixels away, and fades out.
fn come_and_go(age: f32, left: f32, from: f32) -> (f32, f32) {
    (from * (1.0 - back_out(age / 0.28)), smooth(left / 0.4).min(smooth(age / 0.12)))
}

fn kill_feed(pen: &mut Pen, hud: &HudState) {
    for (i, k) in hud.feed.iter().rev().enumerate() {
        let (dx, alpha) = come_and_go(k.age as f32, 6.0 - k.age as f32, 120.0);
        let y = 152.0 + i as f32 * 46.0;
        let style = display(21.0, rgb(CREAM)).left();
        let involved = |w: &Who| hud.is_local(w.id);
        let mine = involved(&k.victim) || k.killer.as_ref().is_some_and(involved);
        let victim_w = pen.width(&k.victim.name, style);
        let killer_w = k.killer.as_ref().map_or(0.0, |w| pen.width(&w.name, style) + 42.0);
        let w = killer_w + 56.0 + 34.0 + victim_w + 22.0;
        pen.faded(alpha, |pen| {
            let r = rect(W - 20.0 - w + dx, y - 19.0, w, 38.0);
            pen.glass(r, 14.0);
            if mine {
                pen.round_line(r, 14.0, 3.0, rgb(YELLOW));
            }
            let mut x = r.position.x + 12.0;
            let name =
                |look| Text { color: mix(blob::player_color(look), Color::WHITE, 0.35), ..style };
            if let Some(who) = &k.killer {
                blob(
                    pen,
                    v2(x + 14.0, y),
                    13.0,
                    PlayerLook { hat: 0, ..who.look },
                    Pose::default(),
                );
                pen.text(&who.name, v2(x + 34.0, y), name(who.look));
                x += killer_w;
            }
            let (icon, color) = damage_glyph(k.cause);
            glyph(pen, icon, v2(x + 22.0, y), 13.0, rgb(color), rgb(INK));
            x += 50.0;
            let dead = Pose { dead: true, ..Default::default() };
            blob(pen, v2(x + 12.0, y), 13.0, PlayerLook { hat: 0, ..k.victim.look }, dead);
            pen.text(&k.victim.name, v2(x + 32.0, y), name(k.victim.look));
        });
    }
}

fn toasts(pen: &mut Pen, hud: &HudState) {
    for (i, t) in hud.toasts.iter().enumerate() {
        let (dx, alpha) = come_and_go(t.age as f32, (t.life - t.age) as f32, -160.0);
        let y = 152.0 + i as f32 * 54.0;
        let text = body(24.0, rgb(CREAM)).left();
        let name = display(24.0, rgb(CREAM)).left();
        let name_w = t.who.as_ref().map_or(0.0, |w| pen.width(&w.name, name) + 8.0);
        let w = 60.0 + name_w + pen.width(&t.text, text) + 20.0;
        let (icon, color) = match t.kind {
            ToastKind::Join => ("plus", GREEN),
            ToastKind::Leave => ("cross", GREY),
            ToastKind::Info => ("star", BLUE),
            ToastKind::Life => ("life", YELLOW),
            ToastKind::Cards => ("cards", ORANGE),
        };
        pen.faded(alpha, |pen| {
            let r = rect(20.0 + dx, y - 22.0, w, 44.0);
            pen.glass(r, 16.0);
            pen.round(rect(r.position.x, r.position.y, 6.0, 44.0), 3.0, rgb(color));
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
        // The corners are taken.
        let text = if s.offline { "OFFLINE" } else { &hud.room.code };
        let (color, w) = if s.offline { (LILAC, 130.0) } else { (YELLOW, 150.0) };
        let r = rect(W / 2.0 - w / 2.0, H - 48.0, w, 34.0);
        pen.glass(r, 14.0);
        pen.text(text, r.center(), display(20.0, rgb(color)));
        if invite {
            let at = v2(W / 2.0, H - 68.0);
            pen.text("Press A to join", at, display(20.0, rgb(CREAM)).outline(4.0));
        }
        return;
    }
    if invite {
        let r = rect(W - 20.0 - 230.0, H - 170.0, 230.0, 42.0);
        pen.glass(r, 16.0);
        let icon = r.position + v2(30.0, 21.0);
        couch::device_glyph(pen, icon, 12.0, crate::couch::Device::Pad(0), rgb(GREEN));
        let at = r.position + v2(54.0, 21.0);
        pen.text("Press A to join", at, display(20.0, rgb(CREAM)).left());
    }
    let humans = hud.roster.values().filter(|r| !r.bot).count();
    if s.offline {
        let r = rect(W - 20.0 - 170.0, H - 20.0 - 42.0, 170.0, 42.0);
        pen.glass(r, 16.0);
        pen.text("OFFLINE", r.center(), display(21.0, rgb(LILAC)));
        return;
    }
    let alone = humans < 2;
    let (w, h) = (366.0, if alone { 92.0 } else { 58.0 });
    let r = rect(W - 20.0 - w, H - 20.0 - h, w, h);
    pen.glass(r, 18.0);
    let y = r.position.y + 29.0;
    let x = r.position.x + 18.0;
    pen.text("ROOM", v2(x, y), body(18.0, rgb(LILAC)).left());
    pen.text(&hud.room.code, v2(x + 58.0, y), display(29.0, rgb(YELLOW)).left());
    glyph(pen, "people", v2(x + 174.0, y), 11.0, rgb(LILAC), rgb(INK));
    let count = format!("{}/{}", hud.roster.len(), hud.room.max_players);
    pen.text(&count, v2(x + 192.0, y), display(21.0, rgb(CREAM)).left());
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
            pen.round(bar, 2.0, if on { color } else { rgb(0x4b4075) });
        }
        pen.text(&format!("{ping} ms"), v2(r.end().x - 14.0, y), body(18.0, color).right());
    }
    if alone {
        let hint = "Tell your friends the code: they drop right in";
        pen.text(hint, v2(r.center().x, y + 36.0), body(16.0, rgb(CREAM)));
    }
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
    let bar = rect(x, y + 13.0, 262.0, 24.0);
    pen.round(bar, 10.0, rgb(0x0d0918));
    if share > 0.0 {
        let fill = rect(x + 3.0, y + 16.0, ((bar.size.x - 6.0) * share).max(12.0), 18.0);
        pen.round(fill, 7.0, color);
    }
    let hp = format!("{} / {}", me.hp, me.max_hp);
    pen.text(&hp, bar.center(), display(18.0, Color::WHITE).outline(3.0));

    // Bullets, or the progress of reloading.
    if !me.reload.is_zero() || me.ammo == 0 {
        let done = 1.0 - me.reload.get();
        let bar = rect(x, y + 48.0, 262.0, 14.0);
        pen.round(bar, 7.0, rgb(0x0d0918));
        pen.round(rect(x, y + 48.0, (262.0 * done).max(14.0), 14.0), 7.0, rgb(ORANGE));
        pen.text("RELOADING", bar.center(), display(14.0, rgb(CREAM)).outline(2.0));
    } else {
        let max = me.max_ammo.max(1);
        let step = (262.0 / max as f32).min(24.0);
        for i in 0..max {
            let c = rgb(if i < me.ammo { 0xffe08a } else { 0x3c3358 });
            let b = rect(x + i as f32 * step, y + 46.0, (step - 4.0).max(2.0), 18.0);
            pen.round(b, 5.0, c);
        }
    }

    let c = v2(r.end().x - 45.0, r.center().y);
    let left = me.pulse_cooldown.get();
    pen.circle(c, 29.0, rgb(0x0d0918));
    if me.pulse_cooldown.is_zero() {
        pen.circle(c, 25.0 + (time() * 4.0).sin(), rgb(BLUE));
        glyph(pen, "pulse", c, 16.0, Color::WHITE, rgb(BLUE));
    } else {
        glyph(pen, "pulse", c, 14.0, rgb(0x5a4f80), rgb(INK));
        pen.arc(c, 25.0, -PI / 2.0, -PI / 2.0 + TAU * (1.0 - left), 6.0, rgb(BLUE));
    }
}

/// Pills at the bottom and top that explain the situation.
fn notices(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let mut pill = |text: &str, at: V2, icon: &str, color: u32| {
        let style = display(28.0, rgb(CREAM)).left();
        let w = pen.width(text, style) + 92.0;
        pen.round(rect(at.x - w / 2.0, at.y - 28.0, w, 56.0), 28.0, rgb(INK).with_alpha(0.82));
        pen.circle(at + v2(28.0 - w / 2.0, 0.0), 21.0, rgb(color));
        glyph(pen, icon, at + v2(28.0 - w / 2.0, 0.0), 12.0, rgb(CREAM), rgb(color));
        pen.text(text, at + v2(62.0 - w / 2.0, 0.0), style);
    };
    let only = hud.locals.first().filter(|_| !s.couch());
    if s.seats.iter().any(|x| x.lost.is_some()) && !s.couch() {
        pill("Reconnect your controller", v2(W / 2.0, H - 54.0), "bolt", RED);
    } else if let Some(text) = only.and_then(|l| hud.sidelined(l)) {
        pill(text, v2(W / 2.0, H - 54.0), "eye", 0x6a5aa8);
    }
    let top = v2(W / 2.0, 152.0);
    if hud.phase.phase == Phase::Warmup
        && hud.phase.round == 0
        && !s.covered
        && s.extra.coach.is_none()
    {
        let text =
            if hud.roster.len() < 2 { "Warm-up: waiting for a second blob" } else { "Warm-up" };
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
    pen.poly(&shape(10.0), rgb(INK));
    pen.poly(&shape(0.0), color);
}

fn shout(size: f32) -> Text {
    display(size, rgb(CREAM)).outline(size * 0.09)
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
                let goal = format!("{} - first to {}", hud.map, hud.room.points_to_win);
                pen.text(&goal, v2(0.0, 84.0), display(32.0, rgb(YELLOW)).outline(5.0));
            });
            if left > 0.0 && left <= 3.0 {
                let digit = left.ceil();
                let part = digit - left;
                let k = 0.6 + 0.4 * back_out(part / 0.25) + 0.12 * part;
                let color = rgb([ORANGE, YELLOW, GREEN][(digit as usize).clamp(1, 3) - 1]);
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
                        pen.round(rect(-190.0, -34.0, 380.0, 68.0), 34.0, rgb(INK));
                        star(pen, v2(-150.0, -1.0), 20.0, rgb(YELLOW));
                        star(pen, v2(150.0, -1.0), 20.0, rgb(YELLOW));
                        pen.text("MATCH POINT", V2::ZERO, display(38.0, rgb(YELLOW)));
                    });
                }
            });
        }
        BannerKind::Draw => {
            band(pen, 420.0, 170.0, open, rgb(0x6a5aa8));
            pen.faded(open, |pen| {
                pen.text("DRAW!", v2(W / 2.0, 400.0), shout(110.0));
                let line = "Nobody left to be proud of it";
                pen.text(line, v2(W / 2.0, 476.0), body(28.0, rgb(CREAM)));
            });
        }
        BannerKind::SuddenDeath => {
            // The fight goes on: stay near the top.
            let y = 232.0;
            band(pen, y, 128.0, open, rgb(0xc22440));
            pen.faded(open, |pen| {
                let k = 1.0 + 0.03 * (age * 16.0).sin();
                pen.at(v2(W / 2.0, y - 12.0), -0.025, v2(k, k), |pen| {
                    pen.text("SUDDEN DEATH", V2::ZERO, shout(84.0));
                    for x in [-370.0, 370.0] {
                        glyph(pen, "skull", v2(x, 0.0), 44.0, rgb(INK), rgb(INK));
                        glyph(pen, "skull", v2(x, 0.0), 38.0, rgb(CREAM), rgb(INK));
                    }
                });
                pen.text("Stay inside!", v2(W / 2.0, y + 44.0), body(26.0, rgb(CREAM)));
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
        pen.text_fit(&r.name, at + v2(-18.0, -15.0), 92.0, display(19.0, rgb(CREAM)).left());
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
        pen.circle(p, r * (0.75 + 0.25 * k), mix(rgb(GREY), rgb(CREAM), k));
    }
}

fn waiting_view(pen: &mut Pen, hud: &HudState) {
    let left = hud.pickers.iter().filter(|p| p.picked.is_none()).count();
    let mine = hud.pickers.iter().any(|p| hud.is_local(p.id));
    let winner = hud.round_winner.filter(|&id| hud.is_local(id) && hud.couch());
    let winner = winner.and_then(|id| hud.roster.get(&id));
    let title = if left == 0 {
        "Everyone is ready!".to_string()
    } else if mine {
        "Waiting for the others".to_string()
    } else if let Some(winner) = winner {
        format!("{} won! The others get stronger...", winner.name)
    } else if hud.couch() {
        "The others get stronger...".to_string()
    } else {
        "You won! The others get stronger...".to_string()
    };
    pen.text(&title, v2(W / 2.0, 206.0), shout(60.0));
    if let Some(t) = hud.phase_left.filter(|_| left > 0) {
        let line = format!("{left} still choosing, {:.0} s left", t.ceil());
        pen.text(&line, v2(W / 2.0, 268.0), body(28.0, rgb(LILAC)));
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
            pen.text_fit(&r.name, v2(-46.0, 172.0), 160.0, display(26.0, rgb(CREAM)).left());
            match p.picked {
                Some((_, auto, _)) => {
                    let text = if auto { "out of time" } else { "picked" };
                    pen.text(text, v2(-46.0, 201.0), body(20.0, rgb(0x8fe57f)).left());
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
        let color = rgb(PLAYER_COLORS[i as usize % PLAYER_COLORS.len()]);
        let turn = (age * (3.0 + 4.0 * hash(i + 77)) + i as f32).cos();
        pen.at(v2(x, y), sway + i as f32, v2(1.0, turn), |pen| {
            pen.fill(rect(-9.0, -6.0, 18.0, 12.0), color);
        });
    }
}

fn match_result(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let Some(result) = &hud.result else { return };
    let age = result.age as f32;
    let Some((winner, _)) = result.rows.first() else { return };

    let (title, color) = if hud.is_you(winner.id) {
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
        pen.poly(&[stage, stage + l * reach, stage + r * reach], color.with_alpha(0.09));
    }
    confetti(pen, age);
    let pop = back_out(age / 0.4);
    pen.at(v2(W / 2.0, 136.0), -0.015, v2(pop, pop), |pen| {
        pen.text_fit(&title, V2::ZERO, 1600.0, Text { color, ..shout(116.0) });
    });

    // Podium: second, first, third
    let base = 930.0;
    let places =
        [(1, 290.0, 250.0, 0xc9d2ea), (0, 520.0, 350.0, 0xffc83d), (2, 750.0, 170.0, 0xe0925a)];
    for (place, x, height, metal) in places {
        let Some((who, s)) = result.rows.get(place) else { continue };
        let rise = back_out((age - 0.35 - 0.25 * (2 - place) as f32) / 0.45).max(0.0);
        let h = height * rise;
        if h < 1.0 {
            continue;
        }
        let top = base - h;
        let metal = rgb(metal);
        pen.round(rect(x - 108.0, top, 216.0, h), 22.0, metal.darkened(0.45));
        pen.round(rect(x - 108.0, top, 216.0, (h - 8.0).max(1.0)), 22.0, metal.darkened(0.12));
        pen.round(rect(x - 108.0, top, 216.0, 40.0f32.min(h)), 20.0, metal);
        if h > 130.0 {
            let style = display(84.0, rgb(CREAM)).outline(5.0).outline_color(metal.darkened(0.45));
            pen.text(&(place + 1).to_string(), v2(x, top + 98.0), style);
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
        let name = display(28.0, rgb(CREAM)).outline(4.0);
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
            let head = body(20.0, rgb(LILAC));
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
                pen.round(r, 18.0, if you { rgb(0x5b4b92) } else { rgb(NIGHT) });
                if you {
                    pen.round_line(r, 18.0, 3.0, rgb(CREAM));
                }
                let (x, y) = (table.position.x, r.center().y);
                pen.text(&format!("{}", i + 1), v2(x + 48.0, y), display(28.0, rgb(LILAC)));
                blob(
                    pen,
                    v2(x + 100.0, y + 3.0),
                    (step * 0.27).min(23.0),
                    who.look,
                    Pose::default(),
                );
                pen.text_fit(&who.name, v2(x + 140.0, y), 260.0, display(28.0, rgb(CREAM)).left());
                if let Some(slot) = seat_of(hud, who.id) {
                    let color = blob::player_color(who.look);
                    couch::badge(pen, v2(x + 84.0, y + 16.0), slot, color, 15.0);
                }
                let values = [s.score as u32, s.kills as u32, s.deaths as u32, s.damage];
                for (j, (v, (_, cx))) in values.iter().zip(columns).enumerate() {
                    let color = if j == 0 { YELLOW } else { CREAM };
                    pen.text(&v.to_string(), v2(x + cx, y), display(28.0, rgb(color)));
                }
            }
        });
    });
    profile::summaries(pen, s, recap, age);
    if let Some(left) = hud.phase_left {
        let text = format!("Next match in {:.0}", left.ceil());
        pen.text(&text, v2(1390.0, 1010.0), display(38.0, rgb(CREAM)).outline(5.0));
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
    let h = 130.0 + step * ranked.len() as f32 + build_h + 12.0;
    let r = rect(210.0, ((H - h) / 2.0).max(20.0), 1500.0, h);
    let (x, y) = (r.position.x, r.position.y);
    pen.fill(rect(0.0, 0.0, W, H), rgb(0x120d20).with_alpha(0.55));
    pen.panel(r, 36.0);
    let title =
        if hud.phase.round > 0 { format!("ROUND {}", hud.phase.round) } else { "WARM-UP".into() };
    pen.text(&title, v2(x + 40.0, y + 48.0), display(44.0, rgb(CREAM)).left());
    let w = pen.width(&title, display(44.0, rgb(CREAM)));
    let mut info = format!("first to {}", hud.room.points_to_win);
    if !s.offline {
        info += &format!("   |   room {}", hud.room.code);
    }
    pen.text(&info, v2(x + 60.0 + w, y + 52.0), body(24.0, rgb(LILAC)).left());
    let columns = [("KILLS", 760.0), ("DEATHS", 855.0), ("DAMAGE", 960.0)];
    for (t, cx) in columns {
        pen.text(t, v2(x + cx, y + 98.0), body(18.0, rgb(LILAC)));
    }
    pen.text("CARDS", v2(x + 1040.0, y + 98.0), body(18.0, rgb(LILAC)).left());

    for (i, p) in ranked.iter().enumerate() {
        let row = rect(x + 20.0, y + 116.0 + step * i as f32, r.size.x - 40.0, step - 8.0);
        let you = hud.is_local(p.id);
        pen.round(row, 20.0, if you { rgb(0x5b4b92) } else { rgb(NIGHT) });
        if you {
            pen.round_line(row, 20.0, 3.0, rgb(CREAM));
        }
        let cy = row.center().y;
        let dead = !hud.states.is_empty() && !hud.alive(p.id);
        blob(pen, v2(x + 66.0, cy + 3.0), 24.0, p.look, Pose { dead, ..Default::default() });
        if let Some(slot) = seat_of(hud, p.id) {
            let color = blob::player_color(p.look);
            couch::badge(pen, v2(x + 48.0, cy + 20.0), slot, color, 15.0);
        }
        let name = display(28.0, rgb(CREAM)).left();
        let nw = pen.width(&p.name, name).min(270.0);
        pen.text_fit(&p.name, v2(x + 108.0, cy), 270.0, name);
        if p.bot {
            let t = rect(x + 118.0 + nw, cy - 11.0, 42.0, 22.0);
            pen.round(t, 8.0, rgb(PANEL_HI));
            pen.text("BOT", t.center(), display(15.0, rgb(LILAC)));
        }
        let need = hud.room.points_to_win.max(1);
        let gap = (230.0 / need as f32).min(34.0);
        for k in 0..need {
            let at = v2(x + 460.0 + gap * (k as f32 + 0.5), cy);
            let radius = (gap * 0.36).min(11.0);
            pen.circle(at, radius, rgb(0x5a4f80));
            let inner = if k < p.score { blob::player_color(p.look) } else { rgb(INK) };
            pen.circle(at, radius - if k < p.score { 0.0 } else { 3.0 }, inner);
        }
        let damage = hud.damage.get(&p.id).copied().unwrap_or(0);
        let values = [p.kills as u32, p.deaths as u32, damage];
        for (v, (_, cx)) in values.iter().zip(columns) {
            pen.text(&v.to_string(), v2(x + cx, cy), display(28.0, rgb(CREAM)));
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
    if mine.is_empty() {
        return;
    }
    let top = r.end().y - build_h - 6.0;
    pen.text("YOUR BUILD", v2(x + 40.0, top + 18.0), body(18.0, rgb(LILAC)).left());
    let step = ((r.size.x - 80.0) / mine.len() as f32).min(230.0);
    for (i, &(id, n)) in mine.iter().enumerate() {
        let cx = x + 40.0 + step * i as f32;
        let size = (step - 4.0).min(56.0);
        cards::chip(pen, id, v2(cx + 28.0, top + 72.0), size, n);
        let style = display(22.0, rgb(CREAM)).left();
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
            let ring = color.unwrap_or(rgb(CREAM));
            for (r, width, color) in [(17.0, 9.0, rgb(INK)), (17.0, 4.5, ring)] {
                pen.ring(at, r, width, color);
            }
            pen.circle(at, 6.0, rgb(INK));
            pen.circle(at, 3.5, color.map_or(rgb(ORANGE), |_| rgb(CREAM)));
        }
    });
}
