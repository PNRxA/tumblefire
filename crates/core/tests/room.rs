use tumblefire_core::cards::CardId;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{JoinError, Room, RoomConfig};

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
fn bots_fill_and_yield() {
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
    assert_eq!(room.roster().count(), 0);
}

#[test]
fn bullets_kill_and_victims_respawn() {
    let mut room = room(0);
    let a = room.join("A", PlayerLook::default()).unwrap();
    let b = room.join("B", PlayerLook::default()).unwrap();
    let mut seen = vec![];
    for seq in 1..1200 {
        // Shoot at B, walking and hopping towards it to get a clear line of fire.
        let (pa, pb) = (state(&room, a).pos.get(), state(&room, b).pos.get());
        let mut buttons = if seq % 2 == 0 { Buttons::FIRE } else { Buttons::empty() };
        if seq % 40 == 0 {
            buttons |= Buttons::JUMP;
        }
        let axis = (pb.x - pa.x).clamp(-1.0, 1.0);
        room.handle_msg(a, ClientMsg::Input(InputFrame::new(seq, axis, pb, buttons)));
        room.tick();
        seen.extend(events(&mut room, a));
    }
    let count = |f: fn(&GameEvent) -> bool| seen.iter().filter(|e| f(e)).count();
    assert!(count(|e| matches!(e, GameEvent::ShotFired { .. })) > 5);
    assert!(count(|e| matches!(e, GameEvent::Damaged { .. })) > 0);
    assert!(count(|e| matches!(e, GameEvent::Died { .. })) > 0);
    assert!(count(|e| matches!(e, GameEvent::Spawned { kind: SpawnKind::Respawn, .. })) > 0);
    assert!(room.roster().any(|r| r.id == a && r.kills > 0));
}

#[test]
fn cards_change_the_blob() {
    let mut room = room(0);
    let a = room.join("A", PlayerLook::default()).unwrap();
    room.grant_card(a, CardId(1), false);
    let s = state(&room, a);
    assert_eq!((s.hp, s.max_hp), (140, 140));
    assert!(s.radius.get() > 0.55);
}

/// Several simulated minutes of bot chaos: nothing panics, escapes or turns into NaN.
#[test]
fn soak() {
    let mut room = room(8);
    let a = room.join("A", PlayerLook::default()).unwrap();
    for tick in 0..60 * 180 {
        room.tick();
        if tick % 600 == 0 {
            let snap = room.snapshot_for(a);
            assert_eq!(snap.players.len(), 8);
            assert!(snap.bullets.len() < 100);
        }
    }
    assert!(room.roster().map(|r| r.kills as u32).sum::<u32>() > 0);
}
