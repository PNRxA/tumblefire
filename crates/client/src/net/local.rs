use super::{Backend, NetEvent};
use tumblefire_core::DT;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};

/// How long the room waits for the next input before it goes on without, in ticks.
const PATIENCE: f64 = 2.5;
/// After a long frame, slow down rather than simulate a burst.
const MAX_TICKS_PER_POLL: f64 = 8.0;

/// A room running inside the client, for offline play against bots.
///
/// It advances whenever an input comes in, which happens once per tick, so that the input has an
/// effect at once. There is a snapshot of every tick, and no delay.
pub struct Local {
    room: Room,
    me: PlayerId,
    /// Ticks since the last one.
    since: f64,
    out: Vec<NetEvent>,
}

impl Local {
    pub fn new(hello: Hello, config: RoomConfig) -> Self {
        let mut room = Room::new(config);
        let me = room.join(&hello.name, hello.look).expect("a new room has space");
        Self { room, me, since: 0.0, out: vec![] }
    }

    /// The complete state of the room right now.
    pub fn welcome(&self) -> Welcome {
        self.room.welcome_for(self.me)
    }

    fn tick(&mut self) {
        self.since = (self.since - 1.0).max(0.0);
        self.room.tick();
        let reliable = self.room.drain_outbox(self.me);
        let snapshot = ServerMsg::Snapshot(self.room.snapshot_for(self.me));
        self.out.extend(reliable.into_iter().chain([snapshot]).map(NetEvent::Message));
    }
}

impl Backend for Local {
    fn send(&mut self, msg: ClientMsg) {
        let input = matches!(msg, ClientMsg::Input(_));
        self.room.handle_msg(self.me, msg);
        if input {
            self.tick();
        }
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        self.since = (self.since + dt / DT as f64).min(MAX_TICKS_PER_POLL);
        while self.since > PATIENCE {
            self.tick();
        }
        std::mem::take(&mut self.out)
    }

    /// Between the last two ticks, so that motion is smooth at any frame rate.
    fn now(&self) -> Option<f64> {
        Some(self.room.sim().tick() as f64 - 1.0 + self.since.min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::TICK_RATE;

    fn local() -> Local {
        let hello = Hello {
            version: PROTOCOL_VERSION,
            name: "Ada".into(),
            look: PlayerLook::default(),
            room: RoomSelector::Quick,
            rejoin: None,
            spectate: false,
        };
        Local::new(hello, RoomConfig::default())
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
}
