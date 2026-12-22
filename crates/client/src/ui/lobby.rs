//! The rules of a game and who plays: before there is a game, and in the middle of one. For
//! people who are not the host it is there to read. The form itself is [`super::rules::Form`].

use super::blob::{Pose, blob, player_color};
use super::cards;
use super::couch::badge;
use super::custom::{self, Custom};
use super::hud::tier_dots;
use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, window_with};
use super::rules::*;
use super::teams::{emblem, team_color, team_title};
use super::{Action, Ctx, Shared};
use crate::arena::picture::Picture;
use godot::classes::control::MouseFilter;
use godot::classes::{Button, Control};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use tumblefire_core::cards::{CARDS, CardDef};
use tumblefire_core::maps;
use tumblefire_core::protocol::*;

const FRAME: Rect2 = rect(50.0, 72.0, 1820.0, 936.0);
/// Where the tabs have their contents.
const BODY: Rect2 = rect(90.0, 200.0, 1110.0, 640.0);
/// The players.
const SIDE: Rect2 = rect(1236.0, 126.0, 596.0, 714.0);
const MAPS_PER_PAGE: usize = 24;
const CARDS_PER_PAGE: usize = 32;
/// Everybody who plays; those who watch are mentioned below.
const ROWS: usize = tumblefire_core::MAX_PLAYERS;
const PURPLE: u32 = 0x6a5aa8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Rules,
    Twists,
    Maps,
    Cards,
}

impl Tab {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "rules" => Self::Rules,
            "twists" => Self::Twists,
            "maps" => Self::Maps,
            "cards" => Self::Cards,
            _ => return None,
        })
    }
}

/// What is being looked at.
#[derive(Clone, Debug, Default)]
pub struct Looking {
    pub tab: Tab,
    pub maps: usize,
    pub cards: usize,
    pub search: String,
    /// The next bot to be added.
    pub level: Option<BotLevel>,
}

// ---------------------------------------------------------------- who plays

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// Somebody on this machine, by seat.
    Here {
        slot: usize,
    },
    Human,
    /// By number in the form, or by id in a room.
    Bot {
        index: usize,
        level: BotLevel,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// In a room.
    id: Option<PlayerId>,
    name: String,
    look: PlayerLook,
    team: Option<u8>,
    kind: Kind,
    host: bool,
    muted: bool,
}

/// Before there is a room, everybody on the couch and the bots chosen; later, what the room says.
fn rows(s: &Shared) -> Vec<Row> {
    let Some(form) = &s.form else { return vec![] };
    if form.live() {
        let Some(hud) = &s.hud else { return vec![] };
        let mut all: Vec<_> = hud.players().collect();
        all.sort_by_key(|r| (r.team, r.bot, r.id));
        let row = |r: &RosterEntry| Row {
            id: Some(r.id),
            name: r.name.clone(),
            look: r.look,
            team: r.team,
            kind: match hud.locals.iter().find(|l| l.id == r.id) {
                Some(l) => Kind::Here { slot: l.slot },
                None if r.bot => {
                    Kind::Bot { index: 0, level: r.bot_level.unwrap_or(BotLevel::Medium) }
                }
                None => Kind::Human,
            },
            host: hud.host == Some(r.id),
            muted: hud.social.muted.contains(&r.id),
        };
        return all.into_iter().map(row).collect();
    }
    let first = s.seats.iter().map(|x| x.slot).min();
    let here = s.seats.iter().map(|seat| {
        let p = &s.settings.profiles[seat.slot];
        Row {
            id: None,
            name: p.name.clone(),
            look: p.look,
            team: None,
            kind: Kind::Here { slot: seat.slot },
            host: Some(seat.slot) == first,
            muted: false,
        }
    });
    let bots = form.bots.iter().enumerate().map(|(index, b)| Row {
        id: None,
        name: format!("Bot {}", index + 1),
        look: PlayerLook {
            color: 2 + 3 * index as u8,
            face: index as u8 % 6,
            ..Default::default()
        },
        team: b.team,
        kind: Kind::Bot { index, level: b.level },
        host: false,
        muted: false,
    });
    here.chain(bots).collect()
}

/// Whether whoever has the page open may change the rules.
pub fn editable(s: &Shared) -> bool {
    match &s.form {
        Some(f) if f.live() => {
            let host = s.hud.as_ref().and_then(|h| h.hosting());
            host.is_some() && (s.owner.is_none() || s.owner == host)
        }
        form => form.is_some(),
    }
}

/// The next team in line; for bots that are yet to come, also none in particular.
fn next_team(now: Option<u8>, teams: u8, none: bool) -> Option<u8> {
    match now {
        None => Some(0),
        Some(t) if t + 1 < teams => Some(t + 1),
        Some(_) if none => None,
        Some(_) => Some(0),
    }
}

/// What a press on somebody's team does.
fn change_team(s: &mut Shared, i: usize) -> Option<Action> {
    let row = rows(s).into_iter().nth(i)?;
    let edit = editable(s);
    let form = s.form.as_mut()?;
    let teams = form.draft.teams;
    if teams == 0 {
        return None;
    }
    match row.kind {
        Kind::Here { slot } if form.live() => {
            let hud = s.hud.as_ref()?;
            let mine = s.owner.is_none_or(|o| o == slot);
            let team = next_team(row.team, hud.settings.teams, false)?;
            (mine && hud.may_change_team())
                .then_some(Action::Send(Some(slot), ClientMsg::SetTeam { team }))
        }
        Kind::Bot { level, .. } if form.live() && edit => {
            let team = next_team(row.team, teams, false);
            Some(Action::Send(None, ClientMsg::SetBot { id: row.id?, level, team }))
        }
        Kind::Bot { index, .. } if !form.live() => {
            let bot = &mut form.bots[index];
            bot.team = next_team(bot.team, teams, true);
            None
        }
        _ => None,
    }
}
fn change_level(s: &mut Shared, i: usize) -> Option<Action> {
    let row = rows(s).into_iter().nth(i)?;
    let edit = editable(s);
    let form = s.form.as_mut()?;
    let Kind::Bot { index, level } = row.kind else { return None };
    let level = next_level(level);
    if !form.live() {
        form.bots[index].level = level;
        return None;
    }
    edit.then_some(Action::Send(None, ClientMsg::SetBot { id: row.id?, level, team: None }))
}
/// The button at the end: takes bots away, and people if possible.
fn remove(s: &mut Shared, i: usize) -> Option<Action> {
    let row = rows(s).into_iter().nth(i)?;
    let edit = editable(s);
    let form = s.form.as_mut()?;
    match row.kind {
        Kind::Bot { index, .. } if !form.live() => {
            form.remove_bot(index);
            None
        }
        Kind::Bot { .. } => {
            edit.then_some(Action::Send(None, ClientMsg::RemoveBot { id: row.id? }))
        }
        Kind::Human => {
            let kick = s.hud.as_ref().is_some_and(|h| h.can_kick());
            let target = row.id?;
            Some(if kick && edit {
                Action::Send(None, ClientMsg::Kick { target })
            } else {
                Action::Send(s.owner, ClientMsg::CallVote { target })
            })
        }
        Kind::Here { .. } => None,
    }
}

