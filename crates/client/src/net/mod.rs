//! Message sources. The rest of the client cannot tell them apart.

mod local;
mod remote;

pub use local::Local;
pub use remote::Remote;

use tumblefire_core::protocol::{ClientMsg, ServerMsg};

pub enum NetEvent {
    Message(ServerMsg),
    /// Nothing will arrive any more.
    Closed(String),
}

/// A session that has already said `Hello`; the first message is `Welcome` or `Error`.
pub trait Backend {
    fn send(&mut self, msg: ClientMsg);
    /// Call once per frame with the time since the last call.
    fn poll(&mut self, dt: f64) -> Vec<NetEvent>;
}
