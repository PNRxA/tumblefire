//! Games between friends without a server: typing a friend's code, the page of a host with their
//! own code, and what both see of that during the game. What there is to show comes from
//! [`crate::net::online`].

use super::blob::{Pose, blob};
use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, window, window_with};
use super::{Action, Ctx, Page, Shared};
use crate::app::{Kept, Remedy, Via};
use crate::net::online::{CODE_LEN, Line, Role, Route, Status, View, code, tidy};
use godot::builtin::Side;
use godot::classes::{Button, Control, DisplayServer, InputEvent, LineEdit};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tumblefire_core::protocol::{ClientMsg, PlayerId, PlayerLook, RosterEntry};

/// Shown wherever this cannot be used.
pub const NOT_SET_UP: &str = "Online play is not set up in this build";
/// So many people fit into the list of the host. There are more only if many watch.
const PEOPLE: usize = 8;
/// How long a button waits to be pressed again.
const SURE: f32 = 3.0;
/// How long a button says that it has copied something.
const COPIED: f32 = 1.6;

/// The two choices about our address, each on the page where the game begins that it is for. And
/// what has become of the first one in the game that runs here, if that cannot be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hide {
    Hosting,
    Joining,
    Running,
}

pub const HIDE: &str = "Hide my IP address (slower)";

impl Hide {
    /// Whether the switch is on, and, if it cannot be moved at the moment, why.
    fn state(self, s: &Shared) -> (bool, Option<&'static str>) {
        match self {
            Self::Hosting => (s.settings.hide_hosting, None),
            Self::Joining => match s.kept {
                Some(Kept::Everyone) => (true, Some("This host hides everyone's IP address.")),
                Some(Kept::Mine(hide)) => {
                    (hide, Some("That is how you joined the game. Go BACK to choose again."))
                }
                None => (s.settings.hide_joining, None),
            },
            Self::Running => (s.online.hidden, None),
        }
    }
    /// What a press on the switch leads to.
    fn toggle(self, s: &mut Shared) -> Option<Action> {
        if self.state(s).1.is_some() {
            return None;
        }
        let choice = match self {
            Self::Hosting => &mut s.settings.hide_hosting,
            Self::Joining => &mut s.settings.hide_joining,
            Self::Running => return s.online.hidden.then_some(Action::StopHiding),
        };
        *choice = !*choice;
        Some(Action::SettingsChanged)
    }
    /// What everybody should know before they do this: about our address, and about theirs.
    pub fn privacy(self, s: &Shared) -> [&'static str; 2] {
        privacy(self, self.state(s).0)
    }
}

/// Who sees whose address, in a game that begins or began like that. A host who hides does it for
/// everybody, or only for themselves if their game is an old one; a guest, only for themselves. We
/// do not know what the others do.
fn privacy(what: Hide, hidden: bool) -> [&'static str; 2] {
    let theirs = "You may see theirs, unless they hide it.";
    match (what, hidden) {
        (Hide::Joining, false) => {
            ["The host can see your IP address, unless they hide everyone's.", theirs]
        }
        (Hide::Joining, true) => ["The host cannot see your IP address.", theirs],
        (_, false) => ["Your guests can see your IP address.", theirs],
        (_, true) => {
            ["Your guests cannot see your IP address.", "Your friends' addresses are hidden too."]
        }
    }
}

/// Why nobody can join, and what the host can do about it.
const CANNOT_HIDE: &str = "The Lilypad server is too old to hide IP addresses, so nobody can join. \
                           Have it updated, and the code appears by itself. Or switch off hiding \
                           below: guests can see your address then.";

/// What nobody can rule out, whatever is switched on.
pub const TRUST: &str = "Whoever runs the Lilypad server sees everybody's IP address, and \
                         could read or change the game.";

/// `direct, 23 ms`
pub fn line_text(line: Line) -> String {
    format!("{}, {} ms", route_text(line.route), line.ping)
}
fn route_text(route: Route) -> &'static str {
    match route {
        Route::Direct => "direct",
        Route::Relayed => "relayed",
    }
}

/// People in the room who are not on this machine.
fn others(s: &Shared) -> Vec<&RosterEntry> {
    let Some(hud) = &s.hud else { return vec![] };
    let here = |id| hud.locals.iter().any(|l| l.id == id);
    hud.roster.values().filter(|r| !r.bot && !here(r.id)).collect()
}
/// How many people a host would leave behind.
pub fn left_behind(s: &Shared) -> usize {
    if s.online.role == Role::Host { others(s).len() } else { 0 }
}

impl Shared {
    /// What to call the room, unless it is on this machine alone. The code of a game that runs
    /// here is only for the eyes of the host.
    pub fn room_name(&self) -> Option<String> {
        let hud = self.hud.as_ref().filter(|_| !self.offline)?;
        Some(match self.online.role {
            Role::None => format!("room {}", hud.room.code),
            Role::Host => "hosted here".into(),
            Role::Guest => "a friend's game".into(),
        })
    }
    /// The code to give to others, if that is up to us.
    pub fn code_to_share(&self) -> Option<String> {
        let hud = self.hud.as_ref().filter(|_| !self.offline)?;
        match self.online.role {
            Role::None => Some(hud.room.code.clone()),
            Role::Host => self.online.code.clone(),
            Role::Guest => None,
        }
    }
}

/// The switch for that, with its words in front of it. Both can be pressed.
pub fn hide_switch(ctx: &Ctx, parent: &Gd<Control>, r: Rect2, what: Hide) -> Gd<Button> {
    let c = ctx.clone();
    let b = bare_button(ctx, parent, r, ("ui_hover", "ui_click"), move || {
        let action = what.toggle(&mut c.shared.borrow_mut());
        if let Some(action) = action {
            c.act(action);
        }
    });
    let (c, mut me, mut shown) = (ctx.clone(), b.clone(), 0.0);
    drawn(ctx, &b, move |pen| {
        let (on, locked) = what.state(&c.shared.borrow());
        ease_to(&mut shown, on as u8 as f32, 18.0);
        let size = me.get_size();
        let r = rect(size.x - 98.0, (size.y - 40.0) / 2.0, 94.0, 40.0);
        if focused(&me) {
            pen.focus_ring(Rect2::new(V2::ZERO, size));
        } else if me.is_hovered() && locked.is_none() {
            pen.fill(r.grow(6.0), rgb(YELLOW));
        }
        let words = body(27.0, rgb(if locked.is_some() { PAPER_EDGE } else { PAPER })).left();
        pen.text_fit(HIDE, v2(8.0, size.y / 2.0), r.position.x - 24.0, words);
        pen.switch(r, shown, locked.is_some());
        if me.is_disabled() != locked.is_some() {
            me.set_disabled(locked.is_some());
        }
    });
    b
}

