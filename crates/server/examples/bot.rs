//! Joins a running server, plays randomly for a while and checks that the server keeps talking.
//!
//! cargo run -p tumblefire-server --example bot -- [ws://127.0.0.1:7777] [seconds] [clients]

use std::time::Duration;
use tokio::time::{Instant, interval};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_server::headless::HeadlessClient;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let url = args.next().unwrap_or_else(|| "ws://127.0.0.1:7777".into());
    let seconds: u64 = args.next().map_or(Ok(5), |s| s.parse())?;
    let clients: usize = args.next().map_or(Ok(1), |s| s.parse())?;
    let tasks: Vec<_> = (0..clients)
        .map(|i| tokio::spawn(play(url.clone(), i, Duration::from_secs(seconds))))
        .collect();
    for task in tasks {
        task.await??;
    }
    Ok(())
}

async fn play(url: String, index: usize, duration: Duration) -> anyhow::Result<()> {
    let name = format!("headless{index}");
    let mut client = HeadlessClient::join(&url, &name, RoomSelector::Quick).await?;
    println!("{name}: player {} in room {}", client.welcome.you, client.welcome.room.code);

    let mut clock = interval(Duration::from_secs(1) / 60);
    let end = Instant::now() + duration;
    let (mut seq, mut snapshots, mut events) = (0, 0u64, 0u64);
    while Instant::now() < end {
        tokio::select! {
            _ = clock.tick() => {
                seq += 1;
                let mut buttons = Buttons::empty();
                buttons.set(Buttons::FIRE, rand::random_bool(0.1));
                buttons.set(Buttons::JUMP, rand::random_bool(0.03));
                buttons.set(Buttons::PULSE, rand::random_bool(0.01));
                let axis = (seq as f32 * 0.02).sin();
                let aim = vec2(rand::random_range(-16.0..16.0), rand::random_range(-9.0..9.0));
                let input = InputFrame::new(seq, axis, aim, buttons);
                client.send(&ClientMsg::Input(input)).await?;
            }
            msg = client.recv() => match msg? {
                ServerMsg::Snapshot(_) => snapshots += 1,
                ServerMsg::Events(batch) => events += batch.events.len() as u64,
                ServerMsg::Error { code, message } => anyhow::bail!("{code:?}: {message}"),
                _ => {}
            }
        }
    }
    client.send(&ClientMsg::Leave).await?;
    println!("{name}: {snapshots} snapshots, {events} events");
    anyhow::ensure!(snapshots >= duration.as_secs() * 25, "too few snapshots");
    Ok(())
}
