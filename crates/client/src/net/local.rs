use super::{Backend, NetEvent};
use tumblefire_core::DT;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig};

/// After a long frame, slow down rather than simulate a burst.
const MAX_TICKS_PER_POLL: u32 = 8;

/// A room running inside the client, for offline play against bots. There is a snapshot of every
/// tick, and no delay.
pub struct Local {
    room: Room,
    me: PlayerId,
    /// Time not yet simulated.
    backlog: f64,
}

impl Local {
    pub fn new(hello: Hello, config: RoomConfig) -> Self {
        let mut room = Room::new(config);
        let me = room.join(&hello.name, hello.look).expect("a new room has space");
        Self { room, me, backlog: 0.0 }
    }

    /// The complete state of the room right now.
    pub fn welcome(&self) -> Welcome {
        self.room.welcome_for(self.me)
    }
}

impl Backend for Local {
    fn send(&mut self, msg: ClientMsg) {
        self.room.handle_msg(self.me, msg);
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        self.backlog = (self.backlog + dt).min((MAX_TICKS_PER_POLL as f32 * DT) as f64);
        let mut out = vec![];
        while self.backlog >= DT as f64 {
            self.backlog -= DT as f64;
            self.room.tick();
            out.extend(self.room.drain_outbox(self.me).into_iter().map(NetEvent::Message));
            let snapshot = self.room.snapshot_for(self.me);
            out.push(NetEvent::Message(ServerMsg::Snapshot(snapshot)));
        }
        out
    }

    /// Between the last two ticks, so that motion is smooth at any frame rate.
    fn now(&self) -> Option<f64> {
        Some(self.room.sim().tick() as f64 - 1.0 + self.backlog / DT as f64)
    }
}
