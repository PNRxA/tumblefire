//! Reading keyboard, mouse and gamepad. Actions are registered with Godot's `InputMap` at start,
//! from the table below.

use godot::classes::{
    DisplayServer, Image, ImageTexture, Input, InputEvent, InputEventAction,
    InputEventJoypadButton, InputEventJoypadMotion, InputEventKey, InputEventMouseButton,
    InputEventMouseMotion, InputMap, image, input,
};
use godot::global::{JoyAxis, JoyButton, Key, MouseButton};
use godot::prelude::*;
use tumblefire_core::Vec2;
use tumblefire_core::protocol::{Buttons, InputFrame};

/// How far from the blob a gamepad aims, in metres.
const PAD_AIM: f32 = 6.0;
const DEAD_ZONE: f32 = 0.3;

enum Bind {
    Key(Key),
    Mouse(MouseButton),
    Pad(JoyButton),
    Axis(JoyAxis, f32),
}

const LEFT: &str = "game_left";
const RIGHT: &str = "game_right";
const JUMP: &str = "game_jump";
const DOWN: &str = "game_down";
const FIRE: &str = "game_fire";
const PULSE: &str = "game_pulse";
const RELOAD: &str = "game_reload";
pub const SCOREBOARD: &str = "game_scoreboard";
pub const PAUSE: &str = "game_pause";
pub const EMOTES: [&str; 4] = ["game_emote_1", "game_emote_2", "game_emote_3", "game_emote_4"];
/// Choose a card on the full-screen page. There, the d-pad moves the selection instead.
pub const PICKS: [&str; 5] = ["pick_1", "pick_2", "pick_3", "pick_4", "pick_5"];
/// Choose a card while fighting.
pub const QUICK_PICKS: [&str; 3] = ["quick_pick_1", "quick_pick_2", "quick_pick_3"];

fn bindings() -> Vec<(&'static str, Vec<Bind>)> {
    use Bind::{Axis, Key as K, Mouse, Pad};
    vec![
        (LEFT, vec![K(Key::A), K(Key::LEFT), Axis(JoyAxis::LEFT_X, -1.0)]),
        (RIGHT, vec![K(Key::D), K(Key::RIGHT), Axis(JoyAxis::LEFT_X, 1.0)]),
        (
            JUMP,
            vec![
                K(Key::W),
                K(Key::UP),
                K(Key::SPACE),
                Pad(JoyButton::A),
                Pad(JoyButton::LEFT_SHOULDER),
            ],
        ),
        (DOWN, vec![K(Key::S), K(Key::DOWN), Axis(JoyAxis::LEFT_Y, 1.0)]),
        (FIRE, vec![Mouse(MouseButton::LEFT), Axis(JoyAxis::TRIGGER_RIGHT, 1.0)]),
        (
            PULSE,
            vec![
                Mouse(MouseButton::RIGHT),
                Axis(JoyAxis::TRIGGER_LEFT, 1.0),
                Pad(JoyButton::RIGHT_SHOULDER),
            ],
        ),
        (RELOAD, vec![K(Key::R), Pad(JoyButton::X)]),
        (EMOTES[0], vec![K(Key::KEY_1), Pad(JoyButton::DPAD_UP)]),
        (EMOTES[1], vec![K(Key::KEY_2), Pad(JoyButton::DPAD_RIGHT)]),
        (EMOTES[2], vec![K(Key::KEY_3), Pad(JoyButton::DPAD_DOWN)]),
        (EMOTES[3], vec![K(Key::KEY_4), Pad(JoyButton::DPAD_LEFT)]),
        (PICKS[0], vec![K(Key::KEY_1)]),
        (PICKS[1], vec![K(Key::KEY_2)]),
        (PICKS[2], vec![K(Key::KEY_3)]),
        (PICKS[3], vec![K(Key::KEY_4)]),
        (PICKS[4], vec![K(Key::KEY_5)]),
        (QUICK_PICKS[0], vec![K(Key::KEY_1), Pad(JoyButton::DPAD_LEFT)]),
        (QUICK_PICKS[1], vec![K(Key::KEY_2), Pad(JoyButton::DPAD_UP)]),
        (QUICK_PICKS[2], vec![K(Key::KEY_3), Pad(JoyButton::DPAD_RIGHT)]),
        (SCOREBOARD, vec![K(Key::TAB), Pad(JoyButton::BACK)]),
        (PAUSE, vec![K(Key::ESCAPE), Pad(JoyButton::START)]),
    ]
}

