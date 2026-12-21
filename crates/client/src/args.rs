//! Options after `--` on the Godot command line.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    /// `--connect=ws://host:port`. Without it the game runs offline in-process.
    pub connect: Option<String>,
    /// `--local`: offline, even if `--connect` is given too.
    pub local: bool,
    /// `--name=...`
    pub name: Option<String>,
    /// `--room=CODE`
    pub room: Option<String>,
    /// `--shot=/abs/path.png`: save a screenshot...
    pub shot: Option<String>,
    /// `--shot-after=<seconds>`: ...this long after start (default 3).
    pub shot_after: Option<f64>,
    /// `--quit-after=<seconds>`. Defaults to right after the screenshot, if there is one.
    pub quit_after: Option<f64>,
    /// `--autoplay`: generate input instead of reading the devices.
    pub autoplay: bool,
}

impl Args {
    /// Returns the options and a complaint for each argument that made no sense.
    pub fn parse(args: impl IntoIterator<Item = String>) -> (Self, Vec<String>) {
        let mut out = Self::default();
        let mut errors = vec![];
        for arg in args {
            let (key, value) = match arg.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (arg.as_str(), None),
            };
            let seconds = || value.as_deref().and_then(|v| v.parse::<f64>().ok());
            let ok = match key {
                "--local" => {
                    out.local = true;
                    true
                }
                "--autoplay" => {
                    out.autoplay = true;
                    true
                }
                "--connect" => set(&mut out.connect, value),
                "--name" => set(&mut out.name, value),
                "--room" => set(&mut out.room, value),
                "--shot" => set(&mut out.shot, value),
                "--shot-after" => set(&mut out.shot_after, seconds()),
                "--quit-after" => set(&mut out.quit_after, seconds()),
                _ => false,
            };
            if !ok {
                errors.push(format!("ignoring argument {arg:?}"));
            }
        }
        (out, errors)
    }
}

fn set<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    let ok = value.is_some();
    *slot = value.or(slot.take());
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_reports() {
        let input = ["--connect=ws://a:1", "--autoplay", "--shot-after=2.5", "--quit-after=x", "?"];
        let (args, errors) = Args::parse(input.map(String::from));
        assert_eq!(args.connect.as_deref(), Some("ws://a:1"));
        assert!(args.autoplay && !args.local);
        assert_eq!((args.shot_after, args.quit_after), (Some(2.5), None));
        assert_eq!(errors.len(), 2);
    }
}
