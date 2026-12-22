//! Headless clients that play properly, whole matches if you let them, picking cards as they go.
//!
//! cargo run -p tumblefire-server --example bot -- [ws://127.0.0.1:7777] [seconds] [clients] [CODE]
//!     [options]
//!
//! With options, in any order:
//!
//! * `create`, `private`: open a new room instead of quick play
//! * `level=expert`: how well the clients play
//! * `spectate=2`: the last 2 of them only watch
//! * `chat`: they say something now and then
//! * `vote`: every 20 s one of them calls a vote on another, and the rest vote at random
//! * `list`: print the public rooms and quit
//!
//! The first client, if it is the host, sets up the room:
//!
//! * `mode=last|hill|potato|stock`, `teams=2`, `points=3`, `mutators=<bits>`, `fill=4`, `ff`
//! * `bots=beginner,expert`: places these bots
//! * `map=<slug or TFM1-...>`: plays only that

use std::time::Duration;
use tokio::time::{Instant, interval};
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::maps;
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;

#[derive(Clone, Default)]
struct Options {
    create: Option<bool>,
    level: BotLevel,
    spectators: usize,
    chat: bool,
    vote: bool,
    changes: Vec<(String, String)>,
    bots: Vec<BotLevel>,
}

fn level(name: &str) -> anyhow::Result<BotLevel> {
    let mut all = BotLevel::ALL.into_iter();
    let found = all.find(|l| format!("{l:?}").eq_ignore_ascii_case(name));
    found.ok_or_else(|| anyhow::anyhow!("no such level: {name}"))
}