// ---------------------------------------------------------------- joining

/// Everything a code can consist of: for those who hold a gamepad.
const KEYS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Where the dash goes.
const HALF: usize = CODE_LEN / 2;

/// How many letters and digits.
fn sound(text: &str) -> usize {
    text.chars().filter(char::is_ascii_alphanumeric).count()
}

/// What a field for the code of a friend makes of a text from elsewhere: a code, or a part of one.
/// `None` if that is a longer text without any.
pub fn read(text: &str) -> Option<String> {
    match sound(text) {
        0 => None,
        1..=CODE_LEN => Some(tidy(text)),
        _ => find_code(text),
    }
}

/// Somebody has changed the text in the field from `before` to `now`, by typing, deleting or
/// pasting, and the caret is at `caret` in that. How it is to look, and where the caret goes.
/// `None` if there is no code in what they have pasted.
fn retyped(before: &str, now: &str, caret: usize) -> Option<(String, usize)> {
    let end = |text: String| (text.len(), text);
    let left: String = now.chars().take(caret).collect();
    // What came in, if nothing was replaced by it.
    let more = now.chars().count().saturating_sub(before.chars().count());
    let from = left.chars().count().saturating_sub(more);
    let new: String = left.chars().skip(from).collect();
    let rest: String = left.chars().take(from).chain(now.chars().skip(caret)).collect();
    let added = more > 0 && rest == before;
    let (at, text) = if added && sound(&new) >= CODE_LEN {
        end(read(&new)?)
    } else if added && sound(now) > CODE_LEN {
        // Nothing falls off the end because of another letter in the middle.
        (from, before.into())
    } else if sound(now) > CODE_LEN {
        end(read(now)?)
    } else {
        let (text, n) = (tidy(now), sound(&left));
        // Next to the dash, it stays on the side where it was.
        let behind = n > HALF || n == HALF && left.ends_with('-');
        (n + (behind && text.len() > HALF) as usize, text)
    };
    Some((text, at))
}

/// The same after a press on DELETE, which is for whoever has no key for it.
fn shortened(text: &str, caret: usize) -> (String, usize) {
    // Of what is behind the caret at the very beginning, the last.
    let caret = if caret == 0 { text.len() } else { caret };
    let (left, right) = text.split_at(caret.min(text.len()));
    let mut left = left.trim_end_matches('-').to_string();
    left.pop();
    let at = left.len();
    retyped(text, &format!("{left}{right}"), at).expect("nothing was pasted")
}

/// The code of a friend somewhere in a text, such as a message that was copied as a whole. Some
/// words look like codes as well, so the one that looks most like it was given out by the game is
/// taken.
pub fn find_code(text: &str) -> Option<String> {
    // Letters and digits without anything else in between, and where they are.
    let mut words: Vec<(usize, usize)> = vec![];
    for (i, _) in text.char_indices().filter(|(_, c)| c.is_ascii_alphanumeric()) {
        match words.last_mut().filter(|w| w.1 == i) {
            Some(word) => word.1 = i + 1,
            None => words.push((i, i + 1)),
        }
    }
    let digits = |part: &str| part.contains(|c: char| c.is_ascii_digit());
    let small = |part: &str| part.contains(|c: char| c.is_ascii_lowercase());
    let mut best: Option<(u8, String)> = None;
    let mut consider = |rank: u8, part: &str| {
        if let Some(code) = code(part)
            && best.as_ref().is_none_or(|b| b.0 < rank)
        {
            best = Some((rank, code));
        }
    };
    // Nearly all codes have digits, and nearly no words.
    for &(from, to) in &words {
        if digits(&text[from..to]) {
            consider(3, &text[from..to]);
        }
    }
    for pair in words.windows(2).filter(|w| w.iter().all(|w| w.1 - w.0 == HALF)) {
        let (part, between) = (&text[pair[0].0..pair[1].1], text[pair[0].1..pair[1].0].trim());
        let both = pair.iter().all(|w| digits(&text[w.0..w.1]));
        match between {
            "-" | "\u{2010}" | "\u{2011}" | "\u{2013}" if digits(part) => consider(5, part),
            "-" | "\u{2010}" | "\u{2011}" | "\u{2013}" => {
                consider(if small(part) { 1 } else { 4 }, part)
            }
            "" if digits(part) => consider(if both { 2 } else { 1 }, part),
            _ => {}
        }
    }
    best.map(|b| b.1)
}

