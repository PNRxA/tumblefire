//! What the player configured, and its file format (a small subset of Godot's `ConfigFile`).
//! Free of Godot types.

use tumblefire_core::protocol::{MAX_NAME_CHARS, PlayerLook};

pub const DEFAULT_SERVER: &str = "ws://127.0.0.1:7777";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub look: PlayerLook,
    pub server: String,
    /// Volumes and shake are 0..=1.
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub voice: f32,
    pub shake: f32,
    pub fullscreen: bool,
    pub vsync: bool,
    /// Show the own blob ahead of the server's word; see `predict.rs`.
    pub prediction: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: "Player".into(),
            look: PlayerLook::default(),
            server: DEFAULT_SERVER.into(),
            master: 0.8,
            music: 0.6,
            sfx: 0.9,
            voice: 0.9,
            shake: 1.0,
            fullscreen: false,
            vsync: true,
            prediction: true,
        }
    }
}

impl Settings {
    /// Anything missing or malformed keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let string = || value.strip_prefix('"')?.strip_suffix('"').map(unescape);
            let unit = |slot: &mut f32| {
                if let Some(v) = value.parse::<f32>().ok().filter(|v| v.is_finite()) {
                    *slot = v.clamp(0.0, 1.0);
                }
            };
            let byte = |slot: &mut u8| *slot = value.parse().unwrap_or(*slot);
            let flag = |slot: &mut bool| *slot = value.parse().unwrap_or(*slot);
            match key.trim() {
                "name" => {
                    if let Some(v) = string() {
                        s.name = v.chars().take(MAX_NAME_CHARS).collect();
                    }
                }
                "server" => s.server = string().filter(|v| !v.is_empty()).unwrap_or(s.server),
                "color" => byte(&mut s.look.color),
                "face" => byte(&mut s.look.face),
                "hat" => byte(&mut s.look.hat),
                "master" => unit(&mut s.master),
                "music" => unit(&mut s.music),
                "sfx" => unit(&mut s.sfx),
                "voice" => unit(&mut s.voice),
                "screen_shake" => unit(&mut s.shake),
                "fullscreen" => flag(&mut s.fullscreen),
                "vsync" => flag(&mut s.vsync),
                "prediction" => flag(&mut s.prediction),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let PlayerLook { color, face, hat } = self.look;
        format!(
            "[player]\nname=\"{}\"\ncolor={color}\nface={face}\nhat={hat}\n\n\
             [network]\nserver=\"{}\"\nprediction={}\n\n\
             [audio]\nmaster={:.2}\nmusic={:.2}\nsfx={:.2}\nvoice={:.2}\n\n\
             [video]\nfullscreen={}\nvsync={}\nscreen_shake={:.2}\n",
            escape(&self.name),
            escape(&self.server),
            self.prediction,
            self.master,
            self.music,
            self.sfx,
            self.voice,
            self.fullscreen,
            self.vsync,
            self.shake,
        )
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ")
}
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    out
}

/// Completes what people type: `example.com` means `ws://example.com:7777`. Leaves the port out
/// for `wss`, where the standard one is more likely.
pub fn normalize_server(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return DEFAULT_SERVER.into();
    }
    if s.contains("://") { s.into() } else { format!("ws://{s}") }
}

/// Keeps what can be part of a room code, in the form the server prints it.
pub fn normalize_code(input: &str) -> String {
    let max = tumblefire_core::protocol::ROOM_CODE_LEN;
    input.chars().filter(char::is_ascii_alphanumeric).take(max).collect::<String>().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let s = Settings {
            name: "A\"b\\c = d".into(),
            look: PlayerLook { color: 3, face: 2, hat: 200 },
            server: "wss://play.example".into(),
            music: 0.25,
            fullscreen: true,
            vsync: false,
            prediction: false,
            ..Default::default()
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn damage_is_contained() {
        let s =
            Settings::parse("[x]\nmaster=NaN\nsfx=7\nname=oops\ncolor=-1\nvsync=maybe\n=\nmusic");
        assert_eq!(s, Settings { sfx: 1.0, ..Default::default() });
    }

    #[test]
    fn normalizes() {
        assert_eq!(normalize_server(" example.com:9 "), "ws://example.com:9");
        assert_eq!(normalize_server("wss://a/"), "wss://a");
        assert_eq!(normalize_server(""), DEFAULT_SERVER);
        assert_eq!(normalize_code(" ab-c9z"), "ABC9");
    }
}
