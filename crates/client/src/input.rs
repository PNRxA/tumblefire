//! Keyboard, mouse and gamepads: what is being held on which device, turned into input frames
//! with the help of [`Controls`]. Everything comes from Godot's events, so that presses shorter
//! than a frame count, and so that scripted ones (`--press`) take the same way as real ones.

use crate::controls::{self, Controls, Deed, Kind, Source, pad};
use crate::couch::{Device, Press as Meaning};
use godot::classes::{
    DisplayServer, Image, ImageTexture, Input, InputEvent, InputEventAction,
    InputEventJoypadButton, InputEventJoypadMotion, InputEventKey, InputEventMouseButton,
    InputEventMouseMotion, InputEventWithModifiers, InputMap, Os, image, input,
};
use godot::global::{JoyAxis, JoyButton, Key, MouseButton, MouseButtonMask};
use godot::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::{Buttons, InputFrame};

/// How far from the blob a gamepad aims, in metres.
const PAD_AIM: f32 = 6.0;
/// How far a trigger or stick has to be moved to count as a button.
const FIRM: f32 = 0.5;

/// Once at the start. Keys are named after what is printed on them, whatever the layout.
pub fn set_up() {
    // Godot 4.7 walks through menus with a gamepad, but has no buttons on it to press things with,
    // or to go back.
    let mut map = InputMap::singleton();
    for (action, button) in [("ui_accept", JoyButton::A), ("ui_cancel", JoyButton::B)] {
        let mut event = InputEventJoypadButton::new_gd();
        event.set_button_index(button);
        event.set_device(-1); // any
        if !map.action_has_event(action, &event) {
            map.action_add_event(action, &event);
        }
    }
    controls::name_keys_with(|code| {
        let key =
            DisplayServer::singleton().keyboard_get_keycode_from_physical(Key::from_ord(code));
        Os::singleton().get_keycode_string(key).to_string()
    });
}

// ---------------------------------------------------------------- scripts

/// One step of `--press`.
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    /// Seconds since start.
    pub at: f64,
    /// Number of the gamepad; `None` for keyboard and mouse.
    pub pad: Option<i32>,
    pub what: Pressed,
    pub down: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pressed {
    /// Something from [`Deed`], or one of Godot's `ui_*` actions.
    Action(String),
    /// Left mouse button at this place on a 1920x1080 screen.
    Click(i32, i32),
    /// Only move the mouse there.
    Point(i32, i32),
    /// Any mouse button (or wheel, by its number) with modifiers, to work with the map editor.
    Mouse(i32, V, Mods),
    /// Moving the mouse while the left button is down.
    Drag(V, Mods),
    /// A key with modifiers.
    Key(i32, Mods),
    /// Puts text on the clipboard.
    Clip(String),
    /// The first axis of a stick, and where to push it in percent.
    Stick(i32, i32, i32),
    /// Keys of a keyboard, one after the other: letters and digits.
    Type(String),
    /// A certain key or button.
    Raw(Source),
    /// Hold the button for leaving.
    Leave,
    /// Pull out the gamepad's cable, or put it back.
    Plug(bool),
    /// Save a screenshot and carry on.
    Shot(String),
}

type V = (i32, i32);
/// Shift, Ctrl and Alt.
type Mods = [bool; 3];

