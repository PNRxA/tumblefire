//! Round trips for the whole message set, plus the size budget.

use tumblefire_core::cards::CardId;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};

fn client_round_trip(msg: ClientMsg) {
    let bytes = encode(&msg);
    assert!(bytes.len() <= MAX_CLIENT_MSG_BYTES);
    assert_eq!(decode::<ClientMsg>(&bytes).unwrap(), msg);
}

fn server_round_trip(msg: ServerMsg) {
    assert_eq!(decode::<ServerMsg>(&encode(&msg)).unwrap(), msg);
}

fn hello(version: u16) -> ClientMsg {
    ClientMsg::Hello(Hello {
        version,
        name: "Zoë 🎈".into(),
        look: PlayerLook { color: 3, face: 1, hat: 255 },
        room: RoomSelector::Code("BCDF".into()),
        rejoin: Some(RejoinToken(u128::MAX)),
    })
}

#[test]
fn client_messages() {
    client_round_trip(hello(PROTOCOL_VERSION));
    let buttons = Buttons::FIRE | Buttons::JUMP;
    client_round_trip(ClientMsg::Input(InputFrame::new(70_000, -0.5, vec2(-3.0, 8.25), buttons)));
    client_round_trip(ClientMsg::PickCard { offer_id: 300, index: 2 });
    client_round_trip(ClientMsg::Emote(4));
    client_round_trip(ClientMsg::SetProfile { name: "x".into(), look: PlayerLook::default() });
    client_round_trip(ClientMsg::SetBotFill(6));
    client_round_trip(ClientMsg::Ping { time: u32::MAX });
    client_round_trip(ClientMsg::Leave);
    for room in [RoomSelector::Quick, RoomSelector::Create { private: true }] {
        let (name, look) = (String::new(), PlayerLook::default());
        let hello = Hello { version: 1, name, look, room, rejoin: None };
        client_round_trip(ClientMsg::Hello(hello));
    }
}

#[test]
fn server_messages() {
    let mut room = Room::new(RoomConfig::default());
    let id = room.join("Ada", PlayerLook::default()).unwrap();
    server_round_trip(ServerMsg::Welcome(Box::new(room.welcome_for(id))));
    server_round_trip(ServerMsg::Snapshot(room.snapshot_for(id)));
    server_round_trip(ServerMsg::Pong { time: 1, tick: 2 });
    server_round_trip(ServerMsg::Error { code: ErrorCode::RoomFull, message: "full".into() });
}

#[test]
fn events() {
    let pos = QVec::from(vec2(1.0, -2.0));
    let dir = QAngle::from(1.0);
    let phase = PhaseInfo { phase: Phase::RoundEnd, round: 3, ticks_left: Some(180) };
    let map = MapInstance { started: 99, def: tumblefire_core::maps::all().remove(0) };
    let barrel = PropDef::new(PropKind::ExplosiveBarrel, Shape::Ball { radius: 0.5 }, vec2(0., 0.));
    let entry = RosterEntry {
        id: 1,
        name: "Bo".into(),
        look: PlayerLook::default(),
        bot: true,
        score: 2,
        kills: 3,
        deaths: 4,
        cards: vec![CardId(1), CardId(1)],
    };
    let offer = CardOffer {
        offer_id: 9,
        cards: vec![CardId(1), CardId(2), CardId(3)],
        ticks_left: 900,
        catch_up: true,
        more: 1,
    };
    let standing = Standing { id: 1, score: 5, kills: 9, deaths: 2, damage: 70_000 };
    let events = vec![
        GameEvent::PlayerJoined(entry.clone()),
        GameEvent::PlayerLeft { id: 1 },
        GameEvent::RosterUpdated(entry),
        GameEvent::BotFillChanged(3),
        GameEvent::Emote { id: 1, emote: 2 },
        GameEvent::PhaseChanged(phase),
        GameEvent::MapChanged(Box::new(map)),
        GameEvent::RoundEnded { winner: None, scores: vec![(1, 2), (2, 0)] },
        GameEvent::PicksStarted { pickers: vec![1, 2] },
        GameEvent::CardOffered(offer),
        GameEvent::CardPicked { id: 1, card: CardId(2), auto: false },
        GameEvent::SuddenDeath,
        GameEvent::MatchEnded { standings: vec![standing] },
        GameEvent::MatchReset,
        GameEvent::Spawned { id: 1, pos, shield_ticks: 90, kind: SpawnKind::DropIn },
        GameEvent::Died {
            id: 1,
            killer: Some(2),
            cause: DamageKind::Lava,
            pos,
            dir,
            respawn_ticks: None,
        },
        GameEvent::ShotFired { id: 1, pos, dir, kind: BulletFlags::EXPLOSIVE, pellets: 5 },
        GameEvent::BulletHit {
            bullet: 500,
            pos,
            normal: dir,
            target: HitTarget::Prop(3),
            consumed: true,
        },
        GameEvent::Explosion { pos, radius: 2.5.into(), owner: None },
        GameEvent::PropSpawned { id: 40, def: barrel },
        GameEvent::BouncePadUsed { pad: 0, id: Some(1) },
        GameEvent::Teleported { id: None, portal: 1, end: 0 },
        GameEvent::Swapped { a: 1, from_a: pos, b: 2, from_b: pos },
    ];
    server_round_trip(ServerMsg::Events(EventBatch { tick: 1234, events }));
}