// ---------------------------------------------------------------- the page

/// Nodes that are only there at times.
type Shown = Vec<(Gd<Control>, Box<dyn Fn(&Shared) -> bool>)>;

/// What it takes to build the page.
struct Site {
    ctx: Ctx,
    shown: Rc<RefCell<Shown>>,
}

/// How a control is at the moment.
#[derive(Clone, Copy)]
struct Now {
    size: V2,
    hot: bool,
    /// Can be used.
    on: bool,
}

impl Site {
    fn when(&self, node: &Gd<Control>, f: impl Fn(&Shared) -> bool + 'static) {
        self.shown.borrow_mut().push((node.clone(), Box::new(f)));
    }

    /// A flat control. `press` changes things and says what else there is to do.
    fn pad(
        &self,
        parent: &Gd<Control>,
        r: Rect2,
        enabled: impl Fn(&Shared) -> bool + 'static,
        press: impl Fn(&mut Shared) -> Option<Action> + 'static,
        face: impl Fn(&mut Pen, &Shared, Now) + 'static,
    ) -> Gd<Button> {
        let enabled = Rc::new(enabled);
        let (c, may) = (self.ctx.clone(), enabled.clone());
        let b = bare_button(&self.ctx, parent, r, ("ui_hover", "ui_click"), move || {
            let mut s = c.shared.borrow_mut();
            let action = if may(&s) { press(&mut s) } else { None };
            drop(s);
            if let Some(a) = action {
                c.act(a);
            }
        });
        let (c, me) = (self.ctx.clone(), b.clone());
        drawn(&self.ctx, &b, move |pen| {
            let s = c.shared.borrow();
            let on = enabled(&s);
            let size = me.get_size();
            let hot = me.is_hovered() && !nav() || focused(&me);
            if focused(&me) {
                let r = Rect2::new(V2::ZERO, size).grow(5.0);
                pen.round_line(r, 19.0, 4.0, rgb(YELLOW));
            }
            face(pen, &s, Now { size, hot: hot && on, on });
        });
        b
    }

    /// One that changes the rules.
    fn knob(
        &self,
        parent: &Gd<Control>,
        r: Rect2,
        change: impl Fn(&mut Form) + 'static,
        face: impl Fn(&mut Pen, &RoomSettings, Now) + 'static,
    ) -> Gd<Button> {
        let press = move |s: &mut Shared| {
            if let Some(f) = &mut s.form {
                change(f);
            }
            None
        };
        self.pad(parent, r, editable, press, move |pen, s, now| {
            if let Some(f) = &s.form {
                face(pen, &f.draft, now);
            }
        })
    }

    /// Minus, value, plus.
    fn stepper(
        &self,
        parent: &Gd<Control>,
        r: Rect2,
        change: impl Fn(&mut RoomSettings, i32) + Clone + 'static,
        value: impl Fn(&RoomSettings) -> String + 'static,
    ) {
        let side = r.size.y;
        for (x, by) in [(r.position.x, -1), (r.end().x - side, 1)] {
            let change = change.clone();
            let at = rect(x, r.position.y, side, side);
            self.knob(
                parent,
                at,
                move |f| f.edit(|s| change(s, by)),
                move |pen, _, now| {
                    slab(pen, now, false);
                    let c = now.size / 2.0;
                    let ink = rgb(if now.on { CREAM } else { GREY });
                    pen.line(c - v2(10.0, 0.0), c + v2(10.0, 0.0), 6.0, ink);
                    if by > 0 {
                        pen.line(c - v2(0.0, 10.0), c + v2(0.0, 10.0), 6.0, ink);
                    }
                },
            );
        }
        let c = self.ctx.clone();
        let room = r.size.x - 2.0 * side - 16.0;
        sketch(&self.ctx, parent, Rect2::new(r.center(), V2::ONE), move |pen| {
            let s = c.shared.borrow();
            if let Some(f) = &s.form {
                pen.text_fit(&value(&f.draft), V2::ZERO, room, display(29.0, rgb(CREAM)));
            }
        });
    }

    /// Two choices or more, next to each other.
    fn segments<T: Copy + PartialEq + 'static>(
        &self,
        parent: &Gd<Control>,
        r: Rect2,
        choices: &[(T, &'static str)],
        get: impl Fn(&RoomSettings) -> T + Copy + 'static,
        set: impl Fn(&mut RoomSettings, T) + Copy + 'static,
    ) {
        let n = choices.len() as f32;
        let w = (r.size.x - 6.0 * (n - 1.0)) / n;
        for (i, &(value, name)) in choices.iter().enumerate() {
            let at = rect(r.position.x + i as f32 * (w + 6.0), r.position.y, w, r.size.y);
            self.knob(
                parent,
                at,
                move |f| f.edit(|s| set(s, value)),
                move |pen, s, now| {
                    let lit = get(s) == value;
                    slab(pen, now, lit);
                    let ink = rgb(if lit {
                        INK
                    } else if now.on {
                        CREAM
                    } else {
                        LILAC
                    });
                    pen.text_fit(name, now.size / 2.0, now.size.x - 12.0, display(24.0, ink));
                },
            );
        }
    }
}

/// The background of a small control.
fn slab(pen: &mut Pen, now: Now, lit: bool) {
    let r = Rect2::new(V2::ZERO, now.size);
    let color = if lit {
        rgb(YELLOW)
    } else if now.hot {
        rgb(0x6a5aa8)
    } else {
        rgb(if now.on { PANEL_HI } else { NIGHT })
    };
    pen.round(r, 15.0, color.darkened(0.4));
    pen.round(Rect2::new(r.position, r.size - v2(0.0, 4.0)), 15.0, color);
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    window_with(ctx, &root, FRAME, |s| match s.form.as_ref().map(|f| f.purpose) {
        Some(Purpose::Offline) | None => "OFFLINE GAME",
        Some(Purpose::Create { .. }) => "NEW ROOM",
        Some(Purpose::Live) => "GAME SETUP",
    });
    let site = Site { ctx: ctx.clone(), shown: Rc::default() };

    let first = tabs(&site, &root);
    for (tab, fill) in [
        (Tab::Rules, rules as fn(&Site, &Gd<Control>)),
        (Tab::Twists, twist_list),
        (Tab::Maps, map_pool),
        (Tab::Cards, card_pool),
    ] {
        let inner = layer(&root);
        fill(&site, &inner);
        site.when(&inner, move |s| s.looking.tab == tab);
    }
    presets(&site, &root);
    people(&site, &root);
    footer(&site, &root);

    // Shows and hides things.
    let (c, shown) = (ctx.clone(), site.shown.clone());
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| sync(&c, &shown));
    let mut node = PageNode::new(root, &first);
    let c = ctx.clone();
    let shown = site.shown;
    node.refresh = Box::new(move || {
        c.shared.borrow_mut().library = custom::library();
        sync(&c, &shown);
    });
    node
}