pub fn register_actions() {
    let mut map = InputMap::singleton();
    for (name, binds) in bindings() {
        if map.has_action(name) {
            continue; // e.g. bound differently in the project settings
        }
        map.add_action_ex(name).deadzone(DEAD_ZONE).done();
        for bind in binds {
            let event: Gd<InputEvent> = match bind {
                Bind::Key(k) => {
                    let mut e = InputEventKey::new_gd();
                    e.set_physical_keycode(k);
                    e.upcast()
                }
                Bind::Mouse(b) => {
                    let mut e = InputEventMouseButton::new_gd();
                    e.set_button_index(b);
                    e.upcast()
                }
                Bind::Pad(b) => {
                    let mut e = InputEventJoypadButton::new_gd();
                    e.set_button_index(b);
                    e.set_device(-1);
                    e.upcast()
                }
                Bind::Axis(axis, sign) => {
                    let mut e = InputEventJoypadMotion::new_gd();
                    e.set_axis(axis);
                    e.set_axis_value(sign);
                    e.set_device(-1);
                    e.upcast()
                }
            };
            map.action_add_event(name, &event);
        }
    }
}

pub fn just_pressed(action: &str) -> bool {
    Input::singleton().is_action_just_pressed(action)
}
pub fn held(action: &str) -> bool {
    Input::singleton().is_action_pressed(action)
}

/// One step of `--press`.
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    /// Seconds since start.
    pub at: f64,
    pub what: Pressed,
    pub down: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pressed {
    /// Name of an action, ours or one of Godot's `ui_*`.
    Action(String),
    /// Left mouse button at this place on a 1920x1080 screen.
    Click(i32, i32),
    /// Right stick of a gamepad, in percent.
    Stick(i32, i32),
    /// Keys of a keyboard, one after the other: letters and digits.
    Type(String),
}

impl Press {
    /// `1.5:game_pause,2:click@960x500,3:+game_right,4:+stick@80x-60`: what to press, and when. They are
    /// released shortly after, or never with a `+`. `4:type@ABCD` types.
    pub fn parse(script: &str) -> Option<Vec<Self>> {
        let mut out = vec![];
        for step in script.split(',') {
            let (at, what) = step.split_once(':')?;
            let at: f64 = at.parse().ok()?;
            let (hold, what) = what.strip_prefix('+').map_or((false, what), |w| (true, w));
            let what = match what.split_once('@') {
                Some(("type", text)) => Pressed::Type(text.into()),
                Some((kind, place)) => {
                    let (x, y) = place.split_once('x')?;
                    let (x, y) = (x.parse().ok()?, y.parse().ok()?);
                    match kind {
                        "click" => Pressed::Click(x, y),
                        "stick" => Pressed::Stick(x, y),
                        _ => return None,
                    }
                }
                None => Pressed::Action(what.into()),
            };
            out.push(Self { at, what: what.clone(), down: true });
            if !hold {
                out.push(Self { at: at + 0.1, what, down: false });
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        Some(out)
    }
}

/// Makes Godot believe that something was pressed or released.
pub fn simulate(press: &Press) {
    let mut input = Input::singleton();
    match &press.what {
        Pressed::Action(name) => {
            let mut e = InputEventAction::new_gd();
            e.set_action(name.as_str());
            e.set_pressed(press.down);
            input.parse_input_event(&e);
        }
        Pressed::Type(text) => {
            for c in text.chars().filter(char::is_ascii_alphanumeric) {
                let mut e = InputEventKey::new_gd();
                // Godot's key codes for these are their (upper case) character codes.
                let key = Key::from_ord(c.to_ascii_uppercase() as i32);
                e.set_physical_keycode(key);
                e.set_keycode(key);
                e.set_unicode(c as u32);
                e.set_pressed(press.down);
                input.parse_input_event(&e);
            }
        }
        &Pressed::Stick(x, y) => {
            for (axis, value) in [(JoyAxis::RIGHT_X, x), (JoyAxis::RIGHT_Y, y)] {
                let mut e = InputEventJoypadMotion::new_gd();
                e.set_axis(axis);
                e.set_axis_value(if press.down { value as f32 / 100.0 } else { 0.0 });
                input.parse_input_event(&e);
            }
        }
        &Pressed::Click(x, y) => {
            // Mouse events are in window pixels; the picture is scaled to fit and centred.
            let window = DisplayServer::singleton().window_get_size();
            let window = Vector2::new(window.x as f32, window.y as f32);
            let screen = Vector2::new(1920.0, 1080.0);
            let scale = (window.x / screen.x).min(window.y / screen.y);
            let at = (Vector2::new(x as f32, y as f32) - screen * 0.5) * scale + window * 0.5;
            if press.down {
                let mut e = InputEventMouseMotion::new_gd();
                e.set_position(at);
                e.set_global_position(at);
                e.set_relative(Vector2::new(5.0, 5.0));
                input.parse_input_event(&e);
            }
            let mut e = InputEventMouseButton::new_gd();
            e.set_position(at);
            e.set_global_position(at);
            e.set_button_index(MouseButton::LEFT);
            e.set_pressed(press.down);
            input.parse_input_event(&e);
        }
    }
}

/// What the player touched last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Mouse,
    Keyboard,
    Pad,
}

#[derive(Default)]
pub struct InputReader {
    /// For moving through the interface.
    pub device: Device,
    /// Aiming with a stick rather than the mouse.
    pub pad_aim: bool,
    pad: i32,
    aim_dir: Vec2,
    /// Buttons that were down when the interface let go of the input; ignored until released, so
    /// that a click on "resume" is not also a shot.
    stale: Buttons,
    captured: bool,
    last_aim: Vec2,
    cursor: Option<Cursor>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cursor {
    Normal,
    Crosshair,
    Hidden,
}

impl InputReader {
    /// Feed every event, to learn what the player is holding.
    pub fn event(&mut self, event: &Gd<InputEvent>) {
        if let Ok(e) = event.clone().try_cast::<InputEventMouseMotion>() {
            if e.get_relative().length() > 1.5 {
                (self.device, self.pad_aim) = (Device::Mouse, false);
            }
        } else if event.clone().try_cast::<InputEventMouseButton>().is_ok() {
            (self.device, self.pad_aim) = (Device::Mouse, false);
        } else if event.clone().try_cast::<InputEventKey>().is_ok()
            || event.clone().try_cast::<InputEventAction>().is_ok()
        {
            self.device = Device::Keyboard;
        } else if let Ok(e) = event.clone().try_cast::<InputEventJoypadButton>() {
            (self.device, self.pad_aim, self.pad) = (Device::Pad, true, e.get_device());
        } else if let Ok(e) = event.clone().try_cast::<InputEventJoypadMotion>()
            && e.get_axis_value().abs() > 0.5
        {
            (self.device, self.pad_aim, self.pad) = (Device::Pad, true, e.get_device());
        }
    }

