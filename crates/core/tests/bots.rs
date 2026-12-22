//! The levels of the computer players mean something.

use std::collections::BTreeMap;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};
use tumblefire_core::ticks;

/// Rounds won by each level, one against one.
fn duel(a: BotLevel, b: BotLevel, mode: Mode, minutes: f32) -> (u32, u32) {
    let bots = vec![a.into(), b.into()];
    let config =
        RoomConfig { bots, bot_fill: 0, mode, attract: true, seed: 6, ..Default::default() };
    let mut room = Room::new(config);
    let level: BTreeMap<PlayerId, BotLevel> =
        room.roster().map(|r| (r.id, r.bot_level.unwrap())).collect();
    let mut wins = (0, 0);
    for _ in 0..ticks(minutes * 60.0) {
        room.tick();
        for event in room.last_events() {
            if let GameEvent::RoundEnded { winner: Some(id), .. } = event {
                if level[id] == a { wins.0 += 1 } else { wins.1 += 1 }
            }
        }
    }
    (wins.0, wins.1)
}

#[test]
fn levels_are_ordered() {
    for pair in BotLevel::ALL.windows(2) {
        let (worse, better) = duel(pair[0], pair[1], Mode::LastStanding, 20.0);
        println!("{:?} {worse} : {better} {:?}", pair[0], pair[1]);
        assert!(better > worse, "{pair:?}: {worse} to {better}");
    }
}

#[test]
fn experts_know_every_mode() {
    for mode in Mode::ALL {
        let (worse, better) = duel(BotLevel::Beginner, BotLevel::Expert, mode, 12.0);
        println!("{mode:?}: {worse} : {better}");
        assert!(better > worse, "{mode:?}: {worse} to {better}");
    }
}