/// Where somebody types the code of a friend.
pub fn friend(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    // Also where one ends up after a code that nobody has.
    let wrong = |s: &Shared| {
        matches!(s.remedy, Remedy::EnterCode(_)) && matches!(s.via, Some(Via::Code(_)))
    };
    let frame = rect(420.0, 110.0, 1080.0, 860.0);
    window_with(
        ctx,
        &root,
        frame,
        move |s| {
            if wrong(s) { "COULDN'T JOIN" } else { "JOIN WITH CODE" }
        },
    );
    let mid = W / 2.0;
    let c = ctx.clone();
    // There was no code in what they have just pasted.
    let astray = Rc::new(Cell::new(false));
    let (lost, complaint) = (astray.clone(), astray.clone());
    sketch(ctx, &root, rect(mid, 286.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let bad = wrong(&s) || lost.get();
        pen.at(V2::ZERO, -0.01, V2::ONE, |pen| {
            pen.poster(v2(860.0, 252.0), rgb(if bad { BAD_ON_PAPER } else { BLUE }));
        });
        if lost.get() {
            let hint = "There is no code in what you have copied";
            pen.text(hint, v2(0.0, -78.0), body(30.0, rgb(BAD_ON_PAPER)));
        } else if bad {
            pen.paragraph(&s.reason, v2(0.0, -80.0), 780.0, body(26.0, rgb(BAD_ON_PAPER)));
        } else {
            let hint = "Type the code that your friend sees on their screen";
            pen.text(hint, v2(0.0, -78.0), body(30.0, rgb(INK)));
        }
    });
    // Long enough for a whole message.
    let mut field = line_edit(&root, rect(mid - 290.0, 246.0, 580.0, 124.0), "", 4000, 82);
    field.set_placeholder("7K3M-QX9D");
    // What is in there, and whether that is a code from before, which a letter replaces.
    let shown = Rc::new(RefCell::new(String::new()));
    let old = Rc::new(Cell::new(false));
    let (mut me, c) = (field.clone(), ctx.clone());
    let (now, stale) = (shown.clone(), old.clone());
    let show = move |new: Option<(String, usize)>| {
        astray.set(new.is_none());
        let (text, caret) = new.unwrap_or_else(|| {
            let text = now.borrow().clone();
            let end = text.len();
            (text, end)
        });
        if me.get_text().to_string() != text {
            me.set_text(&text);
        }
        me.set_caret_column(caret as i32);
        stale.set(false);
        *now.borrow_mut() = text.clone();
        c.shared.borrow_mut().typed = text;
    };
    let (mut set, me, before) = (show.clone(), field.clone(), shown.clone());
    field.signals().text_changed().connect(move |text: GString| {
        let before = before.borrow().clone();
        set(retyped(&before, &text.to_string(), me.get_caret_column() as usize));
    });
    let mut me = field.clone();
    field.signals().gui_input().connect(move |event: Gd<InputEvent>| {
        let pressed = |action: &str| event.is_action_pressed_ex(action).allow_echo(true).done();
        // By itself, it would keep the arrow keys, and the rest of the page is below.
        if pressed("ui_down")
            && let Some(mut next) = me.find_valid_focus_neighbor(Side::BOTTOM)
        {
            me.accept_event();
            return next.grab_focus();
        }
        // The dash comes back whenever it is deleted, so it must not be in the way.
        let (at, text) = (me.get_caret_column(), me.get_text().to_string());
        let dash = HALF as i32;
        if me.has_selection() || text.as_bytes().get(HALF) != Some(&b'-') {
            return;
        }
        if at == dash + 1 && pressed("ui_text_backspace") {
            me.set_caret_column(dash);
        } else if at == dash && pressed("ui_text_delete") {
            me.set_caret_column(dash + 1);
        }
    });

    // Keys, for whoever has none, and one for what a friend has sent.
    let (w, h, gap) = (90.0, 62.0, 8.0);
    let left = mid - (8.0 * (w + gap) + 150.0) / 2.0;
    let at = |i: usize| v2(left + (i % 8) as f32 * (w + gap), 436.0 + (i / 8) as f32 * (h + gap));
    let key = |r: Rect2, label: &'static str, press: Box<dyn FnMut()>| {
        let b = bare_button(ctx, &root, r, ("ui_hover", "ui_click"), press);
        let me = b.clone();
        drawn(ctx, &b, move |pen| {
            let all = Rect2::new(V2::ZERO, r.size);
            let hot = me.is_hovered() && !nav() || focused(&me);
            if focused(&me) {
                pen.focus_ring(all);
            }
            let hold = Hold { lit: false, hot, pressed: me.is_pressed(), off: false };
            pen.slab_text(all, hold, label, if label.len() > 1 { 25.0 } else { 36.0 });
        });
        b
    };
    for i in 0..KEYS.len() {
        let letter = &KEYS[i..=i];
        let (mut set, me, before, old) = (show.clone(), field.clone(), shown.clone(), old.clone());
        let press = move || {
            let before = if old.get() { String::new() } else { before.borrow().clone() };
            let (left, right) = before.split_at(before.len().min(me.get_caret_column() as usize));
            let caret = left.len() + 1;
            set(retyped(&before, &format!("{left}{letter}{right}"), caret));
        };
        key(Rect2::new(at(i), v2(w, h)), letter, Box::new(press));
    }
    let side = at(0).x + 8.0 * (w + gap);
    let tall = 2.0 * h + gap;
    let (mut set, me, before) = (show.clone(), field.clone(), shown.clone());
    key(
        rect(side, at(0).y, 150.0, tall),
        "DELETE",
        Box::new(move || {
            let before = before.borrow().clone();
            set(Some(shortened(&before, me.get_caret_column() as usize)));
        }),
    );
    let mut set = show;
    key(
        rect(side, at(16).y, 150.0, tall),
        "PASTE",
        Box::new(move || {
            let code = read(&DisplayServer::singleton().clipboard_get().to_string());
            set(code.map(|code| (code.clone(), code.len())));
        }),
    );

    let c = ctx.clone();
    sketch(ctx, &root, rect(left, 736.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        if !s.online.available {
            return pen.complaint(&format!("{NOT_SET_UP}."), V2::ZERO, 500.0);
        }
        let [ours, theirs] = Hide::Joining.privacy(&s);
        pen.text_fit(ours, v2(4.0, 0.0), 500.0, body(26.0, rgb(PAPER)).left());
        let quiet = body(22.0, rgb(PAPER_EDGE)).left();
        let (more, style) = match Hide::Joining.state(&s) {
            (_, Some(why)) => (why, body(22.0, rgb(YELLOW)).left()),
            _ => (theirs, quiet),
        };
        pen.text_fit(more, v2(4.0, 31.0), 500.0, style);
        pen.text_fit(TRUST, v2(4.0, 68.0), 900.0, quiet);
    });
    hide_switch(ctx, &root, rect(side + 150.0 - 388.0, 720.0, 388.0, 48.0), Hide::Joining);

    let go = |watch: bool| {
        let (c, field) = (ctx.clone(), field.clone());
        move || {
            let ready = c.shared.borrow().online.available;
            if let Some(code) = code(&field.get_text().to_string()).filter(|_| ready) {
                c.act(Action::JoinFriend { code, watch });
            }
        }
    };
    let enter = go(false);
    field.signals().text_submitted().connect(move |_: GString| enter());
    let y = 836.0;
    let back = ctx.clone();
    let buttons = [
        button(ctx, &root, rect(490.0, y, 260.0, 90.0), "BACK", GREY, move || {
            back.act(Action::Back)
        }),
        button(ctx, &root, rect(780.0, y, 260.0, 90.0), "WATCH", PLAIN, go(true)),
        button(ctx, &root, rect(1070.0, y, 360.0, 90.0), "JOIN", GO, go(false)),
    ];
    let (c, text) = (ctx.clone(), field.clone());
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        // Pressing them would do nothing.
        let ready = c.shared.borrow().online.available;
        let off = !ready || code(&text.get_text().to_string()).is_none();
        for b in &buttons[1..] {
            if b.is_disabled() != off {
                b.clone().set_disabled(off);
            }
        }
    });

    let mut node = PageNode::new(root, &field);
    let (c, mut last) = (ctx.clone(), field);
    node.refresh = Box::new(move || {
        let s = c.shared.borrow();
        let text = match &s.remedy {
            Remedy::EnterCode(code) if wrong(&s) => code,
            _ => &s.typed,
        };
        last.set_text(text);
        old.set(code(text).is_some());
        complaint.set(false);
        *shown.borrow_mut() = text.clone();
        continue_typing(&mut last);
    });
    node
}