    /// The controls right now. `me` is where the blob is, `mouse` the world position of the mouse
    /// pointer. While `captured`, the interface has the input and the blob gets nothing.
    pub fn frame(&mut self, seq: u32, me: Vec2, mouse: Vec2, captured: bool) -> InputFrame {
        let input = Input::singleton();
        let mut raw = Buttons::empty();
        for (button, action) in [
            (Buttons::JUMP, JUMP),
            (Buttons::DOWN, DOWN),
            (Buttons::FIRE, FIRE),
            (Buttons::PULSE, PULSE),
            (Buttons::RELOAD, RELOAD),
        ] {
            // A stick is rarely pushed exactly sideways.
            let strength = input.get_action_strength(action);
            raw.set(button, strength > if button == Buttons::DOWN { 0.6 } else { 0.0 });
        }
        if captured {
            self.captured = true;
            return InputFrame::new(seq, 0.0, self.last_aim, Buttons::empty());
        }
        if std::mem::take(&mut self.captured) {
            self.stale = raw;
        }
        self.stale &= raw;

        let move_x = input.get_axis(LEFT, RIGHT);
        self.last_aim = if self.pad_aim {
            let stick = Vec2 {
                x: input.get_joy_axis(self.pad, JoyAxis::RIGHT_X),
                y: input.get_joy_axis(self.pad, JoyAxis::RIGHT_Y),
            };
            if stick.length() > DEAD_ZONE {
                self.aim_dir = stick.normalize_or(self.aim_dir);
            } else if self.aim_dir == Vec2::ZERO {
                self.aim_dir = Vec2 { x: 1.0, y: 0.0 };
            }
            me + self.aim_dir * PAD_AIM
        } else {
            mouse
        };
        InputFrame::new(seq, move_x, self.last_aim, raw - self.stale)
    }

    /// Where a crosshair must be drawn, because the mouse pointer is not it.
    pub fn crosshair(&self) -> Option<Vec2> {
        (self.pad_aim && !self.captured).then_some(self.last_aim)
    }

    /// Back to normal; Godot must not outlive our picture of a crosshair.
    pub fn reset_cursor(&mut self) {
        self.pad_aim = false;
        self.update_cursor(false);
    }

    /// Shows the right mouse pointer.
    pub fn update_cursor(&mut self, in_game: bool) {
        let want = match (in_game, self.pad_aim) {
            (true, true) => Cursor::Hidden,
            (true, false) => Cursor::Crosshair,
            (false, _) => Cursor::Normal,
        };
        if self.cursor == Some(want) {
            return;
        }
        let mut input = Input::singleton();
        let hidden = want == Cursor::Hidden;
        let mode = if hidden { input::MouseMode::HIDDEN } else { input::MouseMode::VISIBLE };
        input.set_mouse_mode(mode);
        match want {
            Cursor::Crosshair => {
                let hotspot = Vector2::new(CURSOR as f32 / 2.0, CURSOR as f32 / 2.0);
                input.set_custom_mouse_cursor_ex(&crosshair_image()).hotspot(hotspot).done();
            }
            _ => input.set_custom_mouse_cursor(Gd::null_arg()),
        }
        self.cursor = Some(want);
    }
}

const CURSOR: i32 = 48;

/// A ring with a dot, dark-edged to be visible on anything.
fn crosshair_image() -> Gd<ImageTexture> {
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
                .lerp(Color::from_rgb(1.0, 0.42, 0.29), dot as f64);
            img.set_pixel(x, y, color.with_alpha(dark.max(light).max(dot)));
        }
    }
    ImageTexture::create_from_image(&img).expect("valid image")
}
