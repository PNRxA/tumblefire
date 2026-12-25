//! Servers with an entrance for guests, whoever may bring them.
//!
//! As in `e2e.rs`, the clock stands still while anybody has something to do.

mod common;

use common::*;
use std::net::IpAddr;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::time::sleep;
use tumblefire_core::protocol::*;
use tumblefire_core::room::Timing;
use tumblefire_server::headless::HeadlessClient;
use tumblefire_server::{Doorman, Entrance, ServerConfig, serve_on};

const ANA: &str = "2001:db8:1::1";
const BEN: &str = "2001:db8:2::1";
/// Ana, after entering the code again.
const ANA_ANEW: &str = "2001:db8:3::1";

async fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    (listener, url)
}

/// An entrance for one guest, who appears to come from this address.
async fn guest(address: &str) -> (Entrance, String) {
    let (listener, url) = listener().await;
    let ip: IpAddr = address.parse().unwrap();
    (Entrance::guests(listener, move |_| ip), url)
}

/// The URL for local people, and those of guests.
async fn start<const N: usize>(
    settings: ServerConfig,
    guests: [&str; N],
) -> (String, [String; N], Doorman) {
    let (own, url) = listener().await;
    let trust_proxy = settings.trust_proxy;
    let mut entrances = vec![Entrance { trust_proxy, ..Entrance::open(own) }];
    let mut urls = vec![];
    for address in guests {
        let (mut entrance, url) = guest(address).await;
        // By mistake.
        entrance.trust_proxy = trust_proxy;
        entrances.push(entrance);
        urls.push(url);
    }
    let doorman = Doorman::default();
    tokio::spawn(serve_on(entrances, settings, doorman.clone(), std::future::pending()));
    (url, urls.try_into().unwrap(), doorman)
}

fn house() -> ServerConfig {
    ServerConfig { bot_fill: 0, ..ServerConfig::for_house() }
}

async fn kick(host: &mut HeadlessClient, target: PlayerId) {
    host.send(&ClientMsg::Kick { target }).await.unwrap();
}

// ---------------------------------------------------------------- who is who

#[tokio::test(start_paused = true)]
async fn guests_have_no_say_in_who_they_are() {
    let settings = ServerConfig {
        trust_proxy: true,
        max_connections_per_address: 3,
        bot_fill: 0,
        ..Default::default()
    };
    // The last one is what no guest should ever be given.
    let (own, guests, _) = start(settings, [ANA, BEN, "127.0.0.1"]).await;
    let local = || hello("L", RoomSelector::Quick);
    let mut inside = vec![];
    for url in &guests {
        for claim in ["127.0.0.1", "10.0.0.1", "203.0.113.5"] {
            inside.push(forwarded(url, claim, local()).await.unwrap());
        }
        for claim in ["127.0.0.1", "::1", "203.0.113.6"] {
            let refused = why(forwarded(url, claim, local()).await);
            assert!(refused.contains("too many connections from your address"), "{refused}");
        }
    }
    // The very same words at the entrance where a proxy is believed.
    for _ in 0..5 {
        inside.push(forwarded(&own, "127.0.0.1", local()).await.unwrap());
    }
}

#[tokio::test(start_paused = true)]
async fn guests_cannot_guess_room_codes() {
    let settings = ServerConfig { trust_proxy: true, bot_fill: 0, ..Default::default() };
    let (own, [ana, ben], _) = start(settings, [ANA, BEN]).await;
    let host = HeadlessClient::join(&own, "Host", PRIVATE).await.unwrap();
    let code = RoomSelector::Code(host.welcome.room.code.clone());
    let mut guesses = tokio::task::JoinSet::new();
    for _ in 0..14 {
        let ana = ana.clone();
        let nowhere = hello("Ana", RoomSelector::Code("AAAA".into()));
        guesses.spawn(async move { why(forwarded(&ana, "127.0.0.1", nowhere).await) });
    }
    guesses.join_all().await;
    let refused = why(forwarded(&ana, "127.0.0.1", hello("Ana", code.clone())).await);
    assert!(refused.contains("too many wrong codes"), "{refused}");
    HeadlessClient::join(&ben, "Ben", code).await.unwrap();
}