fn sync(ctx: &Ctx, shown: &Rc<RefCell<Shown>>) {
    let s = ctx.shared.borrow();
    let want: Vec<_> = shown.borrow().iter().map(|(n, f)| (n.clone(), f(&s))).collect();
    drop(s);
    for (mut node, on) in want {
        if node.is_visible() != on {
            node.set_visible(on);
        }
    }
}

fn tabs(site: &Site, root: &Gd<Control>) -> Gd<Button> {
    let all = [
        (Tab::Rules, "RULES", "crown"),
        (Tab::Twists, "TWISTS", "bolt"),
        (Tab::Maps, "MAPS", "target"),
        (Tab::Cards, "CARDS", "cards"),
    ];
    let gap = 10.0;
    let w = (BODY.size.x - 3.0 * gap) / 4.0;
    let mut first = None;
    for (i, (tab, name, icon)) in all.into_iter().enumerate() {
        let r = rect(BODY.position.x + i as f32 * (w + gap), 126.0, w, 60.0);
        let b = site.pad(
            root,
            r,
            |_| true,
            move |s| {
                s.looking.tab = tab;
                None
            },
            move |pen, s, now| {
                let on = s.looking.tab == tab;
                slab(pen, now, on);
                let ink = rgb(if on { INK } else { CREAM });
                glyph(
                    pen,
                    icon,
                    v2(34.0, 28.0),
                    14.0,
                    ink,
                    rgb(if on { YELLOW } else { PANEL_HI }),
                );
                pen.text(name, v2(60.0, 28.0), display(26.0, ink).left());
                let Some(d) = s.form.as_ref().map(|f| &f.draft) else { return };
                let count = match tab {
                    Tab::Rules => mode_short(d.mode).to_string(),
                    Tab::Twists => format!("{} on", twists(d.mutators).count()),
                    Tab::Maps => (d.maps.len() + d.custom_maps.len()).to_string(),
                    Tab::Cards => cards_left(d).to_string(),
                };
                let quiet = body(20.0, rgb(if on { 0x5a4a20 } else { LILAC })).right();
                pen.text_fit(&count, v2(now.size.x - 16.0, 29.0), 90.0, quiet);
            },
        );
        first.get_or_insert(b);
    }
    first.expect("there are tabs")
}

/// `Right away`, below what it is about.
fn note(site: &Site, parent: &Gd<Control>, at: V2, field: Field) {
    let c = site.ctx.clone();
    sketch(&site.ctx, parent, Rect2::new(at, V2::ONE), move |pen| {
        let live = c.shared.borrow().form.as_ref().is_some_and(Form::live);
        pen.text(when(field).note(live), V2::ZERO, body(18.0, rgb(LILAC)).left());
    });
}

// ---------------------------------------------------------------- rules

