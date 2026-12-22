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
        look: PlayerLook { color: 3, face: 1, hat: 255, pose: 255, ..Default::default() },
        room: RoomSelector::Code("BCDF".into()),
        rejoin: Some(RejoinToken(u128::MAX)),
        spectate: true,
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
    client_round_trip(ClientMsg::ListRooms { version: 9 });
    client_round_trip(ClientMsg::AddBot { level: BotLevel::Beginner, team: Some(3) });
    client_round_trip(ClientMsg::SetBot { id: 9, level: BotLevel::Hard, team: None });
    client_round_trip(ClientMsg::CastVote { yes: true });
    // The largest settings there can be fit into the limit for them.
    let mut maps = tumblefire_core::maps::all();
    let slugs = maps.iter().map(|m| tumblefire_core::maps::slug(&m.name)).collect();
    maps.sort_by_key(|m| std::cmp::Reverse(encode(m).len()));
    let mut settings = RoomConfig::default().initial_settings();
    settings.maps = slugs;
    settings.banned_cards = tumblefire_core::cards::CARDS.iter().map(|c| c.id).collect();
    let bare = encode(&ClientMsg::SetSettings(Box::new(settings.clone()))).len();
    let custom = tumblefire_core::maps::limits::ENCODED_BYTES * MAX_CUSTOM_MAPS;
    assert!(bare + custom < MAX_SETTINGS_BYTES, "{bare}");
    settings.custom_maps = maps.into_iter().take(MAX_CUSTOM_MAPS).collect();
    let msg = ClientMsg::SetSettings(Box::new(settings));
    assert_eq!(decode::<ClientMsg>(&encode(&msg)).unwrap(), msg);
    for room in [RoomSelector::Quick, RoomSelector::Create { private: true }] {
        let (name, look) = (String::new(), PlayerLook::default());
        let hello = Hello { version: 1, name, look, room, rejoin: None, spectate: false };
        client_round_trip(ClientMsg::Hello(hello));
    }
}