fn change(s: &mut RoomSettings, key: &str, value: &str) -> anyhow::Result<()> {
    match key {
        "mode" => {
            s.mode = match value {
                "last" => Mode::LastStanding,
                "hill" => Mode::KingOfTheHill,
                "potato" => Mode::HotPotato,
                "stock" => Mode::Stock,
                _ => anyhow::bail!("no such mode: {value}"),
            }
        }
        "teams" => s.teams = value.parse()?,
        "points" => s.points_to_win = value.parse()?,
        "mutators" => s.mutators = Mutators::from_bits_truncate(value.parse()?),
        "fill" => s.bot_fill = value.parse()?,
        "ff" => s.friendly_fire = true,
        "map" if value.starts_with("TFM1-") => {
            let map = maps::decode_share(value).map_err(|e| anyhow::anyhow!("{e}"))?;
            (s.maps, s.custom_maps) = (vec![], vec![map]);
        }
        "map" => s.maps = vec![value.into()],
        _ => anyhow::bail!("no such option: {key}"),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut options = Options::default();
    let mut plain = vec![];
    let mut list = false;
    for arg in std::env::args().skip(1) {
        let (key, value) = arg.split_once('=').unwrap_or((&arg, ""));
        match key {
            "create" => options.create = Some(false),
            "private" => options.create = Some(true),
            "level" => options.level = level(value)?,
            "spectate" => options.spectators = value.parse()?,
            "chat" => options.chat = true,
            "vote" => options.vote = true,
            "list" => list = true,
            "bots" => options.bots = value.split(',').map(level).collect::<Result<_, _>>()?,
            "ff" => options.changes.push((key.into(), value.into())),
            _ if arg.contains('=') => options.changes.push((key.into(), value.into())),
            _ => plain.push(arg),
        }
    }
    let mut args = plain.into_iter();
    let url = args.next().unwrap_or_else(|| "ws://127.0.0.1:7777".into());
    if list {
        for r in HeadlessClient::list(&url).await? {
            println!("{r:?}");
        }
        return Ok(());
    }
    let seconds: u64 = args.next().map_or(Ok(5), |s| s.parse())?;
    let clients: usize = args.next().map_or(Ok(1), |s| s.parse())?;
    let mut room = args.next().map_or(RoomSelector::Quick, RoomSelector::Code);
    let mut first = None;
    if let Some(private) = options.create {
        // The others follow the first one.
        let create = RoomSelector::Create { private };
        let client = HeadlessClient::join(&url, "headless0", create).await?;
        room = RoomSelector::Code(client.welcome.room.code.clone());
        first = Some(client);
    }
    let mut tasks = vec![];
    for i in 0..clients {
        let client = match first.take() {
            Some(client) => client,
            None => {
                let hello = Hello {
                    version: PROTOCOL_VERSION,
                    name: format!("headless{i}"),
                    look: PlayerLook::default(),
                    room: room.clone(),
                    rejoin: None,
                    spectate: i + options.spectators >= clients,
                };
                HeadlessClient::enter(&url, hello).await?
            }
        };
        tasks.push(tokio::spawn(play(client, i, Duration::from_secs(seconds), options.clone())));
    }
    for task in tasks {
        task.await??;
    }
    Ok(())
}

async fn play(
    mut client: HeadlessClient,
    index: usize,
    duration: Duration,
    options: Options,
) -> anyhow::Result<()> {
    let name = format!("headless{index}");
    let you = client.welcome.you;
    println!("{name}: player {you} in room {}", client.welcome.room.code);
    if index == 0 && client.welcome.host == Some(you) {
        let mut settings = client.welcome.settings.clone();
        for (key, value) in &options.changes {
            change(&mut settings, key, value)?;
        }
        client.send(&ClientMsg::SetSettings(settings)).await?;
        for &level in &options.bots {
            client.send(&ClientMsg::AddBot { level, team: None }).await?;
        }
    }
    let mut pilot = Autopilot::new(&client.welcome, options.level, rand::random());
    let mut talk = interval(Duration::from_secs(5));
    let mut second = 0u32;

    let mut clock = interval(Duration::from_secs(1) / 60);
    let end = Instant::now() + duration;
    let (mut snapshots, mut events) = (0u64, 0u64);
    while Instant::now() < end {
        tokio::select! {
            _ = clock.tick() => {
                for msg in pilot.act() {
                    client.send(&msg).await?;
                }
            }
            _ = talk.tick() => {
                second += 5;
                if options.chat {
                    let preset = rand::random_range(0..CHAT_PRESETS.len() as u8);
                    client.send(&ClientMsg::Chat(preset)).await?;
                }
                if options.vote && index == 0 && second.is_multiple_of(20) {
                    let other = pilot.roster().find(|r| !r.bot && r.id != you).map(|r| r.id);
                    if let Some(target) = other {
                        client.send(&ClientMsg::CallVote { target }).await?;
                    }
                }
            }
            msg = client.recv() => {
                let msg = msg?;
                pilot.observe(&msg);
                if options.vote && index > 0 && starts_vote(&msg) {
                    client.send(&ClientMsg::CastVote { yes: rand::random() }).await?;
                }
                match msg {
                    ServerMsg::Snapshot(_) => snapshots += 1,
                    ServerMsg::Events(batch) => {
                        events += batch.events.len() as u64;
                        // One of us does the talking.
                        if index == 0 {
                            batch.events.iter().for_each(|e| report(e, &pilot));
                        }
                    }
                    // The offer may have timed out just before the answer arrived.
                    ServerMsg::Error { code: ErrorCode::BadRequest, message } => {
                        println!("{name}: refused: {message}");
                    }
                    ServerMsg::Error { code: ErrorCode::Kicked, message } => {
                        println!("{name}: {message}");
                        return Ok(());
                    }
                    ServerMsg::Error { code, message } => anyhow::bail!("{code:?}: {message}"),
                    _ => {}
                }
            }
        }
    }
    client.send(&ClientMsg::Leave).await?;
    println!("{name}: {snapshots} snapshots, {events} events");
    anyhow::ensure!(snapshots >= duration.as_secs() * 25, "too few snapshots");
    Ok(())
}

fn starts_vote(msg: &ServerMsg) -> bool {
    let ServerMsg::Events(batch) = msg else { return false };
    batch.events.iter().any(|e| matches!(e, GameEvent::VoteStarted { .. }))
}

fn report(event: &GameEvent, pilot: &Autopilot) {
    let name = |id: PlayerId| {
        let entry = pilot.roster().find(|r| r.id == id);
        entry.map_or_else(|| id.to_string(), |r| r.name.clone())
    };
    match event {
        GameEvent::PhaseChanged(p) => println!("-- {:?} (round {})", p.phase, p.round),
        GameEvent::RoundEnded { winner, team, .. } => {
            let team = team.map(|t| format!("team {t}"));
            println!("round goes to {}", winner.map(name).or(team).unwrap_or("nobody".into()));
        }
        GameEvent::RoundSetup(s) => println!("{:?}, {} teams, {:?}", s.mode, s.teams, s.mutators),
        GameEvent::Chat { id, preset } => {
            println!("{}: {}", name(*id), CHAT_PRESETS[*preset as usize]);
        }
        GameEvent::VoteStarted { by, target, .. } => {
            println!("{} wants to remove {}", name(*by), name(*target));
        }
        GameEvent::VoteEnded { result, .. } => println!("vote: {result:?}"),
        GameEvent::MatchEnded { standings, .. } => {
            for s in standings {
                let (score, kills, deaths) = (s.score, s.kills, s.deaths);
                println!("{:>16} {score} rounds, {kills} kills, {deaths} deaths", name(s.id));
            }
        }
        GameEvent::PlayerJoined(r) => println!("{} joined", r.name),
        _ => {}
    }
}