fn rules(site: &Site, root: &Gd<Control>) {
    let gap = 14.0;
    let w = (BODY.size.x - 3.0 * gap) / 4.0;
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        let r = rect(BODY.position.x + i as f32 * (w + gap), BODY.position.y, w, 204.0);
        site.knob(
            root,
            r,
            move |f| f.edit(|s| s.mode = mode),
            move |pen, s, now| {
                let on = s.mode == mode;
                let r = Rect2::new(V2::ZERO, now.size);
                let fill = rgb(if on {
                    0x5b3b52
                } else if now.hot {
                    0x3d3360
                } else {
                    NIGHT
                });
                let edge = rgb(if on { YELLOW } else { PANEL_HI });
                let line = if on { 5.0 } else { 3.0 };
                pen.boxed(r, 24.0, Some(fill), Some((line, edge)), None);
                let c = v2(now.size.x / 2.0, 46.0);
                pen.circle(c, 30.0, rgb(if on { ORANGE } else { PANEL_HI }));
                let hole = rgb(if on { ORANGE } else { PANEL_HI });
                glyph(pen, mode_icon(mode), c, 18.0, rgb(CREAM), hole);
                let name = display(26.0, rgb(if on { YELLOW } else { CREAM }));
                pen.text_fit(mode_name(mode), v2(c.x, 98.0), now.size.x - 24.0, name);
                pen.paragraph(
                    mode_about(mode),
                    v2(c.x, 154.0),
                    now.size.x - 32.0,
                    body(18.0, rgb(LILAC)),
                );
            },
        );
    }
    note(site, root, v2(BODY.position.x + 6.0, 416.0), Field::Mode);

    // Two columns of the rest
    let cell = |column: usize, row: usize| {
        let x = BODY.position.x + column as f32 * 562.0;
        rect(x, 436.0 + row as f32 * 102.0, 548.0, 90.0)
    };
    let titled = |r: Rect2, title: &'static str, field: Field| {
        let c = site.ctx.clone();
        sketch(&site.ctx, root, r, move |pen| {
            pen.round(Rect2::new(V2::ZERO, r.size), 20.0, rgb(NIGHT));
            let live = c.shared.borrow().form.as_ref().is_some_and(Form::live);
            let y = if live { 34.0 } else { 45.0 };
            pen.text(title, v2(20.0, y), display(25.0, rgb(CREAM)).left());
        });
        note(site, root, r.position + v2(20.0, 63.0), field);
    };
    let control = |r: Rect2, w: f32| rect(r.end().x - w - 16.0, r.position.y + 18.0, w, 54.0);

    let r = cell(0, 0);
    titled(r, "Teams", Field::Teams);
    let choices = [(0, "Off"), (2, "2"), (3, "3"), (4, "4")];
    site.segments(root, control(r, 296.0), &choices, |s| s.teams, |s, n| s.teams = n);

    let r = cell(1, 0);
    let c = site.ctx.clone();
    sketch(&site.ctx, root, r, move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        let teams = f.draft.teams > 0;
        pen.round(Rect2::new(V2::ZERO, r.size), 20.0, rgb(NIGHT));
        let y = if f.live() || !teams { 34.0 } else { 45.0 };
        let ink = rgb(if teams { CREAM } else { GREY });
        pen.text("Friendly fire", v2(20.0, y), display(25.0, ink).left());
        let hint = if teams { when(Field::FriendlyFire).note(f.live()) } else { "Needs teams" };
        pen.text(hint, v2(20.0, 63.0), body(18.0, rgb(LILAC)).left());
    });
    let choices = [(false, "Off"), (true, "On")];
    let at = control(r, 200.0);
    let friendly = layer(root);
    site.segments(&friendly, at, &choices, |s| s.friendly_fire, |s, on| s.friendly_fire = on);
    site.when(&friendly, |s| s.form.as_ref().is_some_and(|f| f.draft.teams > 0));

    let r = cell(0, 1);
    titled(r, "Rounds to win", Field::Points);
    let points = |s: &mut RoomSettings, by| {
        s.points_to_win = step(s.points_to_win, by, (1, MAX_POINTS_TO_WIN, 1));
    };
    site.stepper(root, control(r, 230.0), points, |s| s.points_to_win.to_string());

    // Whatever the mode has to be told.
    let r = cell(1, 1);
    let c = site.ctx.clone();
    sketch(&site.ctx, root, r, move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        pen.round(Rect2::new(V2::ZERO, r.size), 20.0, rgb(NIGHT));
        let Some((title, ..)) = mode_number(f.draft.mode) else {
            let quiet = body(20.0, rgb(GREY)).left();
            pen.text("Nothing else to decide for this mode", v2(20.0, 45.0), quiet);
            return;
        };
        let y = if f.live() { 34.0 } else { 45.0 };
        pen.text_fit(title, v2(20.0, y), 270.0, display(25.0, rgb(CREAM)).left());
        let hint = when(Field::ModeNumber).note(f.live());
        pen.text(hint, v2(20.0, 63.0), body(18.0, rgb(LILAC)).left());
    });
    let number = layer(root);
    site.stepper(
        &number,
        control(r, 230.0),
        |s, by| {
            if let Some((_, _, lo, hi, by_how_much)) = mode_number(s.mode) {
                let value = mode_value(s);
                *value = step(*value, by, (lo, hi, by_how_much));
            }
        },
        |s| {
            let unit = mode_number(s.mode).map_or("", |m| m.1);
            let value = *mode_value(&mut s.clone());
            if unit.is_empty() { value.to_string() } else { format!("{value} {unit}") }
        },
    );
    site.when(&number, |s| s.form.as_ref().is_some_and(|f| mode_number(f.draft.mode).is_some()));

    let r = cell(0, 2);
    titled(r, "Most players", Field::MaxPlayers);
    let most = |s: &mut RoomSettings, by| {
        s.max_players = step(s.max_players, by, (2, tumblefire_core::MAX_PLAYERS as u8, 1));
        s.bot_fill = s.bot_fill.min(s.max_players - 1);
    };
    site.stepper(root, control(r, 230.0), most, |s| s.max_players.to_string());

    let online = layer(root);
    let r = cell(1, 2);
    let c = site.ctx.clone();
    sketch(&site.ctx, &online, r, move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        pen.round(Rect2::new(V2::ZERO, r.size), 20.0, rgb(NIGHT));
        pen.text(
            "Open to",
            v2(20.0, if f.live() { 34.0 } else { 45.0 }),
            display(25.0, rgb(CREAM)).left(),
        );
        let hint = when(Field::Public).note(f.live());
        pen.text(hint, v2(20.0, 63.0), body(18.0, rgb(LILAC)).left());
    });
    let choices = [(true, "Everybody"), (false, "By code")];
    site.segments(&online, control(r, 306.0), &choices, |s| s.public, |s, p| s.public = p);
    site.when(&online, |s| match s.form.as_ref().map(|f| f.purpose) {
        Some(Purpose::Create { .. }) => true,
        Some(Purpose::Live) => !s.offline,
        _ => false,
    });
}

// ---------------------------------------------------------------- twists

fn twist_list(site: &Site, root: &Gd<Control>) {
    for (i, t) in TWISTS.iter().enumerate() {
        let x = BODY.position.x + (i % 2) as f32 * 562.0;
        let r = rect(x, BODY.position.y + (i / 2) as f32 * 122.0, 548.0, 110.0);
        site.knob(
            root,
            r,
            move |f| f.edit(|s| s.mutators.toggle(t.flag)),
            move |pen, s, now| {
                let on = s.mutators.contains(t.flag);
                let r = Rect2::new(V2::ZERO, now.size);
                let fill = rgb(if on {
                    0x5b3b52
                } else if now.hot {
                    0x3d3360
                } else {
                    NIGHT
                });
                let edge = if on { (4.0, rgb(YELLOW)) } else { (3.0, rgb(PANEL_HI)) };
                pen.boxed(r, 22.0, Some(fill), Some(edge), None);
                let disc = rgb(if on { ORANGE } else { PANEL_HI });
                pen.circle(v2(54.0, 55.0), 32.0, disc);
                glyph(pen, t.icon, v2(54.0, 55.0), 19.0, rgb(CREAM), disc);
                let name = display(27.0, rgb(if on { YELLOW } else { CREAM })).left();
                pen.text(t.name, v2(102.0, 34.0), name);
                let about = body(19.0, rgb(LILAC)).left();
                pen.paragraph(t.about, v2(102.0, 72.0), 350.0, about);
                let pill = rect(now.size.x - 86.0, 36.0, 68.0, 38.0);
                pen.round(pill, 19.0, if on { rgb(GREEN) } else { rgb(INK) });
                let knob = if on { pill.end().x - 19.0 } else { pill.position.x + 19.0 };
                pen.circle(v2(knob, 55.0), 14.0, rgb(if now.on { CREAM } else { GREY }));
            },
        );
    }
    note(site, root, v2(BODY.position.x + 6.0, 824.0), Field::Mutators);
}

// ---------------------------------------------------------------- maps

/// Previous or next page of something.
fn arrows(
    site: &Site,
    root: &Gd<Control>,
    at: V2,
    place: fn(&mut Shared) -> &mut usize,
    pages: impl Fn(&Shared) -> usize + Clone + 'static,
) {
    for (x, icon, by) in [(0.0, "left", -1i32), (130.0, "right", 1)] {
        let (count, more) = (pages.clone(), pages.clone());
        let r = rect(at.x + x, at.y, 48.0, 44.0);
        let b = site.pad(
            root,
            r,
            |_| true,
            move |s| {
                let n = count(s).max(1) as i32;
                let page = place(s);
                *page = (*page as i32 + by).rem_euclid(n) as usize;
                None
            },
            move |pen, _, now| {
                slab(pen, now, false);
                glyph(pen, icon, now.size / 2.0 - v2(0.0, 2.0), 11.0, rgb(CREAM), rgb(PANEL_HI));
            },
        );
        site.when(&b.upcast(), move |s| more(s) > 1);
    }
}
fn page_number(pen: &mut Pen, at: V2, page: usize, pages: usize) {
    if pages > 1 {
        let text = format!("{}/{pages}", page + 1);
        pen.text(&text, at + v2(89.0, 21.0), display(23.0, rgb(LILAC)));
    }
}