/// Whoever has begun in another field goes on at the end.
fn continue_typing(field: &mut Gd<LineEdit>) {
    let begun = field.get_text().len();
    // Else it is all selected, so that typing replaces it.
    field.set_select_all_on_focus(begun == 0 || begun > CODE_LEN);
    field.set_caret_column(begun as i32);
}

// ---------------------------------------------------------------- hosting

/// For the host, during the game: the code, who is there, and the door.
pub fn host(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(230.0, 100.0, 1460.0, 880.0);
    window(ctx, &root, frame, "HOSTING ONLINE");
    let (x, w) = (280.0, 700.0);

    // The bill with the code on it
    let c = ctx.clone();
    sketch(ctx, &root, rect(x + w / 2.0, 330.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        pen.at(V2::ZERO, -0.012, V2::ONE, |pen| bill(pen, &s, v2(w - 20.0, 330.0)));
    });

    let failed = |s: &Shared| matches!(s.online.status, Status::Failed(_));
    let copied = Rc::new(Cell::new(-10.0f32));
    let (c, stamp) = (ctx.clone(), copied.clone());
    let press = move || {
        let s = c.shared.borrow();
        let action = match (&s.online.code, failed(&s)) {
            (_, true) => Action::Announce,
            (Some(_), _) => {
                stamp.set(time());
                Action::CopyCode
            }
            _ => return,
        };
        drop(s);
        c.act(action);
    };
    let c = ctx.clone();
    let r = rect(x, 520.0, 440.0, 86.0);
    let copy = button_with(ctx, &root, r, GO, press, move |pen, size| {
        let s = c.shared.borrow();
        let text = match (failed(&s), &s.online.code) {
            (true, _) => "TRY AGAIN",
            _ if s.online.status == Status::CannotHide => "NO CODE YET",
            (_, None) => "ONE MOMENT",
            _ if time() - copied.get() < COPIED => "COPIED!",
            _ => "COPY THE CODE",
        };
        pen.text_fit(text, size / 2.0, size.x - 40.0, label_style(36.0));
    });
    let c = ctx.clone();
    let r = rect(x + 460.0, 520.0, w - 460.0, 86.0);
    let renew = button(ctx, &root, r, "NEW CODE", BLUE, move || c.act(Action::NewCode));
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 630.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let off = s.online.code.is_none() || failed(&s);
        if renew.is_disabled() != off {
            renew.clone().set_disabled(off);
        }
        if let Some(why) = &s.online.refused {
            return pen.complaint(why, V2::ZERO, w);
        }
        if s.online.status == Status::CannotHide {
            // The switch is here.
            return;
        }
        let hint = "New code: the old one stops working. Friends who are here can stay.";
        pen.text_fit(hint, v2(6.0, 0.0), w - 12.0, body(24.0, rgb(PAPER_EDGE)).left());
    });

    // The way out if nobody can be hidden. The host has to go there: it is not what is chosen at
    // first, or somebody would show their address by pressing a button too often.
    let stop = hide_switch(ctx, &root, rect(x, 611.0, w, 46.0), Hide::Running);
    let (c, mut stop, instead) = (ctx.clone(), stop, copy.clone());
    stop.set_visible(false);
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let useful = c.shared.borrow().online.status == Status::CannotHide;
        if stop.is_visible() != useful {
            if stop.has_focus() {
                instead.clone().grab_focus();
            }
            stop.set_visible(useful);
        }
    });

    // The door
    let slip = rect(x, 664.0, w, 146.0);
    let c = ctx.clone();
    sketch(ctx, &root, slip, move |pen| {
        let s = c.shared.borrow();
        pen.slip(Rect2::new(V2::ZERO, slip.size));
        let ink = rgb(INK);
        pen.text("LET PEOPLE IN", v2(26.0, 48.0), stencil(34.0, ink).left());
        let (title, hint) = match (s.online.open, s.online.removed) {
            (true, _) if s.online.status == Status::CannotHide => {
                ("The door is open.", "But without a code, nobody finds it.")
            }
            (true, false) => ("The door is open.", "Whoever has the code can come in."),
            (true, true) => {
                ("The door is open.", "Whoever you removed still has the code. A new one helps.")
            }
            (false, false) => ("The door is closed.", "Whoever is here can stay, and return."),
            (false, true) => (
                "The door is closed, as somebody was removed.",
                match s.online.refused {
                    // What would open it is what has just failed.
                    Some(_) => "They still have the code, and could return if it opens.",
                    None => "They still have the code. With a new one, it opens again.",
                },
            ),
        };
        pen.text(title, v2(26.0, 94.0), body(26.0, ink).left());
        pen.text(hint, v2(26.0, 126.0), body(26.0, ink).left());
    });
    let c = ctx.clone();
    let r = rect(x + w - 160.0, 684.0, 130.0, 54.0);
    let door = bare_button(ctx, &root, r, ("ui_hover", "ui_click"), move || {
        let open = c.shared.borrow().online.open;
        c.act(Action::Door(!open));
    });
    let (c, me, mut shown) = (ctx.clone(), door.clone(), 1.0);
    drawn(ctx, &door, move |pen| {
        ease_to(&mut shown, c.shared.borrow().online.open as u8 as f32, 18.0);
        let all = Rect2::new(V2::ZERO, r.size);
        if focused(&me) {
            pen.focus_ring(all.grow(4.0));
        } else if me.is_hovered() {
            pen.fill(all.grow(6.0), rgb(YELLOW));
        }
        pen.switch(all, shown, false);
    });

    // As it was when the game began: the switch is for the next one.
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 834.0, 1.0, 1.0), move |pen| {
        let hidden = c.shared.borrow().online.hidden;
        let style = body(24.0, rgb(PAPER)).left();
        let [ours, theirs] = privacy(Hide::Running, hidden);
        let (first, more) = match hidden {
            true => (ours.into(), theirs),
            false => (format!("{ours} {theirs}"), "That stays like this until the game ends."),
        };
        pen.text_fit(&first, v2(6.0, 0.0), w - 12.0, style);
        pen.text_fit(more, v2(6.0, 26.0), w - 12.0, body(22.0, rgb(PAPER_EDGE)).left());
    });

    let c = ctx.clone();
    let r = rect(x, 880.0, w, 62.0);
    button(ctx, &root, r, "PLAY", ORANGE, move || c.act(Action::Resume));

    // Who has come
    let list = rect(1030.0, 164.0, 610.0, 774.0);
    let c = ctx.clone();
    sketch(ctx, &root, list, move |pen| guests(pen, &c.shared.borrow(), list.size));
    removals(ctx, &root, list.position, &copy);
    PageNode::new(root, &copy)
}

