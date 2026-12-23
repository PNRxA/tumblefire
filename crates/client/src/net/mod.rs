//! Message sources. The rest of the client cannot tell them apart.

mod demo;
mod home;
mod laggy;
mod local;
pub mod online;
pub mod range;
mod remote;
mod stay;

pub use demo::{Demo, Scenario};
pub use laggy::{Lag, Laggy};
pub use local::{Local, LocalRoom};
pub use remote::{NONSENSE, Remote, RoomLister};

use tumblefire_core::protocol::{ClientMsg, ServerMsg};

#[expect(clippy::large_enum_variant, reason = "nearly all of them are snapshots")]
pub enum NetEvent {
    Message(ServerMsg),
    /// A round trip took this many milliseconds.
    Latency(f32),
    /// Nothing will arrive any more. The reason is fit for showing to the player.
    Closed(String),
}

/// A session that has already said `Hello`; the first message is `Welcome` or `Error`. Dropping
/// it leaves the room, without waiting.
pub trait Backend {
    fn send(&mut self, msg: ClientMsg);
    /// Call once per frame with the time since the last call.
    fn poll(&mut self, dt: f64) -> Vec<NetEvent>;
    /// For rooms that run in this process: the moment to show, in ticks. Its snapshots are there.
    fn now(&self) -> Option<f64> {
        None
    }
    /// Leaves, and waits (briefly) for the goodbye to get out. For when the process is ending.
    fn shut_down(&mut self) {}
}