enum Entry<'a> {
    BuiltIn(&'a MapDef),
    Custom(Box<Custom>),
}

fn built_in() -> &'static [MapDef] {
    static MAPS: std::sync::OnceLock<Vec<MapDef>> = std::sync::OnceLock::new();
    MAPS.get_or_init(maps::all)
}

/// The built-in ones, then those people have made.
fn entry(s: &Shared, i: usize) -> Option<Entry<'static>> {
    let own = built_in();
    if let Some(m) = own.get(i) {
        return Some(Entry::BuiltIn(m));
    }
    let chosen = &s.form.as_ref()?.draft.custom_maps;
    let custom = custom::offered(chosen, &s.library).into_iter().nth(i - own.len())?;
    Some(Entry::Custom(Box::new(custom)))
}
fn map_pages(s: &Shared) -> usize {
    let chosen = s.form.as_ref().map_or(&[][..], |f| &f.draft.custom_maps);
    (built_in().len() + custom::offered(chosen, &s.library).len()).div_ceil(MAPS_PER_PAGE)
}

fn map_pool(site: &Site, root: &Gd<Control>) {
    let (x, y) = (BODY.position.x, BODY.position.y);
    let c = site.ctx.clone();
    sketch(&site.ctx, root, rect(x, y, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        let n = f.draft.maps.len() + f.draft.custom_maps.len();
        let text = if n == 1 { "Just one map".to_string() } else { format!("{n} maps in the mix") };
        pen.text(&text, v2(6.0, 20.0), display(26.0, rgb(CREAM)).left());
        let w = pen.width(&text, display(26.0, rgb(CREAM)));
        let hint = when(Field::Maps).note(f.live());
        pen.text(hint, v2(w + 24.0, 21.0), body(18.0, rgb(LILAC)).left());
        page_number(pen, v2(932.0, 0.0), s.looking.maps, map_pages(&s));
    });
    arrows(site, root, v2(x + 932.0, y), |s| &mut s.looking.maps, map_pages);
    for (dx, name, all) in [(660.0, "ALL", true), (790.0, "NONE", false)] {
        site.knob(
            root,
            rect(x + dx, y, 120.0, 44.0),
            move |f| {
                f.edit(|s| {
                    s.maps = built_in().iter().map(|m| maps::slug(&m.name)).collect();
                    if !all {
                        // One has to be left.
                        s.maps.truncate(1);
                        s.custom_maps.clear();
                    }
                });
            },
            move |pen, _, now| {
                slab(pen, now, false);
                let ink = rgb(if now.on { CREAM } else { GREY });
                pen.text(name, now.size / 2.0 - v2(0.0, 2.0), display(22.0, ink));
            },
        );
    }

    let (w, h) = (176.0, 99.0);
    for i in 0..MAPS_PER_PAGE {
        let at = v2(x + (i % 6) as f32 * 187.0, y + 58.0 + (i / 6) as f32 * 144.0);
        let mut picture = Control::new_alloc();
        picture.set_mouse_filter(MouseFilter::IGNORE);
        picture.set_clip_contents(true);
        place(root, &picture, Rect2::new(at, v2(w, h)));
        let showing: Rc<RefCell<Option<(MapDef, Picture)>>> = Rc::default();
        let place_of = move |s: &Shared| s.looking.maps * MAPS_PER_PAGE + i;
        let b = site.pad(
            root,
            Rect2::new(at, v2(w, h + 24.0)),
            editable,
            move |s| {
                let entry = entry(s, place_of(s))?;
                let form = s.form.as_mut()?;
                match entry {
                    Entry::BuiltIn(m) => form.toggle_map(&maps::slug(&m.name)),
                    Entry::Custom(c) => {
                        let mut fits = true;
                        form.edit(|s| fits = custom::toggle(&mut s.custom_maps, &c.map));
                        if !fits {
                            let why = format!("no more than {MAX_CUSTOM_MAPS} custom maps");
                            form.error = Some((why, 0.0));
                        }
                    }
                }
                None
            },
            move |pen, s, now| {
                let Some(form) = &s.form else { return };
                let Some(entry) = entry(s, place_of(s)) else { return };
                let (map, on, own) = match &entry {
                    Entry::BuiltIn(m) => {
                        (*m, form.draft.maps.contains(&maps::slug(&m.name)), false)
                    }
                    Entry::Custom(c) => (&c.map, form.draft.custom_maps.contains(&c.map), true),
                };
                let mut showing = showing.borrow_mut();
                // One per frame, as they take a moment.
                if showing.as_ref().is_none_or(|(m, _)| m != map) && paint_now() {
                    let picture = Picture::new(picture.get_canvas_item(), map, w);
                    *showing = Some((map.clone(), picture));
                }
                let r = rect(0.0, 0.0, w, h);
                if showing.is_none() {
                    pen.round(r, 12.0, rgb(NIGHT));
                }
                if !on {
                    pen.fill(r, rgb(INK).with_alpha(if now.hot { 0.45 } else { 0.66 }));
                }
                let edge = rgb(if on {
                    YELLOW
                } else if now.hot {
                    LILAC
                } else {
                    PANEL_HI
                });
                pen.round_line(r.grow(2.0), 12.0, if on { 5.0 } else { 4.0 }, edge);
                if on {
                    let c = v2(w - 18.0, 18.0);
                    pen.circle(c, 16.0, rgb(INK));
                    pen.circle(c, 13.0, rgb(GREEN));
                    glyph(pen, "check", c, 7.0, rgb(INK), rgb(GREEN));
                }
                if own {
                    pen.round(rect(6.0, 6.0, 74.0, 24.0), 9.0, rgb(PURPLE));
                    pen.text("CUSTOM", v2(43.0, 18.0), display(15.0, rgb(CREAM)));
                }
                let ink = rgb(if on { CREAM } else { LILAC });
                pen.text_fit(&map.name, v2(w / 2.0, h + 13.0), w - 8.0, display(18.0, ink));
            },
        );
        site.when(&b.upcast(), move |s| entry(s, place_of(s)).is_some());
    }
}