/// One button for each of the people in the list. It has to be pressed twice.
fn removals(ctx: &Ctx, root: &Gd<Control>, at: V2, otherwise: &Gd<Button>) {
    // Who may be meant, and when that began.
    let meant = Rc::new(Cell::new((None, 0.0f32)));
    let sure = |meant: &Cell<(Option<PlayerId>, f32)>, id| {
        let (who, since) = meant.get();
        who == Some(id) && time() - since < SURE
    };
    let mut buttons = vec![];
    for i in 0..PEOPLE {
        let r = person(i);
        let r = rect(at.x + r.end().x - 142.0, at.y + r.position.y + 3.0, 136.0, r.size.y - 6.0);
        let (c, m) = (ctx.clone(), meant.clone());
        let press = move || {
            let id = others(&c.shared.borrow()).get(i).map(|p| p.id);
            let Some(target) = id else { return };
            if sure(&m, target) {
                m.set((None, 0.0));
                c.act(Action::Send(None, ClientMsg::Kick { target }));
            } else {
                m.set((Some(target), time()));
            }
        };
        let b = bare_button(ctx, root, r, ("ui_hover", "ui_click"), press);
        let (c, m, me) = (ctx.clone(), meant.clone(), b.clone());
        drawn(ctx, &b, move |pen| {
            let all = Rect2::new(V2::ZERO, r.size);
            let hot = me.is_hovered() && !nav() || focused(&me);
            if focused(&me) {
                pen.focus_ring(all);
            }
            let lit = others(&c.shared.borrow()).get(i).is_some_and(|p| sure(&m, p.id));
            let hold = Hold { lit, hot, pressed: me.is_pressed(), off: false };
            pen.slab_text(all, hold, if lit { "SURE?" } else { "REMOVE" }, 22.0);
        });
        buttons.push(b);
    }
    let (c, otherwise) = (ctx.clone(), otherwise.clone());
    sketch(ctx, root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let s = c.shared.borrow();
        let may = s.online.role == Role::Host && s.hud.as_ref().is_some_and(|h| h.can_kick());
        let n = if may { others(&s).len() } else { 0 };
        drop(s);
        for (i, b) in buttons.iter_mut().enumerate() {
            if b.is_visible() == (i < n) {
                continue;
            }
            if b.has_focus() {
                otherwise.clone().grab_focus();
            }
            b.set_visible(i < n);
        }
    });
}

/// The code, or why there is none.
fn bill(pen: &mut Pen, s: &Shared, size: V2) {
    let v = &s.online;
    let bad = matches!(v.status, Status::Failed(_) | Status::CannotHide);
    pen.poster(size, rgb(if bad { BAD_ON_PAPER } else { BLUE }));
    let ink = rgb(INK);
    let room = size.x - 60.0;
    let words = body(28.0, ink);
    let code = |pen: &mut Pen, y: f32, size: f32| {
        if let Some(code) = &v.code {
            pen.text_fit(code, v2(0.0, y), room, stencil(size, ink));
        }
    };
    match &v.status {
        Status::Starting => {
            let dots = ".".repeat(1 + (time() * 2.5) as usize % 3);
            let style = display(66.0, ink);
            let title = "GOING ONLINE";
            let w = pen.width(title, style);
            pen.text(title, v2(-12.0, -40.0), style);
            pen.text(&dots, v2(w / 2.0 - 6.0, -40.0), style.left());
            pen.text("The code will be here. You can play already.", v2(0.0, 44.0), words);
        }
        Status::Online => {
            pen.text("Friends join with this code", v2(0.0, -104.0), body(32.0, ink));
            code(pen, 2.0, 132.0);
            let hint =
                if v.open { "JOIN WITH CODE, in the main menu" } else { "The door is closed" };
            pen.text(hint, v2(0.0, 112.0), words);
        }
        Status::Retrying(why) => {
            if v.code.is_some() {
                code(pen, -92.0, 80.0);
            } else {
                pen.text_fit("WAITING FOR A NEW CODE", v2(0.0, -92.0), room, display(48.0, ink));
            }
            pen.paragraph(why, v2(0.0, 0.0), room, words);
            pen.paragraph(meanwhile(&v.guests), v2(0.0, 100.0), room, words);
        }
        Status::CannotHide => {
            pen.text("NO CODE", v2(0.0, -96.0), display(66.0, rgb(BAD_ON_PAPER)));
            pen.paragraph(CANNOT_HIDE, v2(0.0, 30.0), room, words);
        }
        Status::Failed(why) => {
            pen.text("NOT ONLINE", v2(0.0, -96.0), display(66.0, rgb(BAD_ON_PAPER)));
            pen.paragraph(why, v2(0.0, 4.0), room, words);
            pen.text("The game goes on without new guests.", v2(0.0, 108.0), words);
        }
    }
}

