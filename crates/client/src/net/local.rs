use super::{Backend, NetEvent};
use std::cell::RefCell;
use std::rc::Rc;
use tumblefire_core::DT;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};

/// How long the room waits for the next input before it goes on without, in ticks.
const PATIENCE: f64 = 2.5;
/// After a long frame, slow down rather than simulate a burst.
const MAX_TICKS_PER_POLL: f64 = 8.0;

/// A room running inside the client, for offline play against bots and with others on the same
/// couch. It exists as long as somebody is in it.
///
/// It advances as soon as everybody's input for a tick is there, which happens once per tick, so
/// that the input has an effect at once. There is a snapshot of every tick, and no delay.
#[derive(Clone)]
pub struct LocalRoom(Rc<RefCell<House>>);

struct House {
    room: Room,
    guests: Vec<Guest>,
    /// Ticks since the last one.
    since: f64,
}

struct Guest {
    id: PlayerId,
    /// Has sent the input for the next tick.
    ready: bool,
    out: Vec<NetEvent>,
}

/// One player's place in a [`LocalRoom`].
pub struct Local {
    house: LocalRoom,
    me: PlayerId,
}

impl LocalRoom {
    pub fn new(config: RoomConfig) -> Self {
        let house = House { room: Room::new(config), guests: vec![], since: 0.0 };
        Self(Rc::new(RefCell::new(house)))
    }

    /// `None` if there is no space.
    pub fn join(&self, hello: Hello) -> Option<Local> {
        let mut house = self.0.borrow_mut();
        let me = house.room.join_as(&hello.name, hello.look, hello.rejoin).ok()?;
        house.guests.push(Guest { id: me, ready: false, out: vec![] });
        Some(Local { house: self.clone(), me })
    }
}

/// What can be told about a room whose time stands still.
pub struct Still {
    pub settings: RoomSettings,
    pub roster: Vec<RosterEntry>,
    /// What it did not like, by player.
    pub refusals: Vec<(PlayerId, String)>,
}

impl LocalRoom {
    /// Events come with the next tick. While the game is on hold there is none, but whoever
    /// changes the rules then wants to see what comes of it.
    pub fn look(&self) -> Option<Still> {
        let house = &mut *self.0.borrow_mut();
        let mut refusals = vec![];
        for guest in &mut house.guests {
            for msg in house.room.drain_outbox(guest.id) {
                match msg {
                    ServerMsg::Error { code: ErrorCode::BadRequest, message } => {
                        refusals.push((guest.id, message));
                    }
                    msg => guest.out.push(NetEvent::Message(msg)),
                }
            }
        }
        let now = house.room.welcome_for(house.guests.first()?.id);
        Some(Still { settings: *now.settings, roster: now.roster, refusals })
    }
}

impl House {
    fn tick(&mut self) {
        self.since = (self.since - 1.0).max(0.0);
        self.room.tick();
        for guest in &mut self.guests {
            guest.ready = false;
            let reliable = self.room.drain_outbox(guest.id);
            let snapshot = ServerMsg::Snapshot(self.room.snapshot_for(guest.id));
            guest.out.extend(reliable.into_iter().chain([snapshot]).map(NetEvent::Message));
        }
    }

    fn guest(&mut self, id: PlayerId) -> &mut Guest {
        self.guests.iter_mut().find(|g| g.id == id).expect("is here until dropped")
    }
}

impl Local {
    pub fn new(hello: Hello, config: RoomConfig) -> Self {
        LocalRoom::new(config).join(hello).expect("a new room has space")
    }

    /// The complete state of the room right now.
    pub fn welcome(&self) -> Welcome {
        self.house.0.borrow().room.welcome_for(self.me)
    }
}

impl Backend for Local {
    fn send(&mut self, msg: ClientMsg) {
        let house = &mut *self.house.0.borrow_mut();
        let input = matches!(msg, ClientMsg::Input(_));
        if input && house.guest(self.me).ready {
            // Somebody else has nothing to say (yet).
            house.tick();
        }
        house.room.handle_msg(self.me, msg);
        if input {
            house.guest(self.me).ready = true;
            if house.guests.iter().all(|g| g.ready) {
                house.tick();
            }
        }
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        let house = &mut *self.house.0.borrow_mut();
        // Time passes once, however many there are.
        if house.guests[0].id == self.me {
            house.since = (house.since + dt / DT as f64).min(MAX_TICKS_PER_POLL);
            while house.since > PATIENCE {
                house.tick();
            }
        }
        std::mem::take(&mut house.guest(self.me).out)
    }