/// Whether there is time for something slow in this frame.
fn paint_now() -> bool {
    thread_local!(static LAST: std::cell::Cell<f32> = const { std::cell::Cell::new(-1.0) });
    let now = time();
    LAST.replace(now) != now
}

// ---------------------------------------------------------------- cards

fn found(s: &Shared) -> Vec<&'static CardDef> {
    let mut all: Vec<_> = CARDS.iter().filter(|c| matches(c, &s.looking.search)).collect();
    // Banned ones are easier to find in front, unless one is looking for something.
    if s.looking.search.is_empty() {
        all.sort_by_key(|c| c.name);
    }
    all
}
fn card_pages(s: &Shared) -> usize {
    found(s).len().div_ceil(CARDS_PER_PAGE)
}

fn card_pool(site: &Site, root: &Gd<Control>) {
    let (x, y) = (BODY.position.x, BODY.position.y);
    let mut search = line_edit(root, rect(x, y, 360.0, 48.0), "", 24, 24);
    search.set_placeholder("Search cards");
    let c = site.ctx.clone();
    search.signals().text_changed().connect(move |text: GString| {
        let mut s = c.shared.borrow_mut();
        (s.looking.search, s.looking.cards) = (text.to_string(), 0);
    });
    let c = site.ctx.clone();
    sketch(&site.ctx, root, rect(x, y, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        let text = format!("{} of {} in the deck", cards_left(&f.draft), CARDS.len());
        pen.text(&text, v2(384.0, 14.0), display(22.0, rgb(CREAM)).left());
        let hint = if f.live() { when(Field::Cards).note(true) } else { "Click to leave out" };
        pen.text(hint, v2(384.0, 38.0), body(17.0, rgb(LILAC)).left());
        page_number(pen, v2(932.0, 0.0), s.looking.cards, card_pages(&s));
        if found(&s).is_empty() {
            let at = v2(BODY.size.x / 2.0, 300.0);
            pen.text("No card like that", at, display(34.0, rgb(GREY)));
        }
    });
    arrows(site, root, v2(x + 932.0, y), |s| &mut s.looking.cards, card_pages);
    site.knob(
        root,
        rect(x + 720.0, y, 190.0, 44.0),
        |f| f.edit(|s| s.banned_cards.clear()),
        |pen, s, now| {
            slab(pen, now, false);
            let any = !s.banned_cards.is_empty();
            let ink = rgb(if now.on && any { CREAM } else { GREY });
            pen.text("ALLOW ALL", now.size / 2.0 - v2(0.0, 2.0), display(22.0, ink));
        },
    );
    let (w, h, gap) = (270.0, 66.0, 10.0);
    for i in 0..CARDS_PER_PAGE {
        let at = v2(x + (i % 4) as f32 * (w + gap), y + 58.0 + (i / 4) as f32 * (h + 7.0));
        let card = move |s: &Shared| found(s).get(s.looking.cards * CARDS_PER_PAGE + i).copied();
        let b = site.pad(
            root,
            Rect2::new(at, v2(w, h)),
            editable,
            move |s| {
                let id = card(s)?.id;
                s.form.as_mut()?.toggle_card(id);
                None
            },
            move |pen, s, now| {
                let (Some(def), Some(form)) = (card(s), &s.form) else { return };
                let r = Rect2::new(V2::ZERO, now.size);
                cards::line(pen, def.id, r, now.hot);
                if form.draft.banned_cards.contains(&def.id) {
                    pen.round(r, 13.0, rgb(INK).with_alpha(0.72));
                    let c = v2(34.0, h / 2.0);
                    pen.circle(c, 20.0, rgb(RED));
                    glyph(pen, "cross", c, 10.0, rgb(CREAM), rgb(RED));
                    pen.round_line(r, 13.0, 3.0, rgb(RED).with_alpha(0.8));
                }
            },
        );
        site.when(&b.upcast(), move |s| card(s).is_some());
    }
}

// ---------------------------------------------------------------- ready-made rules

fn presets(site: &Site, root: &Gd<Control>) {
    let gap = 8.0;
    let w = (BODY.size.x - 5.0 * gap) / 6.0;
    for (i, p) in PRESETS.iter().enumerate() {
        let r = rect(BODY.position.x + i as f32 * (w + gap), 856.0, w, 56.0);
        site.knob(
            root,
            r,
            move |f| f.edit(|s| p.apply(s)),
            move |pen, s, now| {
                let on = p.is_on(s);
                slab(pen, now, on);
                let ink = rgb(if on {
                    INK
                } else if now.on {
                    CREAM
                } else {
                    LILAC
                });
                let hole = rgb(if on { YELLOW } else { PANEL_HI });
                glyph(pen, p.icon, v2(26.0, 26.0), 11.0, ink, hole);
                let room = now.size.x - 54.0;
                pen.text_fit(p.name, v2(46.0, 26.0), room, display(21.0, ink).left());
            },
        );
    }
}

// ---------------------------------------------------------------- people