/// Whoever enters the code again is somebody else, but gets no further with that.
#[tokio::test(start_paused = true)]
async fn guests_cannot_guess_room_codes_by_turns() {
    let settings = ServerConfig { bot_fill: 0, ..Default::default() };
    let turns: [String; 7] = std::array::from_fn(|i| format!("2001:db8:{}::1", i + 1));
    let (own, urls, _) = start(settings, turns.each_ref().map(String::as_str)).await;
    let host = HeadlessClient::join(&own, "Host", PRIVATE).await.unwrap();
    let code = RoomSelector::Code(host.welcome.room.code.clone());
    let nowhere = || hello("Ana", RoomSelector::Code("AAAA".into()));
    let mut guesses = tokio::task::JoinSet::new();
    for url in urls[..5].iter().flat_map(|url| [url; 12]).cloned() {
        guesses.spawn(async move { why(HeadlessClient::enter(url, nowhere()).await) });
    }
    for refused in guesses.join_all().await {
        assert!(refused.contains("no room with that code"), "{refused}");
    }
    // From now on, everybody has a single guess.
    let refused = why(HeadlessClient::enter(&urls[5], nowhere()).await);
    assert!(refused.contains("no room with that code"), "{refused}");
    let refused = why(HeadlessClient::join(&urls[5], "Ana", code.clone()).await);
    assert!(refused.contains("too many wrong codes"), "{refused}");
    // That is enough for those who know the code, wherever they come from.
    for url in [&urls[6], &urls[6], &own] {
        HeadlessClient::join(url, "Ben", code.clone()).await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn all_entrances_share_the_places() {
    let settings = ServerConfig { max_connections: 3, bot_fill: 0, ..Default::default() };
    let (own, [ana, ben], _) = start(settings, [ANA, BEN]).await;
    let a = join(&ana, "Ana").await;
    let (b, me) = (join(&ben, "Ben").await, join(&own, "Me").await);
    assert_eq!(a.welcome.room.code, b.welcome.room.code);
    assert_eq!(a.welcome.room.code, me.welcome.room.code);
    for url in [&own, &ana, &ben] {
        assert!(HeadlessClient::join(url, "Late", RoomSelector::Quick).await.is_err());
    }
}

// ---------------------------------------------------------------- one's own game

#[tokio::test(start_paused = true)]
async fn everybody_ends_up_in_the_house() {
    let (own, [ana, ben], _) = start(house(), [ANA, BEN]).await;
    // Not before the host is there.
    for room in [RoomSelector::Quick, PRIVATE, RoomSelector::Code("AAAA".into())] {
        let refused = why(HeadlessClient::join(&ana, "Early", room).await);
        assert!(refused.contains("Closed") && refused.contains("not ready yet"), "{refused}");
    }
    // Four at the host's computer, all at once.
    let public = RoomSelector::Create { private: false };
    let (one, two, three, four) = tokio::join!(
        HeadlessClient::join(&own, "H1", public.clone()),
        HeadlessClient::join(&own, "H2", public.clone()),
        HeadlessClient::join(&own, "H3", RoomSelector::Quick),
        HeadlessClient::join(&own, "H4", PRIVATE),
    );
    let mut hosts: Vec<_> = [one, two, three, four].into_iter().map(Result::unwrap).collect();
    let room = hosts[0].welcome.room.clone();
    assert!(room.private && room.founded_private);
    let wrong = RoomSelector::Code("AAAA".into());
    let mut guests = vec![];
    for (url, room) in [
        (&ana, RoomSelector::Quick),
        (&ana, public),
        (&ben, wrong),
        (&ben, RoomSelector::Code(room.code.to_lowercase())),
    ] {
        guests.push(HeadlessClient::join(url, "Guest", room).await.unwrap());
    }
    for c in hosts.iter().chain(&guests) {
        assert_eq!(c.welcome.room.code, room.code);
    }
    let refused = why(HeadlessClient::join(&ben, "Ninth", RoomSelector::Quick).await);
    assert!(refused.contains("RoomFull"), "{refused}");
    let watch = Hello { spectate: true, ..hello("Watcher", RoomSelector::Quick) };
    guests.push(HeadlessClient::enter(ben.as_str(), watch).await.unwrap());

    // It stays private, whatever the host's settings say. Everything else in them counts.
    let first = hosts.iter_mut().find(|h| h.welcome.host == Some(h.welcome.you)).unwrap();
    let mut settings = first.welcome.settings.clone();
    (settings.public, settings.lives) = (true, 5);
    first.send(&ClientMsg::SetSettings(settings)).await.unwrap();
    let taken =
        |e: &GameEvent| matches!(e, GameEvent::SettingsChanged(s) if s.lives == 5 && !s.public);
    wait_for_event(first, taken).await;
    assert_eq!(HeadlessClient::list(&ana).await.unwrap(), []);
}

#[tokio::test(start_paused = true)]
async fn guests_are_never_the_host_of_a_house() {
    let (own, [ana, ben], _) = start(house(), [ANA, BEN]).await;
    let host = join(&own, "Host").await;
    let mut guest = join(&ana, "Ana").await;
    let mut other = join(&ben, "Ben").await;
    let was = host.welcome.clone();
    assert_eq!(guest.welcome.host, Some(was.you));

    // The host's connection is gone for a moment.
    drop(host);
    wait_for_event(&mut guest, |e| *e == GameEvent::PlayerLeft { id: was.you }).await;
    let powerless = [
        ClientMsg::Kick { target: other.welcome.you },
        ClientMsg::SetBotFill(5),
        ClientMsg::SetSettings(guest.welcome.settings.clone()),
    ];
    for msg in powerless {
        guest.send(&msg).await.unwrap();
        let refused = wait_for_error(&mut guest, ErrorCode::BadRequest).await;
        assert!(refused.contains("only the host"), "{refused}");
    }
    let promoted = |m: &ServerMsg| match m {
        ServerMsg::Events(b) => b.events.iter().any(|e| matches!(e, GameEvent::HostChanged { .. })),
        _ => false,
    };
    assert!(!sync(&mut other, promoted).await);
    // Nobody new takes the host's place meanwhile, but those who were there can come back.
    let refused = why(HeadlessClient::join(&ana, "New", RoomSelector::Quick).await);
    assert!(refused.contains("not ready yet"), "{refused}");
    let other_was = other.welcome.clone();
    drop(other);
    let mut other = come_back(&ben, &other_was).await.unwrap();
    assert_eq!((other.welcome.you, other.welcome.host), (other_was.you, None));

    let mut host = come_back(&own, &was).await.unwrap();
    assert_eq!((host.welcome.you, host.welcome.host), (was.you, Some(was.you)));
    wait_for_event(&mut other, |e| *e == GameEvent::HostChanged { id: was.you }).await;

    // Also as somebody new, although the guests have been there for longer.
    host.send(&ClientMsg::Leave).await.unwrap();
    let mut host = join(&own, "Host").await;
    let id = host.welcome.you;
    assert_eq!(host.welcome.host, Some(id));
    wait_for_event(&mut guest, |e| *e == GameEvent::HostChanged { id }).await;
    assert!(!sync(&mut host, |m| matches!(m, ServerMsg::Error { .. })).await);
}

/// Nobody can use the token of the host's own place to become one of them from elsewhere.
#[tokio::test(start_paused = true)]
async fn being_at_home_is_not_a_matter_of_tokens() {
    let (own, [ana], _) = start(house(), [ANA]).await;
    let first = join(&own, "First").await;
    let second = join(&own, "Second").await;
    let was = second.welcome.clone();
    drop(second);
    let guest = come_back(&ana, &was).await.unwrap();
    assert_eq!(guest.welcome.you, was.you);
    drop(first);
    let again = come_back(&ana, &guest.welcome).await.unwrap();
    // The first may still count as connected, but never the guest.
    assert_ne!(again.welcome.host, Some(again.welcome.you));
}

#[tokio::test(start_paused = true)]
async fn removing_somebody_closes_the_door() {
    let (own, [ana, ben, ana_anew], doorman) = start(house(), [ANA, BEN, ANA_ANEW]).await;
    let mut host = join(&own, "Host").await;
    let mate = join(&own, "Mate").await;
    let mut pest = join(&ana, "Pest").await;
    let sister = join(&ana, "Sister").await;
    let ben_was = join(&ben, "Ben").await.welcome.clone();

    // Not those at the host's own computer.
    kick(&mut host, mate.welcome.you).await;
    let refused = wait_for_error(&mut host, ErrorCode::BadRequest).await;
    assert!(refused.contains("own computer"), "{refused}");
    assert!(doorman.is_open());

    kick(&mut host, pest.welcome.you).await;
    let told = wait_for_error(&mut pest, ErrorCode::Kicked).await;
    assert!(told.contains("the host has removed you"), "{told}");
    assert!(!doorman.is_open());
    // Whoever they say they are, the pest does not come back.
    assert!(why(come_back(&ana, &pest.welcome).await).contains("Kicked"));
    for url in [&ana, &ana_anew, &ben] {
        assert!(HeadlessClient::join(url, "New", RoomSelector::Quick).await.is_err());
    }
    let refused = why(come_back(&ana_anew, &pest.welcome).await);
    assert!(refused.contains("nobody new can join"), "{refused}");
    // The others do, and so does anybody at the host's computer.
    let sister_was = sister.welcome.clone();
    drop(sister);
    for (url, was) in [(&ana, &sister_was), (&ben, &ben_was)] {
        assert_eq!(come_back(url, was).await.unwrap().welcome.you, was.you);
    }
    join(&own, "Another").await;

    // The host opens the door again. That lets in the pest as well, if they take the trouble to
    // come with another address.
    doorman.set_open(true);
    let refused = why(HeadlessClient::join(&ana, "Pest", RoomSelector::Quick).await);
    assert!(refused.contains("at your address"), "{refused}");
    join(&ana_anew, "New").await;
}

/// So that the host can cut off all others, such as a second connection of whoever was removed.
#[tokio::test(start_paused = true)]
async fn the_doorman_knows_which_guests_are_left() {
    let (own, [ana, ben, cat], doorman) = start(house(), [ANA, BEN, ANA_ANEW]).await;
    let networks = |all: &[&str]| all.iter().map(|a| a.parse().unwrap()).collect::<Vec<IpAddr>>();
    const ANAS: &str = "2001:db8:1::";
    const BENS: &str = "2001:db8:2::";
    const CATS: &str = "2001:db8:3::";
    let mut host = join(&own, "Host").await;
    let mate = join(&own, "Mate").await;
    let mut pest = join(&ana, "Pest").await;
    let mut sister = join(&ana, "Sister").await;
    let ben_was = join(&ben, "Ben").await.welcome.clone();
    wait_for_event(&mut host, |e| *e == GameEvent::PlayerLeft { id: ben_was.you }).await;
    let watch = Hello { spectate: true, ..hello("Cat", RoomSelector::Quick) };
    let mut watcher = HeadlessClient::enter(cat.as_str(), watch).await.unwrap();

    // Neither when somebody leaves, nor when the host closes the door, nor when nobody is removed.
    doorman.set_open(false);
    kick(&mut host, mate.welcome.you).await;
    wait_for_error(&mut host, ErrorCode::BadRequest).await;
    assert!(!doorman.take_removal());
    doorman.set_open(true);
    assert_eq!(doorman.guests(), networks(&[ANAS, BENS, CATS]));

    // The rest of the couch, whoever is away for a moment, and those who watch. Not the host.
    kick(&mut host, pest.welcome.you).await;
    wait_for_error(&mut pest, ErrorCode::Kicked).await;
    assert!(!doorman.is_open());
    assert_eq!(doorman.guests(), networks(&[ANAS, BENS, CATS]));
    assert!(doorman.take_removal() && !doorman.take_removal());

    // Also if the door was closed already.
    kick(&mut host, sister.welcome.you).await;
    wait_for_error(&mut sister, ErrorCode::Kicked).await;
    assert_eq!(doorman.guests(), networks(&[BENS, CATS]));
    assert!(doorman.take_removal());

    // Whoever comes back from elsewhere is there from then on.
    let back = come_back(&ana, &ben_was).await.unwrap();
    sync(&mut host, |_| false).await;
    assert_eq!(doorman.guests(), networks(&[ANAS, CATS]));
    drop(back);

    // Until it is too late to come back.
    for _ in 0..100 {
        sleep(Duration::from_secs(1)).await;
        sync(&mut host, |_| false).await;
        sync(&mut watcher, |_| false).await;
    }
    assert_eq!(doorman.guests(), networks(&[CATS]));
    kick(&mut host, watcher.welcome.you).await;
    wait_for_error(&mut watcher, ErrorCode::Kicked).await;
    assert_eq!(doorman.guests(), networks(&[]));
    assert!(doorman.take_removal());
}

/// Those who hang about with a code that is no longer the right one.
#[tokio::test(start_paused = true)]
async fn strangers_can_only_come_back() {
    let (own, [ana, ben], doorman) = start(house(), [ANA, BEN]).await;
    let _host = join(&own, "Host").await;
    let was = join(&ana, "Ana").await.welcome.clone();
    doorman.set_strangers([ANA.parse().unwrap()]);
    assert!(doorman.is_open());
    let refused = why(HeadlessClient::join(&ana, "New", RoomSelector::Quick).await);
    assert!(refused.contains("Closed") && refused.contains("nobody new"), "{refused}");
    assert_eq!(come_back(&ana, &was).await.unwrap().welcome.you, was.you);
    join(&ben, "Ben").await;
    doorman.set_strangers([]);
    join(&ana, "New").await;
}

/// Being away when the host decides is no way to escape.
#[tokio::test(start_paused = true)]
async fn whoever_is_away_can_be_removed() {
    let (own, [ana, ana_anew], doorman) = start(house(), [ANA, ANA_ANEW]).await;
    let mut host = join(&own, "Host").await;
    let mate = join(&own, "Mate").await.welcome.clone();
    let pest = join(&ana, "Pest").await.welcome.clone();
    for id in [mate.you, pest.you] {
        wait_for_event(&mut host, |e| *e == GameEvent::PlayerLeft { id }).await;
    }
    // Not those from the host's own computer, though.
    kick(&mut host, mate.you).await;
    let refused = wait_for_error(&mut host, ErrorCode::BadRequest).await;
    assert!(refused.contains("own computer"), "{refused}");
    assert_eq!(come_back(&own, &mate).await.unwrap().welcome.you, mate.you);

    kick(&mut host, pest.you).await;
    assert!(!sync(&mut host, |m| matches!(m, ServerMsg::Error { .. })).await);
    assert!(doorman.take_removal() && !doorman.is_open());
    assert_eq!(doorman.guests(), Vec::<IpAddr>::new());
    for url in [&ana, &ana_anew] {
        assert!(why(come_back(url, &pest).await).contains("nobody new can join") || url == &ana);
        assert!(HeadlessClient::join(url, "New", RoomSelector::Quick).await.is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn the_host_can_close_the_door() {
    for settings in [house(), ServerConfig { bot_fill: 0, ..Default::default() }] {
        let (own, [ana, ben], doorman) = start(settings, [ANA, BEN]).await;
        let host = join(&own, "Host").await;
        let was = join(&ana, "Ana").await.welcome.clone();
        doorman.set_open(false);
        let code = RoomSelector::Code(host.welcome.room.code.clone());
        for room in [RoomSelector::Quick, PRIVATE, code.clone()] {
            // With a token that nobody knows, too.
            for rejoin in [None, Some(RejoinToken(7))] {
                let new = Hello { rejoin, ..hello("Ben", room.clone()) };
                let refused = why(HeadlessClient::enter(ben.as_str(), new).await);
                assert!(refused.contains("Closed") && refused.contains("nobody new"), "{refused}");
            }
        }
        assert_eq!(come_back(&ana, &was).await.unwrap().welcome.you, was.you);
        join(&own, "Mate").await;
        doorman.set_open(true);
        HeadlessClient::join(&ben, "Ben", code).await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn the_host_may_watch_alone() {
    let (own, [ana], _) = start(house(), [ANA]).await;
    let watch = Hello { spectate: true, ..hello("Host", RoomSelector::Quick) };
    let mut host = HeadlessClient::enter(own.as_str(), watch).await.unwrap();
    for _ in 0..30 {
        sleep(Duration::from_secs(1)).await;
        sync(&mut host, |_| false).await;
    }
    assert_eq!(join(&ana, "Ana").await.welcome.room.code, host.welcome.room.code);
}

// ---------------------------------------------------------------- removed by vote

/// Of those who come with a code, nobody can tell who is new.
#[tokio::test(start_paused = true)]
async fn guests_who_were_voted_out_cannot_come_back_as_somebody_new() {
    let timing = Timing { ban: 30.0, ..Default::default() };
    let settings = ServerConfig { bot_fill: 0, timing, ..Default::default() };
    let (own, [ana, ana_anew], doorman) = start(settings, [ANA, ANA_ANEW]).await;
    let mut one = join(&own, "One").await;
    let mut two = join(&own, "Two").await;
    let mut pest = join(&ana, "Pest").await;
    let room = one.welcome.room.code.clone();
    assert_eq!(pest.welcome.room.code, room);
    one.send(&ClientMsg::CallVote { target: pest.welcome.you }).await.unwrap();
    wait_for_event(&mut two, |e| matches!(e, GameEvent::VoteStarted { .. })).await;
    two.send(&ClientMsg::CastVote { yes: true }).await.unwrap();
    wait_for_error(&mut pest, ErrorCode::Kicked).await;

    // Another room is fine, and the server stays open.
    assert!(doorman.is_open());
    assert!(!doorman.take_removal());
    let code = RoomSelector::Code(room.clone());
    let refused = why(HeadlessClient::join(&ana_anew, "New", code.clone()).await);
    assert!(refused.contains("Kicked") && refused.contains("with a code"), "{refused}");
    assert_ne!(join(&ana_anew, "New").await.welcome.room.code, room);
    // Nobody else is affected.
    HeadlessClient::join(&own, "Three", code.clone()).await.unwrap();

    for _ in 0..30 {
        sleep(Duration::from_secs(1)).await;
        sync(&mut one, |_| false).await;
        sync(&mut two, |_| false).await;
    }
    HeadlessClient::join(&ana_anew, "New", code).await.unwrap();
}

/// Nor do they escape by leaving before the vote is over.
#[tokio::test(start_paused = true)]
async fn leaving_early_does_not_help() {
    const HOME: &str = "203.0.113.5";
    let settings = ServerConfig { trust_proxy: true, bot_fill: 0, ..Default::default() };
    let (own, [], _) = start(settings, []).await;
    let mut one = join(&own, "One").await;
    let mut two = join(&own, "Two").await;
    let mut three = join(&own, "Three").await;
    let room = RoomSelector::Code(one.welcome.room.code.clone());
    let new = || hello("New", room.clone());
    let mate = forwarded(&own, HOME, new()).await.unwrap();
    let pest = forwarded(&own, HOME, new()).await.unwrap();
    let target = pest.welcome.you;
    one.send(&ClientMsg::CallVote { target }).await.unwrap();
    wait_for_event(&mut two, |e| matches!(e, GameEvent::VoteStarted { .. })).await;
    drop(pest);
    wait_for_event(&mut two, |e| *e == GameEvent::PlayerLeft { id: target }).await;
    // Not while the others vote...
    let refused = why(forwarded(&own, HOME, new()).await);
    assert!(refused.contains("at your address"), "{refused}");
    two.send(&ClientMsg::CastVote { yes: true }).await.unwrap();
    three.send(&ClientMsg::CastVote { yes: true }).await.unwrap();
    let passed = |e: &GameEvent| matches!(e, GameEvent::VoteEnded { result: VoteResult::Passed, target: t } if *t == target);
    wait_for_event(&mut one, passed).await;
    // ... and not afterwards.
    let refused = why(forwarded(&own, HOME, new()).await);
    assert!(refused.contains("Kicked") && refused.contains("at your address"), "{refused}");
    // Others at the same address keep their places, and others elsewhere can come.
    let again = Hello { rejoin: Some(mate.welcome.rejoin), ..new() };
    assert_eq!(forwarded(&own, HOME, again).await.unwrap().welcome.you, mate.welcome.you);
    forwarded(&own, "203.0.113.6", new()).await.unwrap();
}