#[test]
fn garbage_is_an_error() {
    assert!(decode::<ClientMsg>(&[]).is_err());
    assert!(decode::<ClientMsg>(&[250, 1, 2, 3]).is_err());
    let mut trailing = encode(&ClientMsg::Leave);
    trailing.push(0);
    assert!(decode::<ClientMsg>(&trailing).is_err());
}

#[test]
fn version_is_readable_from_foreign_hello() {
    let mut bytes = encode(&hello(777));
    bytes.truncate(4); // the rest could be anything
    assert_eq!(peek_hello_version(&bytes), Some(777));
    assert_eq!(peek_hello_version(&encode(&ClientMsg::Leave)), None);
}

/// A crowded arena has to stay cheap: 8 players, 80 bullets, 40 props at 30 Hz.
#[test]
fn snapshot_size_budget() {
    let at = |i: usize| vec2(i as f32 * 0.37 - 15.0, 8.0 - i as f32 * 0.19);
    let snapshot = Snapshot {
        tick: 1_000_000,
        ack_seq: 1_000_000,
        phase: PhaseInfo { phase: Phase::Playing, round: 12, ticks_left: None },
        closing: 0.5.into(),
        players: (0..8)
            .map(|i| PlayerState {
                id: i as u8,
                flags: PlayerFlags::all(),
                pos: at(i).into(),
                vel: vec2(-9.0, 13.0).into(),
                rot: 3.0.into(),
                aim: 5.0.into(),
                radius: 0.5.into(),
                hp: 180,
                max_hp: 200,
                ammo: 6,
                max_ammo: 6,
                reload: 0.5.into(),
                pulse_cooldown: 0.5.into(),
                status: StatusFlags::LOW_GRAVITY,
            })
            .collect(),
        bullets: (0..80)
            .map(|i| BulletState {
                id: 20_000 + i as u16,
                owner: 7,
                kind: BulletFlags::SWELLING | BulletFlags::HEAVY,
                pos: at(i).into(),
                vel: vec2(-34.0, 30.0).into(),
                radius: 0.13.into(),
            })
            .collect(),
        props: (0..40)
            .map(|i| PropState { id: i as u16, pos: at(i).into(), rot: 6.0.into(), hp: 1.0.into() })
            .collect(),
        own: Some(OwnState {
            spin: -1200,
            fire_cooldown: 1000,
            airborne: 200,
            hazard: 200,
            slow_ticks: 200,
            slow: 0.5.into(),
            ..Default::default()
        }),
        gadgets: (0..12)
            .map(|i| GadgetState {
                id: 300 + i as u16,
                kind: GadgetKind::Molasses,
                owner: 7,
                pos: at(i).into(),
                radius: 2.0.into(),
                ticks: 600,
            })
            .collect(),
        crumbles: (0..6).map(|index| CrumbleState { index, gone: true, ticks: 200 }).collect(),
    };
    let size = encode(&ServerMsg::Snapshot(snapshot)).len();
    println!("worst-case snapshot: {size} bytes, {} kB/s", size * 30 / 1000);
    assert!(size < 2000, "{size} bytes");
}