    /// Between the last two ticks, so that motion is smooth at any frame rate.
    fn now(&self) -> Option<f64> {
        let house = self.house.0.borrow();
        Some(house.room.sim().tick() as f64 - 1.0 + house.since.min(1.0))
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        let house = &mut *self.house.0.borrow_mut();
        house.room.leave(self.me);
        house.guests.retain(|g| g.id != self.me);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::TICK_RATE;

    fn hello(name: &str) -> Hello {
        Hello {
            version: PROTOCOL_VERSION,
            name: name.into(),
            look: PlayerLook::default(),
            room: RoomSelector::Quick,
            rejoin: None,
            spectate: false,
        }
    }
    fn local() -> Local {
        Local::new(hello("Ada"), RoomConfig::default())
    }
    fn input(seq: u32) -> ClientMsg {
        ClientMsg::Input(InputFrame { seq, ..Default::default() })
    }

    #[test]
    fn keeps_time_with_and_without_input() {
        for fps in [30.0, 60.0, 144.0] {
            for playing in [true, false] {
                let mut local = local();
                let (mut physics, mut seq, mut last) = (0.0, 0, -1.0);
                for _ in 0..(fps * 4.0) as u32 {
                    physics += TICK_RATE as f64 / fps;
                    while physics >= 1.0 {
                        physics -= 1.0;
                        seq += 1;
                        if playing {
                            local.send(ClientMsg::Input(InputFrame { seq, ..Default::default() }));
                        }
                    }
                    local.poll(1.0 / fps);
                    let now = local.now().unwrap();
                    assert!(now >= last, "time runs backwards");
                    last = now;
                }
                assert!((last - 240.0).abs() < 4.0, "{last} at {fps} fps, playing: {playing}");
            }
        }
    }

    #[test]
    fn several_people_share_the_time() {
        let room = LocalRoom::new(RoomConfig::default());
        let mut a = room.join(hello("Ada")).unwrap();
        let mut b = room.join(hello("Bob")).unwrap();
        let ticks = |l: &Local| l.house.0.borrow().room.sim().tick();
        for seq in 1..=60 {
            // The tick waits for both, and then does not wait any more.
            a.send(input(seq));
            assert_eq!(ticks(&a), seq - 1);
            b.send(input(seq));
            assert_eq!(ticks(&a), seq);
            a.poll(DT as f64);
            b.poll(DT as f64);
        }
        assert_eq!(ticks(&a), 60);
        // One falls silent: the other one plays on.
        for seq in 61..=120 {
            a.send(input(seq));
            a.poll(DT as f64);
        }
        assert!(ticks(&a) >= 118);
        // And has the room for themselves in the end, whoever was there first.
        drop(a);
        for seq in 61..=120 {
            b.send(input(seq));
            b.poll(DT as f64);
        }
        assert!(ticks(&b) >= 176);
        assert_eq!(room.0.borrow().room.human_count(), 1);
    }

    #[test]
    fn changing_the_rules_while_time_stands_still() {
        let room = LocalRoom::new(RoomConfig { bot_fill: 0, ..Default::default() });
        let mut a = room.join(hello("Ada")).unwrap();
        a.send(input(1));
        let settings = RoomSettings { teams: 2, ..*a.welcome().settings };
        a.send(ClientMsg::SetSettings(Box::new(settings.clone())));
        a.send(ClientMsg::AddBot { level: BotLevel::Expert, team: None });
        a.send(ClientMsg::RemoveBot { id: a.me });
        let still = room.look().unwrap();
        assert_eq!(still.settings, settings);
        assert_eq!(still.roster.len(), 2);
        assert_eq!(still.refusals, vec![(a.me, "that is not a bot".to_string())]);
        assert!(room.look().unwrap().refusals.is_empty());
        // And later the news arrive in the usual way.
        a.poll(DT as f64);
        a.send(input(2));
        let news = a.poll(DT as f64);
        let told = news.iter().any(|e| match e {
            NetEvent::Message(ServerMsg::Events(b)) => {
                b.events.iter().any(|e| matches!(e, GameEvent::SettingsChanged(_)))
            }
            _ => false,
        });
        assert!(told);
    }

    #[test]
    fn a_full_room_and_coming_back() {
        let room = LocalRoom::new(RoomConfig { max_players: 2, ..Default::default() });
        let mut a = room.join(hello("Ada")).unwrap();
        let b = room.join(hello("Bob")).unwrap();
        assert!(room.join(hello("Eve")).is_none());
        let (id, token) = (b.me, b.welcome().rejoin);
        drop(b);
        a.send(input(1));
        let b = room.join(Hello { rejoin: Some(token), ..hello("Bob") }).unwrap();
        assert_eq!(b.me, id);
    }
}
