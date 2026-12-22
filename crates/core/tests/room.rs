use tumblefire_core::cards::{CARDS, CardId};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{JoinError, Room, RoomConfig};
use tumblefire_core::stats::Stats;
use tumblefire_core::ticks;

fn room(bot_fill: u8) -> Room {
    Room::new(RoomConfig { bot_fill, ..Default::default() })
}

fn run(room: &mut Room, ticks: u32) {
    for _ in 0..ticks {
        room.tick();
    }
}

fn state(room: &Room, id: PlayerId) -> PlayerState {
    room.snapshot_for(id).players.into_iter().find(|p| p.id == id).unwrap()
}

fn events(room: &mut Room, id: PlayerId) -> Vec<GameEvent> {
    room.drain_outbox(id)
        .into_iter()
        .filter_map(|m| if let ServerMsg::Events(b) = m { Some(b.events) } else { None })
        .flatten()
        .collect()
}

#[test]
fn drop_in_lands_moves_and_jumps() {
    let mut room = room(0);
    let id = room.join("A", PlayerLook::default()).unwrap();
    run(&mut room, 180);
    let start = state(&room, id);
    assert!(start.alive() && start.flags.contains(PlayerFlags::GROUNDED), "{start:?}");

    // Run towards the middle.
    let axis = if start.pos.get().x > 0.0 { -1.0 } else { 1.0 };
    let input = InputFrame::new(1, axis, vec2(0.0, 0.0), Buttons::empty());
    room.handle_msg(id, ClientMsg::Input(input));
    run(&mut room, 20);
    let moved = state(&room, id);
    assert!((moved.pos.get().x - start.pos.get().x) * axis > 1.0);
    assert_eq!(room.snapshot_for(id).ack_seq, 1);

    // A press and release between two ticks still counts.
    room.drain_outbox(id);
    let y = state(&room, id).pos.get().y;
    for (seq, buttons) in [(2, Buttons::JUMP), (3, Buttons::empty())] {
        let input = InputFrame::new(seq, 0.0, vec2(0.0, 0.0), buttons);
        room.handle_msg(id, ClientMsg::Input(input));
    }
    run(&mut room, 20);
    assert!(y - state(&room, id).pos.get().y > 1.5);
    assert!(events(&mut room, id).iter().any(|e| matches!(e, GameEvent::Jumped { .. })));
}

#[test]
fn newcomer_gets_welcome_first_and_others_get_joined() {
    let mut room = room(0);
    let a = room.join("A", PlayerLook::default()).unwrap();
    run(&mut room, 5);
    room.drain_outbox(a);
    let b = room.join("  B\n", PlayerLook::default()).unwrap();
    run(&mut room, 1);

    let to_b = room.drain_outbox(b);
    let ServerMsg::Welcome(w) = &to_b[0] else { panic!("{to_b:?}") };
    assert_eq!((w.you, w.roster.len()), (b, 2));
    assert_eq!(w.roster[1].name, "B");
    assert_ne!(w.roster[0].look.color, w.roster[1].look.color);
    assert!(!to_b[1..].iter().any(|m| matches!(m, ServerMsg::Welcome(_))));

    let to_a = events(&mut room, a);
    assert!(to_a.iter().any(|e| matches!(e, GameEvent::PlayerJoined(r) if r.id == b)));
    room.leave(b);
    run(&mut room, 1);
    assert!(events(&mut room, a).contains(&GameEvent::PlayerLeft { id: b }));
}

#[test]
fn bots_fill_and_yield_in_warmup() {
    // Nobody ticks, so the match never starts and bots leave at once.
    let mut room = room(4);
    let mut humans = vec![room.join("A", PlayerLook::default()).unwrap()];
    assert_eq!(room.roster().count(), 4);
    for i in 1..8 {
        humans.push(room.join(&i.to_string(), PlayerLook::default()).unwrap());
        assert_eq!(room.roster().count(), 4.max(i + 1));
    }
    assert_eq!(room.join("late", PlayerLook::default()), Err(JoinError::Full));
    for id in humans {
        room.leave(id);
    }
    // The last bots stay until it is clear that nobody will come back.
    run(&mut room, ticks(RoomConfig::default().timing.rejoin_grace));
    assert_eq!(room.roster().count(), 0);
}

#[test]
fn warmup_deaths_are_temporary() {
    let mut room = room(0);
    let a = room.join("A", PlayerLook::default()).unwrap();
    let mut seen = vec![];
    for seq in 1..1200 {
        // Into the pit.
        let axis = if state(&room, a).pos.get().x > 0.0 { 1.0 } else { -1.0 };
        let jump = if seq % 50 < 25 { Buttons::JUMP } else { Buttons::empty() };
        let frame = InputFrame::new(seq, axis, vec2(0.0, 0.0), jump);
        room.handle_msg(a, ClientMsg::Input(frame));
        room.tick();
        seen.extend(events(&mut room, a));
    }
    let count = |f: fn(&GameEvent) -> bool| seen.iter().filter(|e| f(e)).count();
    assert!(count(|e| matches!(e, GameEvent::Died { respawn_ticks: Some(_), .. })) > 0);
    assert!(count(|e| matches!(e, GameEvent::Spawned { kind: SpawnKind::Respawn, .. })) > 0);
}

#[test]
fn cards_change_the_blob() {
    let mut room = room(0);
    let a = room.join("A", PlayerLook::default()).unwrap();
    for card in CARDS {
        room.grant_card(a, card.id, false);
    }
    let owned: Vec<CardId> = CARDS.iter().map(|c| c.id).collect();
    let stats = Stats::from_cards(&owned);
    let s = state(&room, a);
    assert_eq!((s.max_hp, s.max_ammo), (stats.max_hp.ceil() as u16, stats.magazine));
    assert_eq!(room.roster().next().unwrap().cards, owned);
}

/// Sending more input than there are ticks does not make anybody faster, and letting go of a key
/// is not forgotten.
#[test]
fn flooding_with_input_gains_nothing() {
    let distance = |frames: u32| {
        let mut room = room(0);
        let id = room.join("A", PlayerLook::default()).unwrap();
        run(&mut room, 180);
        let from = state(&room, id).pos.get();
        let move_x = if from.x > 0.0 { -127 } else { 127 };
        let mut seq = 0;
        for _ in 0..20 {
            for _ in 0..frames {
                seq += 1;
                let input = InputFrame { seq, move_x, ..Default::default() };
                room.handle_msg(id, ClientMsg::Input(input));
            }
            room.tick();
        }
        let ran = state(&room, id).pos.get().distance(from);
        let stop = InputFrame { seq: seq + 1, ..Default::default() };
        room.handle_msg(id, ClientMsg::Input(stop));
        run(&mut room, 90);
        assert!(state(&room, id).vel.get().x.abs() < 0.5, "still running");
        ran
    };
    let (honest, greedy) = (distance(1), distance(5));
    assert!(honest > 0.5 && greedy < honest + 0.1, "{honest} {greedy}");
}