/// What becomes of the guests while the lilypad server cannot be reached. That need not be the
/// trouble, and those who are relayed play on if it is not.
fn meanwhile(guests: &[Line]) -> &'static str {
    let relayed = guests.iter().filter(|g| g.route == Route::Relayed).count();
    match (guests.len(), relayed) {
        (0, _) => "Trying again...",
        (_, 0) => "Trying again... Friends who are here can play on.",
        (n, r) if n == r => "Trying again... Friends are relayed, and may drop out.",
        _ => {
            "Trying again... Friends with a direct connection can play on. Relayed ones may drop out."
        }
    }
}

/// People by name, and the computers they are at. Which is whose is not known here.
fn guests(pen: &mut Pen, s: &Shared, size: V2) {
    pen.well(Rect2::new(V2::ZERO, size));
    let end = pen.strip("GUESTS", v2(14.0, 34.0), 30.0, rgb(PAPER));
    let (people, lines) = (others(s), &s.online.guests);
    let quiet = body(24.0, rgb(PAPER_EDGE));
    if people.is_empty() && lines.is_empty() {
        let hint = match s.online.status {
            Status::CannotHide => "Nobody can join without a code.",
            _ => "Send friends the code. They start the game, choose JOIN WITH CODE and type it.",
        };
        pen.notice(size / 2.0, v2(500.0, 330.0), "people", "Nobody yet", hint, rgb(ORANGE));
        return;
    }
    let count = match people.len() {
        0 => "on their way in".into(),
        1 => "1 person".into(),
        n => format!("{n} people"),
    };
    pen.text(&count, v2(end + 20.0, 35.0), quiet.left());
    let ink = rgb(PAPER);
    for (i, p) in people.iter().take(PEOPLE).enumerate() {
        let r = person(i);
        pen.fill(r, rgb(DIM));
        let mid = r.center().y;
        if p.spectator {
            glyph(pen, "eye", v2(46.0, mid), 11.0, ink, rgb(DIM));
        } else {
            let look = PlayerLook { hat: 0, ..p.look };
            blob(pen, v2(46.0, mid + 2.0), 15.0, look, Pose::default());
        }
        pen.text_fit(&p.name, v2(76.0, mid), 330.0, stencil(25.0, ink).left());
    }
    let shown = people.len().min(PEOPLE);
    let mut y = person(shown).position.y + 24.0;
    if people.len() > PEOPLE {
        let more = format!("and {} more: see the rules and players", people.len() - PEOPLE);
        pen.text(&more, v2(30.0, y - 10.0), quiet.left());
        y += 32.0;
    }
    let end = pen.strip("THEIR COMPUTERS", v2(14.0, y), 24.0, rgb(PAPER));
    pen.text(&lines.len().to_string(), v2(end + 20.0, y + 1.0), quiet.left());
    y += 30.0;
    // In two columns, if there are many.
    let columns = if lines.len() > 5 { 2 } else { 1 };
    let w = (size.x - 40.0 + 8.0) / columns as f32;
    let step = ((size.y - y - 10.0) / lines.len().div_ceil(columns).max(1) as f32).min(44.0);
    for (i, line) in lines.iter().enumerate() {
        let (column, row) = (i % columns, i / columns);
        let x = 20.0 + column as f32 * w;
        let r = rect(x, y + row as f32 * step, w - 8.0, step - 5.0);
        pen.fill(r, rgb(DIM));
        let mid = r.center().y;
        pen.text(&format!("{}", i + 1), v2(x + 24.0, mid), stencil(22.0, ink));
        route_sign(pen, v2(x + 70.0, mid), 10.0, line.route);
        pen.text(&line_text(*line), v2(x + 100.0, mid), body(23.0, ink).left());
    }
}

/// Where somebody is in the list.
fn person(i: usize) -> Rect2 {
    rect(20.0, 66.0 + i as f32 * 46.0, 570.0, 41.0)
}

/// A line between two ends; or two of them, with a stop on the way.
fn route_sign(pen: &mut Pen, at: V2, r: f32, route: Route) {
    let ink = rgb(PAPER);
    let end = v2(r * 1.7, 0.0);
    pen.line(at - end, at + end, 3.0, ink);
    for p in [at - end, at + end] {
        pen.fill(Rect2::new(p - v2(4.0, 4.0), v2(8.0, 8.0)), ink);
    }
    if route == Route::Relayed {
        let s = r * 0.62;
        pen.fill(Rect2::new(at - v2(s, s), v2(s, s) * 2.0), rgb(YELLOW));
        pen.fill(Rect2::new(at - v2(s, s) * 0.45, v2(s, s) * 0.9), rgb(INK));
    }
}

/// Before the host takes the game away from everybody.
pub fn ending(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(480.0, 300.0, 960.0, 460.0);
    window(ctx, &root, frame, "END THE GAME?");
    let c = ctx.clone();
    sketch(ctx, &root, frame, move |pen| {
        let n = left_behind(&c.shared.borrow());
        let text = match n {
            0 => "Nobody else is here any more.".into(),
            1 => "Leaving ends the game for 1 other.".to_string(),
            n => format!("Leaving ends the game for {n} others."),
        };
        let mid = frame.size.x / 2.0;
        pen.at(v2(mid, 184.0), -0.01, V2::ONE, |pen| {
            pen.poster(v2(780.0, 190.0), rgb(BAD_ON_PAPER));
            pen.text_fit(&text, v2(0.0, -24.0), 700.0, body(42.0, rgb(INK)));
            let more = "The code stops working. The next game has a new one.";
            pen.text_fit(more, v2(0.0, 36.0), 700.0, body(27.0, rgb(INK)));
        });
    });
    let c = ctx.clone();
    let r = rect(560.0, 620.0, 390.0, 90.0);
    let stay = button(ctx, &root, r, "KEEP PLAYING", ORANGE, move || c.act(Action::Resume));
    let c = ctx.clone();
    let r = rect(980.0, 620.0, 380.0, 90.0);
    button(ctx, &root, r, "END IT", RED, move || c.act(Action::LeaveAnyway));
    PageNode::new(root, &stay)
}