fn people(site: &Site, root: &Gd<Control>) {
    let c = site.ctx.clone();
    sketch(&site.ctx, root, SIDE, move |pen| {
        let s = c.shared.borrow();
        let Some(form) = &s.form else { return };
        pen.round(Rect2::new(V2::ZERO, SIDE.size), 28.0, rgb(0x2b2440));
        let all = rows(&s);
        pen.text("PLAYERS", v2(22.0, 32.0), display(27.0, rgb(YELLOW)).left());
        let fill = form.draft.bot_fill as usize;
        let count = if form.live() || all.len() >= fill {
            format!("{} of {}", all.len(), form.draft.max_players)
        } else {
            format!("{} + {} bots to fill up", all.len(), fill - all.len())
        };
        pen.text(&count, v2(150.0, 33.0), body(21.0, rgb(LILAC)).left());
        if let Some(hud) = s.hud.as_ref().filter(|_| form.live()) {
            if !s.offline {
                let host = hud.host.map_or("nobody".into(), |id| hud.who(id).name);
                let text = format!("Host: {host}");
                let style = body(21.0, rgb(CREAM)).right();
                pen.text_fit(&text, v2(SIDE.size.x - 20.0, 33.0), 270.0, style);
            }
            let watching: Vec<_> = hud.spectators().map(|r| r.name.as_str()).collect();
            if !watching.is_empty() {
                glyph(pen, "eye", v2(36.0, 520.0), 11.0, rgb(LILAC), rgb(NIGHT));
                let text = format!("Watching: {}", watching.join(", "));
                pen.text_fit(&text, v2(58.0, 520.0), 510.0, body(19.0, rgb(LILAC)).left());
            }
        }
        for (i, row) in all.iter().take(ROWS).enumerate() {
            draw_row(pen, &s, row, 56.0 + i as f32 * 56.0);
        }
    });
    let x = SIDE.position.x;
    for i in 0..ROWS {
        let y = SIDE.position.y + 56.0 + i as f32 * 56.0;
        let is =
            move |s: &Shared, f: fn(&Row, &Shared) -> bool| rows(s).get(i).is_some_and(|r| f(r, s));
        // Team
        let b = site.pad(
            root,
            rect(x + 62.0, y + 4.0, 42.0, 42.0),
            |_| true,
            move |s| change_team(s, i),
            move |pen, s, now| {
                let team = rows(s).get(i).and_then(|r| r.team);
                let c = now.size / 2.0;
                if now.hot {
                    pen.circle(c, 21.0, rgb(PANEL_HI));
                }
                match team {
                    Some(t) => emblem(pen, c, 13.0, t),
                    None => {
                        pen.ring(c, 12.0, 3.0, rgb(GREY));
                        pen.text("?", c, display(17.0, rgb(GREY)));
                    }
                }
            },
        );
        site.when(&b.upcast(), move |s| {
            s.form.as_ref().is_some_and(|f| f.draft.teams > 0)
                && is(s, |r, s| {
                    let live = s.form.as_ref().is_some_and(Form::live);
                    r.team.is_some() || (!live && matches!(r.kind, Kind::Bot { .. }))
                })
        });
        // How good a bot is
        let b = site.pad(
            root,
            rect(x + 352.0, y + 5.0, 132.0, 42.0),
            editable,
            move |s| change_level(s, i),
            move |pen, s, now| {
                let Some(Row { kind: Kind::Bot { level, .. }, .. }) = rows(s).into_iter().nth(i)
                else {
                    return;
                };
                level_face(pen, now, Some(level));
            },
        );
        site.when(&b.upcast(), move |s| is(s, |r, _| matches!(r.kind, Kind::Bot { .. })));
        // Not to hear from somebody
        let b = site.pad(
            root,
            rect(x + 494.0, y + 5.0, 42.0, 42.0),
            |_| true,
            move |s| rows(s).get(i)?.id.map(Action::Mute),
            move |pen, s, now| {
                let muted = rows(s).get(i).is_some_and(|r| r.muted);
                slab(pen, now, false);
                let c = now.size / 2.0 - v2(0.0, 2.0);
                let ink = rgb(if muted { GREY } else { CREAM });
                glyph(pen, "chat", c, 11.0, ink, rgb(PANEL_HI));
                if muted {
                    pen.line(c + v2(-13.0, 12.0), c + v2(13.0, -12.0), 5.0, rgb(RED));
                }
            },
        );
        site.when(&b.upcast(), move |s| is(s, |r, _| r.kind == Kind::Human));
        // Out
        let b = site.pad(
            root,
            rect(x + 544.0, y + 5.0, 42.0, 42.0),
            |_| true,
            move |s| remove(s, i),
            move |pen, s, now| {
                let human = rows(s).get(i).is_some_and(|r| r.kind == Kind::Human);
                let color = if now.hot { rgb(RED) } else { rgb(PANEL_HI) };
                let r = Rect2::new(V2::ZERO, now.size - v2(0.0, 4.0));
                pen.round(Rect2::new(v2(0.0, 0.0), now.size), 15.0, color.darkened(0.4));
                pen.round(r, 15.0, color);
                let icon = if human { "boot" } else { "cross" };
                glyph(pen, icon, r.center(), 10.0, rgb(CREAM), color);
            },
        );
        site.when(&b.upcast(), move |s| {
            is(s, |r, s| match r.kind {
                Kind::Bot { .. } => editable(s),
                Kind::Human => true,
                Kind::Here { .. } => false,
            })
        });
    }

    // More of them
    let y = SIDE.position.y + 548.0;
    let host = layer(root);
    site.when(&host, editable);
    let level = |s: &Shared| s.looking.level.unwrap_or(BotLevel::Medium);
    site.pad(
        &host,
        rect(x + 20.0, y, 270.0, 54.0),
        |_| true,
        move |s| {
            let level = level(s);
            let form = s.form.as_mut()?;
            if form.live() {
                return Some(Action::Send(None, ClientMsg::AddBot { level, team: None }));
            }
            form.add_bot(level);
            None
        },
        |pen, _, now| {
            slab(pen, now, false);
            glyph(pen, "plus", v2(34.0, 25.0), 11.0, rgb(CREAM), rgb(PANEL_HI));
            pen.text("ADD A BOT", v2(60.0, 25.0), display(25.0, rgb(CREAM)).left());
        },
    );
    site.pad(
        &host,
        rect(x + 300.0, y, 132.0, 54.0),
        |_| true,
        move |s| {
            s.looking.level = Some(next_level(level(s)));
            None
        },
        move |pen, s, now| level_face(pen, now, Some(level(s))),
    );
    let b = site.pad(
        &host,
        rect(x + 442.0, y, 134.0, 54.0),
        |_| true,
        |_| Some(Action::Send(None, ClientMsg::ShuffleTeams)),
        |pen, _, now| {
            slab(pen, now, false);
            pen.text("SHUFFLE", now.size / 2.0 - v2(0.0, 2.0), display(22.0, rgb(CREAM)));
        },
    );
    site.when(&b.upcast(), |s| {
        let live = s.form.as_ref().is_some_and(Form::live);
        live && s.hud.as_ref().is_some_and(|h| h.may_change_team())
    });
    let c = site.ctx.clone();
    let y = y + 66.0;
    sketch(&site.ctx, root, rect(x, y, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        // A bot that is added takes the place of one that only fills up.
        let filled = f.live() && f.draft.bot_fill > 0 && editable(&s);
        let hint = if filled { "Counts those you add" } else { "" };
        let y = if hint.is_empty() { 27.0 } else { 17.0 };
        pen.text("Fill up with bots to", v2(24.0, y), body(21.0, rgb(CREAM)).left());
        pen.text(hint, v2(24.0, 41.0), body(17.0, rgb(LILAC)).left());
        if !editable(&s) {
            let n = f.draft.bot_fill;
            let kind = f.draft.bot_level.map_or("mixed", level_name).to_lowercase();
            let text = if n == 0 { "never".into() } else { format!("{n} ({kind})") };
            pen.text(&text, v2(576.0, 27.0), display(24.0, rgb(LILAC)).right());
        }
    });
    let fill = |s: &mut RoomSettings, by| {
        s.bot_fill = step(s.bot_fill, by, (0, s.max_players - 1, 1));
    };
    site.stepper(&host, rect(x + 232.0, y, 200.0, 54.0), fill, |s| match s.bot_fill {
        0 => "never".into(),
        n => n.to_string(),
    });
    site.knob(
        &host,
        rect(x + 442.0, y, 134.0, 54.0),
        |f| {
            f.edit(|s| {
                s.bot_level = match s.bot_level {
                    None => Some(BotLevel::Beginner),
                    Some(BotLevel::Expert) => None,
                    Some(l) => Some(next_level(l)),
                }
            })
        },
        |pen, s, now| level_face(pen, now, s.bot_level),
    );
    // What is still to come
    let c = site.ctx.clone();
    sketch(&site.ctx, root, rect(x, y + 72.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let Some(f) = &s.form else { return };
        let hud = s.hud.as_ref().filter(|_| f.live());
        let text = if !editable(&s) {
            "Only the host can change the rules"
        } else if f.busy() {
            "Telling everybody..."
        } else if let Some(text) = hud.and_then(|h| pending(&h.settings, &h.setup)) {
            text
        } else {
            return;
        };
        pen.text_fit(text, v2(298.0, 6.0), 560.0, body(19.0, rgb(YELLOW)));
    });
}

