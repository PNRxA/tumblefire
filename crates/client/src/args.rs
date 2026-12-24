//! Options after `--` on the Godot command line.

use crate::input::Press;
use crate::net::online::View;
use crate::net::{Lag, Scenario};
use crate::ui::Page;
use crate::ui::lobby::Tab;
use crate::ui::proofs;
use crate::ui::rules::set_by_name;
use tumblefire_core::protocol::RoomSettings;
use tumblefire_core::room::{BotSpec, RoomConfig};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    /// `--connect=ws://host:port`: skip the menu and play on this server. With `--screen=browser`
    /// or `join`: only use it from there.
    pub connect: Option<String>,
    /// `--host-online`: skip the menu, and play a game that friends can join by code; with the
    /// rules below. If the run is scripted, the code is in the log.
    pub host_online: bool,
    /// `--join-code=7K3M-QX9D`: skip the menu and join such a game.
    pub join_code: Option<String>,
    /// `--relay-only`: hide the address of this computer, whether hosting or joining: as if both
    /// were switched on. Hosting, that hides the guests as well.
    pub relay_only: bool,
    /// `--online=<state>`: for looking at the interface: pretend that a game among friends is
    /// going like that (see [`View::pretend`]).
    pub online: Option<View>,
    /// `--local`: skip the menu and play offline, even if `--connect` is given too.
    pub local: bool,
    /// `--demo=<scenario>`: skip the menu and play a scripted scene (see [`Scenario`]).
    pub demo: Option<Scenario>,
    /// `--screen=<page>`: open this page straight away, in the menu or on top of a game.
    pub screen: Option<Page>,
    /// `--tutorial` / `--practice`: skip the menu and go there.
    pub tutorial: bool,
    pub practice: bool,
    /// `--profile=<path>`: keep stats and unlocks in this file, even if the run is scripted;
    /// `--profile=demo`: act as if somebody had played for weeks, and keep nothing.
    pub profile: Option<String>,
    /// `--tab=<n>`: which tab to open on pages that have some, from 0.
    pub tab: Option<usize>,
    /// `--editor-map=<map>`: open the editor with a built-in map (`blank` is one, too), a map of
    /// one's own, a file, or a share code.
    pub editor_map: Option<String>,
    /// `--maps-dir=<path>`: where the maps are that were made in the editor. By default, scripted
    /// runs start with none, in a directory of their own.
    pub maps_dir: Option<String>,
    /// `--proof=<sheet>`: show everything of one kind on one sheet (see [`proofs`]).
    pub proof: Option<String>,
    /// `--brand=<directory>`: save the pictures for icons there.
    pub brand: Option<String>,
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
    /// `--press=<seconds>:<action>,...`: scripted input (see [`Press`]).
    pub press: Vec<Press>,
    /// `--lag=80,20`: pretend that the server is far away (see [`Lag`]).
    pub lag: Option<Lag>,
    /// `--no-prediction`: show the own blob only as the server reports it.
    pub no_prediction: bool,
    /// `--net-debug`: numbers about connection and prediction, on screen and in the log.
    pub net_debug: bool,
    /// `--autoplay`: generate input instead of reading the devices.
    pub autoplay: bool,
    /// `--couch=3`: this many people play here from the start: the first one with the keyboard,
    /// the others with pretended gamepads (1, 2, ...), for `--press` or `--autoplay`.
    pub couch: Option<usize>,
    /// Rules for offline games and for `--screen=setup`: `--mode=last|hill|potato|stock`,
    /// `--teams=2`, `--mutators=rush,giants`, `--bots=easy,expert`, `--points=`, `--fill=`,
    /// `--lives=`, `--hill=`, `--bomb=` (seconds), `--map=<slug>,...`, `--ff`.
    pub rules: Option<(RoomSettings, Vec<BotSpec>)>,
    /// `--spectate`: only look on.
    pub spectate: bool,
    /// `--lobby-tab=twists|maps|cards`, for `--screen=setup`.
    pub lobby_tab: Option<Tab>,
    /// `--unlock=<n>`: celebrate the nth goal, from 0.
    pub unlock: Option<usize>,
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
                // Its value is for `arena::demo`.
                "--fx-demo" => {
                    out.local = true;
                    true
                }
                "--tutorial" => {
                    out.tutorial = true;
                    true
                }
                "--practice" => {
                    out.practice = true;
                    true
                }
                "--autoplay" => {
                    out.autoplay = true;
                    true
                }
                "--relay-only" => {
                    out.relay_only = true;
                    true
                }
                "--no-prediction" => {
                    out.no_prediction = true;
                    true
                }
                "--net-debug" => {
                    out.net_debug = true;
                    true
                }
                "--spectate" => {
                    out.spectate = true;
                    true
                }
                "--host-online" => {
                    out.host_online = true;
                    true
                }
                "--join-code" => {
                    set(&mut out.join_code, value.as_deref().and_then(crate::net::online::code))
                }
                "--online" => set(&mut out.online, value.as_deref().and_then(View::pretend)),
                "--unlock" => set(&mut out.unlock, value.as_deref().and_then(|v| v.parse().ok())),
                "--lobby-tab" => set(&mut out.lobby_tab, value.as_deref().and_then(Tab::parse)),
                "--mode" | "--teams" | "--mutators" | "--bots" | "--points" | "--fill"
                | "--lives" | "--hill" | "--bomb" | "--map" | "--ff" => {
                    let new = || (RoomConfig::default().initial_settings(), vec![]);
                    let (settings, bots) = out.rules.get_or_insert_with(new);
                    set_by_name(settings, bots, &key[2..], value.as_deref().unwrap_or(""))
                }
                "--connect" => set(&mut out.connect, value),
                "--demo" => set(&mut out.demo, value.as_deref().and_then(Scenario::parse)),
                "--screen" => set(&mut out.screen, value.as_deref().and_then(Page::parse)),
                "--press" => match value.as_deref().and_then(Press::parse) {
                    Some(press) => {
                        out.press = press;
                        true
                    }
                    None => false,
                },
                "--couch" => {
                    let n = value.as_deref().and_then(|v| v.parse().ok());
                    set(&mut out.couch, n.filter(|n| (1..=crate::couch::SEATS).contains(n)))
                }
                "--lag" => set(&mut out.lag, value.as_deref().and_then(Lag::parse)),
                "--profile" => set(&mut out.profile, value),
                "--tab" => set(&mut out.tab, value.as_deref().and_then(|v| v.parse().ok())),
                "--proof" => {
                    set(&mut out.proof, value.filter(|v| proofs::SHEETS.contains(&v.as_str())))
                }
                "--brand" => set(&mut out.brand, value),
                "--editor-map" => set(&mut out.editor_map, value),
                "--maps-dir" => set(&mut out.maps_dir, value),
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

    /// Whether this run is scripted, in which case it must not depend on (or change) what the
    /// user configured.
    pub fn automated(&self) -> bool {
        self.shot.is_some() || self.demo.is_some() || self.autoplay || self.quit_after.is_some()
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
    use crate::controls::Source;
    use crate::input::Pressed;

    #[test]
    fn parses_and_reports() {
        let input = [
            "--connect=ws://a:1",
            "--lag=80,20",
            "--autoplay",
            "--shot-after=2.5",
            "--quit-after=x",
            "?",
            "--couch=3",
            "--couch=5",
            "--teams=3",
            "--mode=nonsense",
            "--ff",
        ];
        let (args, errors) = Args::parse(input.map(String::from));
        assert_eq!(args.connect.as_deref(), Some("ws://a:1"));
        assert!(args.autoplay && !args.local);
        assert_eq!(args.lag, Lag::parse("80,20"));
        assert_eq!((args.shot_after, args.quit_after), (Some(2.5), None));
        assert_eq!((errors.len(), args.couch), (4, Some(3)));
        let rules = args.rules.unwrap().0;
        assert_eq!((rules.teams, rules.friendly_fire), (3, true));
    }

    #[test]
    fn scripted_input() {
        let (args, errors) = Args::parse(["--press=2:click@10x20,1:+ui_left".to_string()]);
        assert!(errors.is_empty());
        let steps: Vec<_> = args.press.iter().map(|p| (p.at, p.down)).collect();
        assert_eq!(steps, vec![(1.0, true), (2.0, true), (2.1, false)]);
        assert!(Press::parse("soon:jump").is_none() && Press::parse("1:click@3").is_none());

        // Certain gamepads
        let steps = Press::parse("3:pad1:join,4:+pad2:stick@80x-60,5:pad2:leave,6:stick@0x100");
        let steps: Vec<_> =
            steps.unwrap().into_iter().filter(|p| p.down).map(|p| (p.at, p.pad, p.what)).collect();
        assert_eq!(steps[0], (3.0, Some(0), Pressed::Raw(Source::Button(0))));
        assert_eq!(steps[1], (4.0, Some(1), Pressed::Stick(2, 80, -60)));
        assert_eq!(steps[2], (5.0, Some(1), Pressed::Leave));
        assert_eq!(steps[3], (6.0, Some(0), Pressed::Stick(2, 0, 100)));
        let steps = Press::parse("1:pad1:game_fire,2:shot@/tmp/a.png").unwrap();
        assert_eq!(steps[0].what, Pressed::Action("game_fire".into()));
        assert_eq!(steps[2].what, Pressed::Shot("/tmp/a.png".into()));

        // For the editor
        let steps = Press::parse("1:drag@0x0>40x80@shift,+0.5:key@ctrl+z").unwrap();
        assert_eq!(steps[0].what, Pressed::Mouse(1, (0, 0), [true, false, false]));
        assert_eq!(steps[2].what, Pressed::Drag((20, 40), [true, false, false]));
        assert!(steps[5].what == Pressed::Mouse(1, (40, 80), [true, false, false]));
        assert!(!steps[5].down && steps[6].at > steps[5].at + 0.4);
        assert_eq!(steps[6].what, Pressed::Key('Z' as i32, [false, true, false]));
        assert!(Press::parse("1:drag@0x0").is_none() && Press::parse("1:key@hyper+z").is_none());
        assert!(Press::parse("1:pad0:a").is_none() && Press::parse("1:foo:a").is_none());
    }

    #[test]
    fn demo_and_screen() {
        let input = ["--demo=cardpick", "--screen=pause", "--demo=nonsense"];
        let (args, errors) = Args::parse(input.map(String::from));
        assert_eq!(args.demo, Some(Scenario::CardPick));
        assert_eq!(args.screen, Some(Page::Pause));
        assert_eq!(errors.len(), 1);
        assert!(args.automated());
    }
}