#[test]
fn server_messages() {
    let mut room = Room::new(RoomConfig::default());
    let id = room.join("Ada", PlayerLook::default()).unwrap();
    server_round_trip(ServerMsg::Welcome(Box::new(room.welcome_for(id))));
    server_round_trip(ServerMsg::Snapshot(room.snapshot_for(id)));
    server_round_trip(ServerMsg::RoomList(vec![room.summary(); MAX_LISTED_ROOMS]));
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
        bot: true,
        score: 2,
        kills: 3,
        deaths: 4,
        cards: vec![CardId(1), CardId(1)],
        team: Some(1),
        bot_level: Some(BotLevel::Expert),
        placed: true,
        ..RosterEntry::new(1, "Bo".into(), PlayerLook::default())
    };
    let offer = CardOffer {
        offer_id: 9,
        cards: vec![CardId(1), CardId(2), CardId(3)],
        ticks_left: 900,
        catch_up: true,
        more: 1,
    };
    let standing = Standing { id: 1, score: 5, kills: 9, deaths: 2, damage: 70_000 };
    let room = Room::new(RoomConfig { teams: 2, ..Default::default() });
    let hill = HillZone { pos: vec2(1.0, 2.0), half: vec2(2.0, 1.0) };
    let mutators = Mutators::RUSH | Mutators::BIG_SHOVES;
    let setup = RoundSetup { hill: Some(hill), mutators, ..Default::default() };
    let events = vec![
        GameEvent::PlayerJoined(entry.clone()),
        GameEvent::PlayerLeft { id: 1 },
        GameEvent::RosterUpdated(entry),
        GameEvent::BotFillChanged(3),
        GameEvent::Emote { id: 1, emote: 2 },
        GameEvent::PhaseChanged(phase),
        GameEvent::MapChanged(Box::new(map)),
        GameEvent::RoundEnded {
            winner: None,
            scores: vec![(1, 2), (2, 0)],
            team: Some(0),
            team_scores: vec![2, 0],
        },
        GameEvent::PicksStarted { pickers: vec![1, 2] },
        GameEvent::CardOffered(offer),
        GameEvent::CardPicked { id: 1, card: CardId(2), auto: false },
        GameEvent::SuddenDeath,
        GameEvent::MatchEnded {
            standings: vec![standing],
            teams: vec![TeamStanding { team: 1, score: 5, kills: 9, damage: 70_000 }],
            cut_short: false,
        },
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
        GameEvent::SettingsChanged(Box::new(room.settings().clone())),
        GameEvent::RoundSetup(Box::new(setup)),
        GameEvent::CardsDealt { reason: DealReason::Musical, gained: vec![(1, CardId(2))] },
        GameEvent::HillTaken { by: Some(Side::Player(1)), contested: false },
        GameEvent::BombPassed { from: Some(1), to: 2, fuse: 600 },
        GameEvent::BombGone { id: 2, exploded: true },
        GameEvent::Chat { id: 1, preset: 3 },
        GameEvent::VoteStarted { by: 1, target: 2, ticks_left: 1800 },
        GameEvent::VoteProgress { yes: 1, no: 0, needed: 2 },
        GameEvent::HostChanged { id: 4 },
        GameEvent::VoteEnded { target: 2, result: VoteResult::TimedOut },
        GameEvent::Teleported { id: None, portal: 1, end: 0 },
        GameEvent::Swapped { a: 1, from_a: pos, b: 2, from_b: pos },
        GameEvent::CannonFired { cannon: 1, id: Some(2) },
        GameEvent::PlateSwitched { plate: 1, down: true },
        GameEvent::BrickBroken { index: 300, by: None },
        GameEvent::BrickBack { index: 300 },
        GameEvent::Arced { from: pos, to: pos },
        GameEvent::Slipped { id: 1, pos },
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

/// A crowded arena has to stay cheap: 8 players, 80 bullets, 40 props at 30 Hz, and on top of that
/// all that can be broken or pressed on any of the maps. (Those with fewer props of their own cannot
/// get to 40, as only 24 may come along.) Nothing breaks beyond this, it only costs
/// more; the server hangs up on people who are a hundred times as far behind.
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
        objective: Objective::Lives((0..8).map(|i| (i, 3)).collect()),
        gadgets: (0..10)
            .map(|i| GadgetState {
                id: 300 + i as u16,
                kind: GadgetKind::Molasses,
                owner: 7,
                pos: at(i).into(),
                radius: 2.0.into(),
                ticks: 600,
            })
            .collect(),
        crumbles: vec![],
        plates: vec![],
        bricks: vec![],
    };
    for map in tumblefire_core::maps::all() {
        let mut snapshot = snapshot.clone();
        snapshot.props.truncate(map.props.len() + 24);
        let pieces = || map.statics.iter().zip(0..);
        let crumbles = pieces().filter(|(s, _)| s.crumble.is_some());
        snapshot.crumbles =
            crumbles.map(|(_, index)| CrumbleState { index, gone: true, ticks: 200 }).collect();
        // Only what is gone has time left.
        let brick = |index: u16| {
            let gone = index.is_multiple_of(3);
            BrickState { index, hp: if gone { 0.0 } else { 0.5 }.into(), ticks: gone as u16 * 500 }
        };
        let bricks = pieces().filter(|(s, _)| s.brick.is_some());
        snapshot.bricks = bricks.map(|(_, index)| brick(index)).collect();
        let plates = 0..map.plates.len() as u8;
        snapshot.plates = plates.map(|index| PlateState { index, down: 90, open: 60 }).collect();
        let size = encode(&ServerMsg::Snapshot(snapshot)).len();
        println!("{}: {size} bytes, {} kB/s", map.name, size * 30 / 1000);
        assert!(size < 2000, "{}: {size} bytes", map.name);
    }
}