/// `None`: some of each.
fn level_face(pen: &mut Pen, now: Now, level: Option<BotLevel>) {
    slab(pen, now, false);
    let c = now.size / 2.0 - v2(0.0, 2.0);
    let (name, color) = level.map_or(("Mixed", CREAM), |l| (level_name(l), level_color(l)));
    let ink = mix(rgb(color), Color::WHITE, 0.4);
    let style = display(20.0, ink);
    pen.text_fit(name, c - v2(0.0, 6.0), now.size.x - 14.0, style);
    match level {
        Some(l) => tier_dots(pen, c + v2(0.0, 12.0), l),
        None => {
            for (i, l) in BotLevel::ALL.into_iter().enumerate() {
                let at = c + v2((i as f32 - 2.0) * 9.0, 12.0);
                pen.circle(at, 3.2, rgb(level_color(l)));
            }
        }
    }
}

fn draw_row(pen: &mut Pen, s: &Shared, row: &Row, y: f32) {
    let r = rect(10.0, y, SIDE.size.x - 20.0, 52.0);
    let here = matches!(row.kind, Kind::Here { .. });
    pen.round(r, 16.0, rgb(if here { 0x51447f } else { PANEL }));
    if let Some(t) = row.team {
        pen.round_line(r, 16.0, 3.0, team_color(t).with_alpha(0.8));
    }
    let mid = r.center().y;
    let teams = s.form.as_ref().is_some_and(|f| f.draft.teams > 0);
    let pose = Pose { dead: false, ..Default::default() };
    blob(pen, v2(38.0, mid + 3.0), 17.0, PlayerLook { hat: 0, ..row.look }, pose);
    if let Kind::Here { slot } = row.kind
        && s.couch()
    {
        badge(pen, v2(24.0, mid + 14.0), slot, player_color(row.look), 12.0);
    }
    let left = if teams { 114.0 } else { 70.0 };
    let bot = matches!(row.kind, Kind::Bot { .. });
    let end = if bot { 344.0 } else { 440.0 };
    let name = display(23.0, rgb(CREAM)).left();
    let w = pen.width(&row.name, name).min(end - left);
    pen.text_fit(&row.name, v2(left, mid), end - left, name);
    if row.host && !s.offline {
        glyph(pen, "crown", v2(left + w + 20.0, mid), 10.0, rgb(YELLOW), rgb(PANEL));
    }
    if here {
        let hint = match row.team.filter(|_| teams) {
            Some(t) => team_title(t),
            None if s.couch() => String::new(),
            None => "YOU".into(),
        };
        pen.text(&hint, v2(572.0, mid), display(18.0, rgb(LILAC)).right());
    }
}

// ---------------------------------------------------------------- the end of it

fn footer(site: &Site, root: &Gd<Control>) {
    let ctx = &site.ctx;
    let (y, h) = (926.0, 64.0);
    let c = ctx.clone();
    let r = rect(BODY.position.x, y, 200.0, h);
    let back = button(ctx, root, r, "BACK", GREY, move || c.act(Action::Back));
    site.when(&back.upcast(), |s| !s.form.as_ref().is_some_and(Form::live));
    let c = ctx.clone();
    let go = move || {
        let live = c.shared.borrow().form.as_ref().is_some_and(Form::live);
        c.act(if live { Action::Back } else { Action::Start });
    };
    let c = ctx.clone();
    button_with(ctx, root, rect(1236.0, 872.0, 596.0, 104.0), ORANGE, go, move |pen, size| {
        let s = c.shared.borrow();
        let label = match s.form.as_ref().map(|f| f.purpose) {
            Some(Purpose::Create { .. }) => "OPEN THE ROOM",
            Some(Purpose::Live) => "DONE",
            _ => "START",
        };
        let style = display(46.0, rgb(CREAM)).outline(3.0);
        let style = style.outline_color(rgb(INK).with_alpha(0.35));
        pen.text_fit(label, size / 2.0, size.x - 40.0, style);
    });
    let c = ctx.clone();
    sketch(ctx, root, rect(310.0, y, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let Some((error, age)) = s.form.as_ref().and_then(|f| f.error.as_ref()) else { return };
        let shake = (1.0 - (*age as f32 / 0.4).min(1.0)) * (*age as f32 * 60.0).sin() * 8.0;
        let text = sentence(error);
        let style = body(24.0, rgb(CREAM)).left();
        let w = pen.width(&text, style).min(800.0) + 80.0;
        pen.round(rect(shake, 4.0, w, 54.0), 20.0, rgb(0x8d2338));
        pen.circle(v2(30.0 + shake, 31.0), 15.0, rgb(RED));
        pen.text("!", v2(30.0 + shake, 31.0), display(24.0, rgb(CREAM)));
        pen.text_fit(&text, v2(58.0 + shake, 31.0), 800.0, style);
    });
}

fn sentence(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_go_round() {
        assert_eq!(next_team(None, 2, true), Some(0));
        assert_eq!(next_team(Some(0), 2, true), Some(1));
        assert_eq!(next_team(Some(1), 2, true), None);
        assert_eq!(next_team(Some(1), 2, false), Some(0));
        assert_eq!(next_team(Some(3), 2, false), Some(0), "one that is gone");
    }

    #[test]
    fn everything_is_inside_the_window() {
        assert!(FRAME.encloses(BODY) && FRAME.encloses(SIDE));
        assert!(!BODY.intersects(SIDE));
        assert!(56.0 + ROWS as f32 * 56.0 <= 510.0);
    }
}
