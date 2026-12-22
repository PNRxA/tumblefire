//! Headless clients that play properly, whole matches if you let them, picking cards as they go.
//!
//! cargo run -p tumblefire-server --example bot -- [ws://127.0.0.1:7777] [seconds] [clients] [CODE]

use std::time::Duration;
use tokio::time::{Instant, interval};
use tumblefire_core::bots::{Autopilot, BotLevel};
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let url = args.next().unwrap_or_else(|| "ws://127.0.0.1:7777".into());
    let seconds: u64 = args.next().map_or(Ok(5), |s| s.parse())?;
    let clients: usize = args.next().map_or(Ok(1), |s| s.parse())?;
    let room = args.next().map_or(RoomSelector::Quick, RoomSelector::Code);
    let play = |i| play(url.clone(), room.clone(), i, Duration::from_secs(seconds));
    let tasks: Vec<_> = (0..clients).map(|i| tokio::spawn(play(i))).collect();
    for task in tasks {
        task.await??;
    }
    Ok(())
}

async fn play(
    url: String,
    room: RoomSelector,
    index: usize,
    duration: Duration,
) -> anyhow::Result<()> {
    let name = format!("headless{index}");
    let mut client = HeadlessClient::join(&url, &name, room).await?;
    let you = client.welcome.you;
    println!("{name}: player {you} in room {}", client.welcome.room.code);
    let mut pilot = Autopilot::new(&client.welcome, BotLevel::Medium, rand::random());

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
            msg = client.recv() => {
                let msg = msg?;
                pilot.observe(&msg);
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

fn report(event: &GameEvent, pilot: &Autopilot) {
    let name = |id: PlayerId| {
        let entry = pilot.roster().find(|r| r.id == id);
        entry.map_or_else(|| id.to_string(), |r| r.name.clone())
    };
    match event {
        GameEvent::PhaseChanged(p) => println!("-- {:?} (round {})", p.phase, p.round),
        GameEvent::RoundEnded { winner, .. } => {
            println!("round goes to {}", winner.map_or("nobody".into(), name));
        }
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