// ---------------------------------------------------------------- in passing

/// How a guest is connected.
fn how(v: &View) -> String {
    let Some(line) = v.line else { return String::new() };
    let hidden = match (v.everyone, v.hidden) {
        (true, _) => ", the host hides everyone's address",
        (_, true) => ", address hidden from the host",
        _ => "",
    };
    format!("{}{hidden}", line_text(line))
}

/// What the big button of the pause page says about the way in. `None`: it is an ordinary room.
pub fn invite(pen: &mut Pen, s: &Shared, size: V2) -> bool {
    let v = &s.online;
    let x = size.x / 2.0;
    let (title, hint) = match v.role {
        Role::None => return false,
        Role::Guest => ("A FRIEND'S GAME".into(), how(v)),
        Role::Host => {
            let title = match (&v.status, &v.code) {
                (Status::Failed(_), _) => "NOT ONLINE".into(),
                (Status::CannotHide, _) => "NO CODE".into(),
                (_, Some(code)) => code.clone(),
                (Status::Retrying(_), _) => "NO CODE YET".into(),
                _ => "GOING ONLINE...".into(),
            };
            let door = if v.open { "door open" } else { "door closed" };
            match v.status {
                Status::CannotHide => (title, "Nobody can join: see why".into()),
                _ => (title, format!("Code, guests ({}), {door}", others(s).len())),
            }
        }
    };
    pen.text_fit(&title, v2(x, 40.0), size.x - 30.0, display(43.0, rgb(YELLOW)));
    pen.text_fit(&hint, v2(x, 77.0), size.x - 30.0, body(21.0, rgb(QUIET)));
    true
}
/// What a press on that does.
pub fn invite_action(s: &Shared) -> Option<Action> {
    match s.online.role {
        Role::None => Some(Action::CopyCode),
        Role::Host => Some(Action::Open(Page::Online)),
        Role::Guest => None,
    }
}