fn parse_mods(names: &str) -> Option<Mods> {
    let mut mods = [false; 3];
    for name in names.split('+').filter(|n| !n.is_empty()) {
        mods[["shift", "ctrl", "alt"].iter().position(|n| *n == name)?] = true;
    }
    Some(mods)
}
fn parse_place(place: &str) -> Option<V> {
    let (x, y) = place.split_once('x')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// The steps that need more than one event: `None` for others.
fn gesture(at: f64, what: &str) -> Option<Vec<Press>> {
    let (kind, rest) = what.split_once('@')?;
    let step = |after: f64, what, down| Press { at: at + after, pad: None, what, down };
    // `click@1x2@shift`
    let (rest, mods) = match rest.split_once('@') {
        Some((rest, names)) if kind != "clip" => (rest, parse_mods(names)?),
        _ => (rest, [false; 3]),
    };
    Some(match kind {
        "drag" => {
            let places: Option<Vec<V>> = rest.split('>').map(parse_place).collect();
            let places = places.filter(|p| p.len() > 1)?;
            let mut out = vec![step(0.0, Pressed::Mouse(1, places[0], mods), true)];
            let mut t = 0.0;
            for pair in places.windows(2) {
                for i in 1..=4 {
                    t += 0.07;
                    let along = |a: i32, b: i32| a + (b - a) * i / 4;
                    let p = (along(pair[0].0, pair[1].0), along(pair[0].1, pair[1].1));
                    out.push(step(t, Pressed::Drag(p, mods), true));
                }
            }
            out.push(step(t + 0.07, Pressed::Mouse(1, places[places.len() - 1], mods), false));
            out
        }
        "mclick" | "rclick" => {
            let what = Pressed::Mouse(1 + (kind == "rclick") as i32, parse_place(rest)?, mods);
            vec![step(0.0, what.clone(), true), step(0.1, what, false)]
        }
        "wheelup" | "wheeldown" => {
            let what = Pressed::Mouse(4 + (kind == "wheeldown") as i32, parse_place(rest)?, mods);
            vec![step(0.0, what.clone(), true), step(0.05, what, false)]
        }
        "key" => {
            let (names, key) = rest.rsplit_once('+').unwrap_or(("", rest));
            let source = match key {
                "up" => controls::KEY_UP,
                "down" => controls::KEY_DOWN,
                "left" => controls::KEY_LEFT,
                "right" => controls::KEY_RIGHT,
                "space" => 32,
                _ if key.len() == 1 => key.to_ascii_uppercase().as_bytes()[0] as i32,
                _ => match raw(false, key)? {
                    Source::Key(code) => code,
                    _ => return None,
                },
            };
            let what = Pressed::Key(source, parse_mods(names)?);
            vec![step(0.0, what.clone(), true), step(0.1, what, false)]
        }
        "clip" => vec![step(0.0, Pressed::Clip(rest.into()), true)],
        _ => return None,
    })
}

impl Press {
    /// `1.5:game_pause,2:click@960x500,3:+game_right,4:+pad1:stick@80x-60,5:pad2:join`: what to
    /// press, when, and on which gamepad. They are released shortly after, or never with a `+`.
    ///
    /// | | |
    /// |---|---|
    /// | `game_fire`, `pick_1`, `ui_accept` | a [`Deed`], by its first key; or an action of Godot |
    /// | `click@960x500`, `point@960x500` | mouse, on a 1920x1080 screen |
    /// | `type@ABCD`, `enter`, `esc`, `del`, `backspace`, `tab` | keys |
    /// | `padN:a`, `b`, `x`, `y`, `lb`, `rt`, `back`, `start`, `up`, ... | buttons of a gamepad |
    /// | `padN:stick@80x-60`, `padN:move@100x0` | aiming and moving stick, in percent |
    /// | `join`, `padN:join`, `padN:leave` | the buttons for that |
    /// | `padN:unplug`, `padN:plug` | loses and finds the gamepad |
    /// | `shot@/tmp/a.png` | screenshot |
    /// | `drag@10x20>300x400>50x60` | left mouse button held along the way |
    /// | `mclick@10x20@shift+ctrl` | click with modifiers; they work with `drag`, too |
    /// | `rclick@10x20`, `wheelup@10x20`, `wheeldown@10x20` | the rest of the mouse |
    /// | `key@ctrl+z`, `key@space`, `key@left` | any key, with modifiers |
    /// | `clip@TFM2-...` | puts text on the clipboard |
    ///
    /// `@/path/to/file` reads all that from a file, in which line breaks work like commas and
    /// lines with a `#` are comments. There, `+0.5:...` is relative to the previous step.
    pub fn parse(script: &str) -> Option<Vec<Self>> {
        let mut out = vec![];
        let text = match script.strip_prefix('@') {
            Some(path) => std::fs::read_to_string(path).ok()?,
            None => script.into(),
        };
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        let mut last = 0.0;
        for step in lines.flat_map(|l| l.split(',')).map(str::trim).filter(|s| !s.is_empty()) {
            let (at, what) = step.split_once(':')?;
            let at = match at.strip_prefix('+') {
                Some(after) => last + after.parse::<f64>().ok()?,
                None => at.parse().ok()?,
            };
            last = at;
            if let Some(steps) = gesture(at, what) {
                last = steps.iter().map(|s| s.at).fold(at, f64::max);
                out.extend(steps);
                continue;
            }
            let (mut hold, what) = what.strip_prefix('+').map_or((false, what), |w| (true, w));
            let (pad, what) = match what.split_once(':') {
                Some((name, what)) => {
                    let n: i32 = name.strip_prefix("pad")?.parse().ok()?;
                    (Some(n.checked_sub(1).filter(|n| *n >= 0)?), what)
                }
                None => (None, what),
            };
            let mut pad = pad;
            let mut time = 0.1;
            let what = match what.split_once('@') {
                Some(("type", text)) => Pressed::Type(text.into()),
                Some(("shot", path)) => {
                    hold = true;
                    Pressed::Shot(path.into())
                }
                Some((kind, place)) => {
                    let (x, y) = place.split_once('x')?;
                    let (x, y) = (x.parse().ok()?, y.parse().ok()?);
                    match kind {
                        "click" => Pressed::Click(x, y),
                        "point" => {
                            hold = true;
                            Pressed::Point(x, y)
                        }
                        "stick" | "move" => {
                            pad.get_or_insert(0);
                            let stick = if kind == "stick" { pad::AIM } else { pad::MOVE };
                            Pressed::Stick(stick, x, y)
                        }
                        _ => return None,
                    }
                }
                None => match (pad, what) {
                    (Some(_), "leave") => {
                        time = 1.5;
                        Pressed::Leave
                    }
                    (Some(_), "plug" | "unplug") => {
                        hold = true;
                        Pressed::Plug(what == "plug")
                    }
                    _ => match raw(pad.is_some(), what) {
                        Some(source) => Pressed::Raw(source),
                        None => Pressed::Action(what.into()),
                    },
                },
            };
            out.push(Self { at, pad, what: what.clone(), down: true });
            if !hold {
                out.push(Self { at: at + time, pad, what, down: false });
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        Some(out)
    }
}

/// Buttons by name.
fn raw(on_pad: bool, name: &str) -> Option<Source> {
    use Source::{Axis, Button, Key};
    Some(match (on_pad, name) {
        (true, "a" | "join") => Button(pad::A),
        (true, "b") => Button(pad::B),
        (true, "x") => Button(pad::X),
        (true, "y") => Button(pad::Y),
        (true, "lb") => Button(pad::LB),
        (true, "rb") => Button(pad::RB),
        (true, "back") => Button(pad::BACK),
        (true, "start") => Button(pad::START),
        (true, "up") => Button(pad::UP),
        (true, "down") => Button(pad::DOWN),
        (true, "left") => Button(pad::LEFT),
        (true, "right") => Button(pad::RIGHT),
        (true, "lt") => Axis(pad::LT, true),
        (true, "rt") => Axis(pad::RT, true),
        (false, "join" | "enter") => Key(controls::ENTER),
        (false, "esc") => Key(controls::ESCAPE),
        (false, "del") => Key(controls::DELETE),
        (false, "backspace") => Key(controls::BACKSPACE),
        (false, "tab") => Key(controls::TAB),
        _ => return None,
    })
}

/// A device that only exists in a script.
fn event_for(device: Device, source: Source, down: bool) -> Gd<InputEvent> {
    let number = match device {
        Device::Pad(n) => n,
        Device::Keyboard => 0,
    };
    match source {
        Source::Key(code) => {
            let mut e = InputEventKey::new_gd();
            let key = Key::from_ord(code);
            e.set_physical_keycode(key);
            e.set_keycode(key);
            if (32..127).contains(&code) {
                e.set_unicode(code as u32);
            }
            e.set_pressed(down);
            e.upcast()
        }
        Source::Mouse(b) => {
            let mut e = InputEventMouseButton::new_gd();
            e.set_button_index(MouseButton::from_ord(b));
            e.set_pressed(down);
            e.upcast()
        }
        Source::Button(b) => {
            let mut e = InputEventJoypadButton::new_gd();
            e.set_button_index(JoyButton::from_ord(b));
            e.set_pressed(down);
            e.set_device(number);
            e.upcast()
        }
        Source::Axis(axis, up) => {
            let mut e = InputEventJoypadMotion::new_gd();
            e.set_axis(JoyAxis::from_ord(axis));
            e.set_axis_value(if !down {
                0.0
            } else if up {
                1.0
            } else {
                -1.0
            });
            e.set_device(number);
            e.upcast()
        }
    }
}

// ---------------------------------------------------------------- reading

/// What the player touched last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Touched {
    #[default]
    Mouse,
    Keyboard,
    Pad,
}

/// What an event is about.
pub struct Heard {
    pub device: Device,
    pub touched: Touched,
    /// It went down just now.
    pub pressed: Option<Source>,
    /// Closes pages, for Godot.
    pub cancel: bool,
}

impl Heard {
    pub fn meaning(&self) -> Option<Meaning> {
        Some(match self.pressed? {
            Source::Button(pad::A | pad::START)
            | Source::Key(controls::ENTER | controls::KP_ENTER) => Meaning::Join,
            Source::Button(pad::UP..=pad::RIGHT) => Meaning::Steer,
            // Sticks drift.
            Source::Axis(0..=3, _) => return None,
            _ => Meaning::Other,
        })
    }
}

/// One player's share.
#[derive(Default)]
struct Hand {
    aim_dir: Vec2,
    last_aim: Vec2,
    /// Buttons that were down when the interface let go of the input; ignored until released, so
    /// that a click on "resume" is not also a shot.
    stale: Buttons,
    captured: bool,
}

#[derive(Default)]
pub struct InputReader {
    /// For moving through the interface.
    pub touched: Touched,
    /// How far things are pressed, 0..=1.
    held: BTreeMap<(Device, Source), f32>,
    /// Pressed since the last frame.
    pressed: Vec<(Device, Source)>,
    /// Pressed since the last input frame, in case they are released before the next one.
    tapped: Vec<(Device, Source)>,
    /// From scripts, for the keyboard: they work whatever the bindings.
    scripted: BTreeSet<Deed>,
    scripted_presses: Vec<Deed>,
    hands: BTreeMap<Device, Hand>,
    /// Gamepads that only exist in scripts, and whether they are plugged in.
    pretended: BTreeMap<i32, bool>,
    cursor: Option<Cursor>,
}

/// The mouse pointer.
#[derive(Clone, Copy, PartialEq)]
pub enum Cursor {
    Normal,
    /// With a dot in this colour.
    Crosshair(Color),
    Hidden,
}

/// The value of an axis beyond the part that does nothing.
fn beyond(v: f32, dead: f32) -> f32 {
    ((v.abs() - dead) / (1.0 - dead)).clamp(0.0, 1.0) * v.signum()
}

impl InputReader {
    /// Feed every event.
    pub fn event(&mut self, event: &Gd<InputEvent>, swap_sticks: bool) -> Option<Heard> {
        let mut heard = Heard {
            device: Device::Keyboard,
            touched: Touched::Keyboard,
            pressed: None,
            cancel: event.is_action_pressed("ui_cancel"),
        };
        if let Ok(e) = event.clone().try_cast::<InputEventMouseMotion>() {
            heard.touched = Touched::Mouse;
            if e.get_relative().length() <= 1.5 {
                return None;
            }
        } else if let Ok(e) = event.clone().try_cast::<InputEventMouseButton>() {
            heard.touched = Touched::Mouse;
            self.put(&mut heard, Source::Mouse(e.get_button_index().ord()), e.is_pressed());
        } else if let Ok(e) = event.clone().try_cast::<InputEventKey>() {
            if !e.is_echo() {
                let key = e.get_physical_keycode();
                let key = if key == Key::NONE { e.get_keycode() } else { key };
                self.put(&mut heard, Source::Key(key.ord()), e.is_pressed());
            }
        } else if event.clone().try_cast::<InputEventAction>().is_ok() {
            // From a script.
        } else if let Ok(e) = event.clone().try_cast::<InputEventJoypadButton>() {
            heard.device = Device::Pad(e.get_device());
            heard.touched = Touched::Pad;
            self.put(&mut heard, Source::Button(e.get_button_index().ord()), e.is_pressed());
        } else if let Ok(e) = event.clone().try_cast::<InputEventJoypadMotion>() {
            heard.device = Device::Pad(e.get_device());
            heard.touched = Touched::Pad;
            let (axis, value) = (e.get_axis().ord(), e.get_axis_value());
            let axis = if swap_sticks && (0..4).contains(&axis) { (axis + 2) % 4 } else { axis };
            for up in [false, true] {
                let strength = if up { value } else { -value }.max(0.0);
                let key = (heard.device, Source::Axis(axis, up));
                let before = self.held.insert(key, strength).unwrap_or(0.0);
                if strength > FIRM && before <= FIRM {
                    heard.pressed = Some(key.1);
                    self.pressed.push(key);
                    self.tapped.push(key);
                }
            }
        } else {
            return None;
        }
        Some(heard)
    }

    fn put(&mut self, heard: &mut Heard, source: Source, down: bool) {
        let key = (heard.device, source);
        if !down {
            self.held.remove(&key);
        } else if self.held.insert(key, 1.0).is_none() {
            heard.pressed = Some(source);
            self.pressed.push(key);
            self.tapped.push(key);
        }
    }

    /// The window lost the focus, and nobody will say when things are released.
    pub fn let_go(&mut self) {
        self.held.clear();
        self.tapped.clear();
    }

    /// Call at the end of each frame.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.scripted_presses.clear();
    }

    pub fn connected(&self, number: i32) -> bool {
        self.pretended.get(&number).copied().unwrap_or_else(|| {
            Input::singleton().get_connected_joypads().iter_shared().any(|n| n as i32 == number)
        })
    }
    /// All gamepads.
    pub fn pads(&self) -> Vec<i32> {
        let real = Input::singleton().get_connected_joypads();
        let mut all: Vec<i32> = real.iter_shared().map(|n| n as i32).collect();
        all.retain(|n| !self.pretended.contains_key(n));
        all.extend(self.pretended.iter().filter(|p| *p.1).map(|p| *p.0));
        all
    }
    pub fn pretend(&mut self, number: i32, plugged: bool) {
        self.pretended.insert(number, plugged);
        if !plugged {
            self.held.retain(|k, _| k.0 != Device::Pad(number));
        }
    }

    // ---------------------------------------------------------------- questions

    /// Whether it went down in this frame.
    pub fn just(&self, device: Device, deed: Deed, controls: &Controls) -> bool {
        let scripted = device == Device::Keyboard && self.scripted_presses.contains(&deed);
        scripted
            || controls.sources(kind(device), deed).any(|s| self.pressed.contains(&(device, s)))
    }
    pub fn just_source(&self, device: Device, source: Source) -> bool {
        self.pressed.contains(&(device, source))
    }

    pub fn held_source(&self, device: Device, source: Source) -> bool {
        self.held.contains_key(&(device, source))
    }

    /// How far it is pressed.
    fn strength(&self, device: Device, deed: Deed, controls: &Controls) -> f32 {
        if device == Device::Keyboard && self.scripted.contains(&deed) {
            return 1.0;
        }
        let one = |s: Source| {
            let v = self.held.get(&(device, s)).copied().unwrap_or(0.0);
            match s {
                Source::Axis(0..=1, _) => beyond(v, controls.move_dead),
                Source::Axis(2..=3, _) => beyond(v, controls.aim_dead),
                Source::Axis(..) => beyond(v, 0.3),
                _ => v,
            }
        };
        controls.sources(kind(device), deed).map(one).fold(0.0, f32::max)
    }
    pub fn held(&self, device: Device, deed: Deed, controls: &Controls) -> bool {
        self.strength(device, deed, controls) > 0.0
    }

    /// One player's controls right now. `me` is where the blob is, `mouse` the world position of
    /// the mouse pointer. While `captured`, the interface has the input and the blob gets nothing.
    pub fn frame(
        &mut self,
        device: Device,
        controls: &Controls,
        seq: u32,
        me: Vec2,
        mouse: Vec2,
        captured: bool,
    ) -> InputFrame {
        let mut raw = Buttons::empty();
        for (button, deed) in [
            (Buttons::JUMP, Deed::Jump),
            (Buttons::DOWN, Deed::Down),
            (Buttons::FIRE, Deed::Fire),
            (Buttons::PULSE, Deed::Pulse),
            (Buttons::RELOAD, Deed::Reload),
        ] {
            // A stick is rarely pushed exactly sideways.
            let firm = if deed == Deed::Down { 0.6 } else { 0.0 };
            let tapped =
                || controls.sources(kind(device), deed).any(|s| self.tapped.contains(&(device, s)));
            raw.set(button, self.strength(device, deed, controls) > firm || tapped());
        }
        self.tapped.retain(|t| t.0 != device);
        let side = |d| self.strength(device, d, controls);
        let move_x = side(Deed::Right) - side(Deed::Left);
        let axis = |i: i32| {
            let half = |up| self.held.get(&(device, Source::Axis(i, up))).copied().unwrap_or(0.0);
            half(true) - half(false)
        };
        let stick = Vec2 { x: axis(pad::AIM), y: axis(pad::AIM + 1) };

        let hand = self.hands.entry(device).or_default();
        if captured {
            hand.captured = true;
            return InputFrame::new(seq, 0.0, hand.last_aim, Buttons::empty());
        }
        if std::mem::take(&mut hand.captured) {
            hand.stale = raw;
        }
        hand.stale &= raw;
        hand.last_aim = match device {
            Device::Pad(_) => {
                if hand.aim_dir == Vec2::ZERO {
                    hand.aim_dir = Vec2 { x: 1.0, y: 0.0 };
                }
                if stick.length() > controls.aim_dead {
                    let want = stick.normalize_or(hand.aim_dir);
                    let left = (1.0 - controls.aim_speed).max(0.0).sqrt() * 0.95;
                    let turn = (want.angle() - hand.aim_dir.angle() + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    hand.aim_dir = Vec2::from_angle(want.angle() - turn * left);
                }
                me + hand.aim_dir * PAD_AIM
            }
            Device::Keyboard => mouse,
        };
        InputFrame::new(seq, move_x, hand.last_aim, raw - hand.stale)
    }

    /// Nobody plays at the moment. What is being pressed now is not meant for the blobs, even
    /// when they get the input back.
    pub fn suspend(&mut self) {
        self.hands.values_mut().for_each(|h| h.captured = true);
        self.tapped.clear();
    }

    /// Where somebody without a mouse aims.
    pub fn aim(&self, device: Device) -> Option<Vec2> {
        let pad = matches!(device, Device::Pad(_));
        self.hands.get(&device).filter(|h| pad && !h.captured).map(|h| h.last_aim)
    }
    // ---------------------------------------------------------------- scripts

    /// Makes Godot believe that something was pressed or released.
    pub fn simulate(&mut self, press: &Press, controls: &Controls) {
        let mut input = Input::singleton();
        let device = press.pad.map_or(Device::Keyboard, Device::Pad);
        if let Some(n) = press.pad {
            self.pretended.entry(n).or_insert(true);
        }
        match &press.what {
            Pressed::Action(name) => match (Deed::parse(name), device) {
                // Not by way of the mouse button, which would also click on something.
                (Some(deed), Device::Keyboard) => {
                    if !press.down {
                        self.scripted.remove(&deed);
                    } else if self.scripted.insert(deed) {
                        self.scripted_presses.push(deed);
                    }
                }
                (Some(deed), Device::Pad(_)) => {
                    let source = controls.sources(Kind::Pad, deed).next();
                    if let Some(source) = source {
                        input.parse_input_event(&event_for(device, source, press.down));
                    }
                }
                (None, _) => {
                    let mut e = InputEventAction::new_gd();
                    e.set_action(name.as_str());
                    e.set_pressed(press.down);
                    input.parse_input_event(&e);
                }
            },
            Pressed::Raw(source) => {
                input.parse_input_event(&event_for(device, *source, press.down))
            }
            Pressed::Leave => {
                let back = Source::Button(pad::BACK);
                input.parse_input_event(&event_for(device, back, press.down));
            }
            Pressed::Type(text) => {
                for c in text.chars().filter(char::is_ascii_alphanumeric) {
                    // Godot's key codes for these are their (upper case) character codes.
                    let key = Source::Key(c.to_ascii_uppercase() as i32);
                    let mut e = event_for(device, key, press.down).cast::<InputEventKey>();
                    e.set_unicode(c as u32);
                    input.parse_input_event(&e);
                }
            }
            &Pressed::Stick(first, x, y) => {
                for (axis, value) in [(first, x), (first + 1, y)] {
                    let mut e = InputEventJoypadMotion::new_gd();
                    e.set_axis(JoyAxis::from_ord(axis));
                    e.set_axis_value(if press.down { value as f32 / 100.0 } else { 0.0 });
                    e.set_device(press.pad.unwrap_or(0));
                    input.parse_input_event(&e);
                }
            }
            &Pressed::Click(x, y) | &Pressed::Point(x, y) => {
                let at = on_window((x, y));
                if press.down {
                    let mut e = InputEventMouseMotion::new_gd();
                    e.set_position(at);
                    e.set_global_position(at);
                    e.set_relative(Vector2::new(5.0, 5.0));
                    input.parse_input_event(&e);
                    // Aiming asks where the pointer really is.
                    input.warp_mouse(at);
                }
                if let Pressed::Click(..) = press.what {
                    let mut e = InputEventMouseButton::new_gd();
                    e.set_position(at);
                    e.set_global_position(at);
                    e.set_button_index(MouseButton::LEFT);
                    e.set_pressed(press.down);
                    input.parse_input_event(&e);
                }
            }
            &Pressed::Mouse(button, at, mods) => {
                if button < 4 && press.down {
                    self.simulate_motion(at, 0, mods);
                }
                let mut e = event_for(device, Source::Mouse(button), press.down)
                    .cast::<InputEventMouseButton>();
                e.set_position(on_window(at));
                e.set_global_position(on_window(at));
                set_mods(&mut e.clone().upcast(), mods);
                input.parse_input_event(&e);
            }
            &Pressed::Drag(at, mods) => self.simulate_motion(at, 1, mods),
            &Pressed::Key(code, mods) => {
                let e = event_for(device, Source::Key(code), press.down);
                set_mods(&mut e.clone().cast(), mods);
                input.parse_input_event(&e);
            }
            Pressed::Clip(text) => DisplayServer::singleton().clipboard_set(text),
            &Pressed::Plug(there) => self.pretend(press.pad.unwrap_or(0), there),
            Pressed::Shot(_) => {} // for `game_root`
        }
    }

    fn simulate_motion(&mut self, at: V, buttons: u64, mods: Mods) {
        let mut e = InputEventMouseMotion::new_gd();
        e.set_position(on_window(at));
        e.set_global_position(on_window(at));
        e.set_relative(Vector2::new(5.0, 5.0));
        e.set_button_mask(MouseButtonMask::from_ord(buttons));
        set_mods(&mut e.clone().upcast(), mods);
        Input::singleton().parse_input_event(&e);
    }

    // ---------------------------------------------------------------- mouse pointer

    /// Back to normal; Godot must not outlive our picture of a crosshair.
    pub fn reset_cursor(&mut self) {
        self.show_cursor(Cursor::Normal);
    }

    /// Shows the right mouse pointer.
    pub fn show_cursor(&mut self, want: Cursor) {
        if self.cursor == Some(want) {
            return;
        }
        let mut input = Input::singleton();
        let hidden = want == Cursor::Hidden;
        let mode = if hidden { input::MouseMode::HIDDEN } else { input::MouseMode::VISIBLE };
        input.set_mouse_mode(mode);
        match want {
            Cursor::Crosshair(color) => {
                let hotspot = Vector2::new(CURSOR as f32 / 2.0, CURSOR as f32 / 2.0);
                let image = crosshair_image(color);
                input.set_custom_mouse_cursor_ex(&image).hotspot(hotspot).done();
            }
            _ => input.set_custom_mouse_cursor(Gd::null_arg()),
        }
        self.cursor = Some(want);
    }
}

/// Mouse events are in window pixels; the picture is scaled to fit and centred.
fn on_window(at: V) -> Vector2 {
    let window = DisplayServer::singleton().window_get_size();
    let window = Vector2::new(window.x as f32, window.y as f32);
    let screen = Vector2::new(1920.0, 1080.0);
    let scale = (window.x / screen.x).min(window.y / screen.y);
    (Vector2::new(at.0 as f32, at.1 as f32) - screen * 0.5) * scale + window * 0.5
}

fn set_mods(e: &mut Gd<InputEventWithModifiers>, [shift, ctrl, alt]: Mods) {
    e.set_shift_pressed(shift);
    e.set_ctrl_pressed(ctrl);
    e.set_alt_pressed(alt);
}

pub fn kind(device: Device) -> Kind {
    match device {
        Device::Keyboard => Kind::Keyboard,
        Device::Pad(_) => Kind::Pad,
    }
}

const CURSOR: i32 = 48;

/// A ring with a dot, dark-edged to be visible on anything.
fn crosshair_image(dot_color: Color) -> Gd<ImageTexture> {
    let mut img =
        Image::create_empty(CURSOR, CURSOR, false, image::Format::RGBA8).expect("valid size");
    let mid = (CURSOR as f32 - 1.0) / 2.0;
    for y in 0..CURSOR {
        for x in 0..CURSOR {
            let r = Vector2::new(x as f32 - mid, y as f32 - mid).length();
            // Coverage of a circle line of the given radius and width.
            let line =
                |radius: f32, width: f32| (width / 2.0 + 0.5 - (r - radius).abs()).clamp(0.0, 1.0);
            let dark = line(16.0, 8.0).max((6.0 - r).clamp(0.0, 1.0));
            let light = line(16.0, 3.5);
            let dot = (4.0 - r).clamp(0.0, 1.0);
            let ink = Color::from_rgb(0.09, 0.07, 0.15);
            let color = ink
                .lerp(Color::from_rgb(1.0, 0.96, 0.89), light as f64)
                .lerp(dot_color, dot as f64);
            img.set_pixel(x, y, color.with_alpha(dark.max(light).max(dot)));
        }
    }
    ImageTexture::create_from_image(&img).expect("valid image")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hands {
        input: InputReader,
        controls: Controls,
        seq: u32,
    }
    impl Hands {
        fn frame(&mut self, captured: bool) -> Buttons {
            self.seq += 1;
            let (me, mouse) = (Vec2::ZERO, Vec2 { x: 1.0, y: 0.0 });
            let device = Device::Keyboard;
            self.input.frame(device, &self.controls, self.seq, me, mouse, captured).buttons
        }
        fn put(&mut self, down: bool) {
            let mut heard = Heard {
                device: Device::Keyboard,
                touched: Touched::Mouse,
                pressed: None,
                cancel: false,
            };
            self.input.put(&mut heard, Source::Mouse(1), down);
        }
    }

    /// The click on RESUME is not a shot, whether the world stood still behind the menu
    /// (`suspend`) or went on (`captured`).
    #[test]
    fn what_closes_a_menu_does_nothing_else() {
        for offline in [true, false] {
            let (input, controls) = Default::default();
            let mut h = Hands { input, controls, seq: 0 };
            assert_eq!(h.frame(false), Buttons::empty());
            let wait = |h: &mut Hands| {
                if offline {
                    h.input.suspend();
                } else {
                    assert_eq!(h.frame(true), Buttons::empty());
                }
            };
            wait(&mut h);
            h.put(true);
            wait(&mut h);
            for _ in 0..5 {
                assert_eq!(h.frame(false), Buttons::empty(), "still held, offline: {offline}");
            }
            h.put(false);
            assert_eq!(h.frame(false), Buttons::empty());
            h.put(true);
            assert_eq!(h.frame(false), Buttons::FIRE);
            h.put(false);
            assert_eq!(h.frame(false), Buttons::empty());
            // Too short for a frame, but it happened.
            h.put(true);
            h.put(false);
            assert_eq!(h.frame(false), Buttons::FIRE);
        }
    }
}