/// For the corner of the screen: a few words on the ticket, and more below. The code is for the
/// host, and only while they play: whoever looks on may be showing it to others.
pub fn ticket(s: &Shared) -> Option<(String, String)> {
    let v = &s.online;
    let hud = s.hud.as_ref()?;
    Some(match v.role {
        Role::None => return None,
        Role::Guest => ("GUEST".into(), v.line.map(line_text).unwrap_or_default()),
        Role::Host => {
            let door = if v.open { "" } else { "The door is closed" };
            match &v.status {
                Status::Starting => ("ONLINE...".into(), "Going online".into()),
                Status::Failed(_) => ("OFFLINE".into(), "Not online: see the pause menu".into()),
                Status::CannotHide => {
                    ("NO CODE".into(), "Nobody can join: see the pause menu".into())
                }
                Status::Retrying(_) => ("ONLINE...".into(), "Trying to get back online".into()),
                Status::Online if hud.watching() => ("HOST".into(), door.into()),
                Status::Online => (v.code.clone().unwrap_or_default(), door.into()),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn everything_a_code_can_have_is_on_a_key() {
        for i in 0..KEYS.len() {
            let typed = KEYS[i..=i].repeat(CODE_LEN);
            assert_eq!(code(&typed), Some(tidy(&typed)));
        }
        assert_eq!(KEYS.len(), 32);
    }

    #[test]
    fn people_are_told_who_sees_what() {
        let mut s = Shared::new(Settings::default());
        let told = |what: Hide, s: &Shared| what.privacy(s).join(" ");
        let unhidden = |s: &Shared| told(Hide::Hosting, s).contains("guests can see your");
        assert!(unhidden(&s));
        // We do not know yet what the host does.
        assert!(told(Hide::Joining, &s).contains("can see your IP address, unless they hide"));
        // Each switch is about its own page.
        Hide::Joining.toggle(&mut s);
        assert_eq!((s.settings.hide_hosting, s.settings.hide_joining), (false, true));
        assert!(told(Hide::Joining, &s).contains("host cannot see your IP address"));
        assert!(unhidden(&s));
        Hide::Hosting.toggle(&mut s);
        Hide::Joining.toggle(&mut s);
        assert_eq!((s.settings.hide_hosting, s.settings.hide_joining), (true, false));
        assert!(told(Hide::Hosting, &s).contains("guests cannot see your IP address"));
        assert!(told(Hide::Hosting, &s).contains("Your friends' addresses are hidden too."));
        // Only a host hides others.
        for (what, hidden) in
            [(Hide::Hosting, false), (Hide::Joining, false), (Hide::Joining, true)]
        {
            let [_, theirs] = privacy(what, hidden);
            assert!(theirs.contains("may see theirs, unless"), "{what:?} {hidden}");
        }
        assert!(TRUST.contains("sees everybody's IP address"));
    }

    /// Typing the new code of a game: the page shows what counts for that, and nothing moves. The
    /// player's own choice stays what it was.
    #[test]
    fn the_switch_does_not_lie_on_the_way_back() {
        let mut s = Shared::new(Settings::default());
        for (kept, on) in
            [(Kept::Mine(true), true), (Kept::Mine(false), false), (Kept::Everyone, true)]
        {
            s.kept = Some(kept);
            s.settings.hide_joining = !on;
            let (shown, why) = Hide::Joining.state(&s);
            assert!(shown == on && why.is_some());
            let everyone = why == Some("This host hides everyone's IP address.");
            assert_eq!(everyone, kept == Kept::Everyone);
            assert!(Hide::Joining.toggle(&mut s).is_none());
            assert_eq!((Hide::Joining.state(&s).0, s.settings.hide_joining), (on, !on));
            // Hosting is another matter.
            assert_eq!(Hide::Hosting.state(&s).1, None);
        }
        s.kept = None;
        assert_eq!(Hide::Joining.state(&s), (false, None));
    }

    /// The switch in the running game goes by that game, and only one way.
    #[test]
    fn a_host_can_only_stop_hiding() {
        let mut s = Shared::new(Settings { hide_hosting: true, ..Default::default() });
        s.online.hidden = true;
        assert_eq!(Hide::Running.state(&s), (true, None));
        assert!(matches!(Hide::Running.toggle(&mut s), Some(Action::StopHiding)));
        // That is for the game to do, if it still has to be.
        assert!(s.online.hidden && s.settings.hide_hosting);
        s.online.hidden = false;
        assert_eq!(Hide::Running.state(&s), (false, None));
        assert!(Hide::Running.toggle(&mut s).is_none());
    }

    /// Whatever has been switched since.
    #[test]
    fn a_guest_reads_how_the_game_was_joined() {
        let line = Some(Line { route: Route::Relayed, ping: 20 });
        let mut v = View { role: Role::Guest, line, ..Default::default() };
        assert_eq!(how(&v), "relayed, 20 ms");
        v.hidden = true;
        assert!(how(&v).contains("hidden from the host"));
        // As a consequence of what the host wants, which says more.
        v.everyone = true;
        assert!(how(&v).contains("the host hides everyone's address"));
        v.line = None;
        assert_eq!(how(&v), "");
    }

    /// Types and deletes in a field, as Godot would: `|` is the caret.
    fn edit(field: &str, now: &str) -> String {
        let caret = now.find('|').unwrap();
        let (text, at) = retyped(field, &now.replace('|', ""), caret).unwrap();
        format!("{}|{}", &text[..at], &text[at..])
    }

    #[test]
    fn a_code_can_be_corrected_in_the_middle() {
        // The M is deleted, and then a z is typed.
        assert_eq!(edit("7K3M-QX9D", "7K3|-QX9D"), "7K3|Q-X9D");
        assert_eq!(edit("7K3Q-X9D", "7K3z|Q-X9D"), "7K3Z|-QX9D");
        assert_eq!(edit("7K3M-QX9D", "7K3M-X|9D"), "7K3M-X|9D");
        assert_eq!(edit("7K3M-X9D", "7K3M-Xa|9D"), "7K3M-XA|9D");
        // At the beginning and at the end.
        assert_eq!(edit("7K3M-QX9D", "|K3M-QX9D"), "|K3MQ-X9D");
        assert_eq!(edit("7K3M", "7K3Mq|"), "7K3M-Q|");
        assert_eq!(edit("7K3", "7K3M|"), "7K3M|");
        // It stays where it is at the dash.
        assert_eq!(edit("7K3M-QX9D", "7K3M-|X9D"), "7K3M-|X9D");
        assert_eq!(edit("7K3M-QX9D", "7K3M|QX9D"), "7K3M|-QX9D");
        // One letter too many: the others are not pushed out.
        assert_eq!(edit("7K3M-QX9D", "7K3Mz|-QX9D"), "7K3M|-QX9D");
        assert_eq!(edit("7K3M-QX9D", "7K3M-QX9Dz|"), "7K3M-QX9D|");
    }

    #[test]
    fn the_keys_on_the_screen_delete_letters() {
        let steps = ["7K3M-QX9", "7K3M-QX", "7K3M-Q", "7K3M", "7K3", "7K", "7", "", ""];
        let mut field = ("7K3M-QX9D".to_string(), 9);
        for text in steps {
            field = shortened(&field.0, field.1);
            assert_eq!(field, (text.into(), text.len()));
        }
        assert_eq!(shortened("7K3M-QX9D", 5), ("7K3Q-X9D".into(), 3));
        assert_eq!(shortened("7K3M", 0), ("7K3".into(), 3));
    }

    #[test]
    fn a_code_is_found_in_a_message() {
        for message in [
            "Join me: 7K3M-QX9D",
            "Want to play? The code is 7k3m-qx9d, see you there",
            "7K3M-QX9D is the code. Hurry up!",
            "part-time players welcome, tomorrow at 8: *7K3M-QX9D*",
            "Tumblefire, 2026-12-23\n7K3M\u{2011}QX9D",
            "Kommst du rüber? Code:7K3M\u{2013}QX9D",
            "tomorrow evening: 7k3mqx9d",
            "come on over 7k3m qx9d",
        ] {
            assert_eq!(read(message).as_deref(), Some("7K3M-QX9D"), "{message}");
            // The same with Ctrl+V, into an empty field, instead of what is there, or behind it.
            let end = message.chars().count();
            let done = Some(("7K3M-QX9D".to_string(), 9));
            assert_eq!(retyped("", message, end), done, "{message}");
            assert_eq!(retyped("AAAA-BBBB", message, end), done, "{message}");
            assert_eq!(retyped("AAAA", &format!("AAAA{message}"), end + 4), done, "{message}");
        }
        assert_eq!(read("Join: BCDF-GHJK, part-time").as_deref(), Some("BCDF-GHJK"));
        assert_eq!(read("the code is bcdf-ghjk").as_deref(), Some("BCDF-GHJK"));
        // By itself, however it is written, or only a part.
        assert_eq!(read(" 7 k 3 m q x 9 d ").as_deref(), Some("7K3M-QX9D"));
        assert_eq!(read("tomorrow").as_deref(), Some("TOMO-RROW"));
        assert_eq!(read("7k3").as_deref(), Some("7K3"));
        // Better none than a wrong one.
        for message in ["", "...", "Shall we play something tomorrow?", "https://example.com/abc"] {
            assert_eq!(read(message), None, "{message}");
        }
    }

    #[test]
    fn relayed_friends_are_not_told_that_they_can_stay() {
        let line = |route| Line { route, ping: 20 };
        let (direct, relayed) = (line(Route::Direct), line(Route::Relayed));
        assert!(meanwhile(&[direct, direct]).contains("who are here can play on"));
        for guests in [&[relayed][..], &[direct, relayed]] {
            assert!(!meanwhile(guests).contains("who are here"));
            assert!(meanwhile(guests).contains("may drop out"));
        }
        assert!(!meanwhile(&[relayed]).contains("play on"));
        assert!(!meanwhile(&[]).contains("Friends"));
    }
}
