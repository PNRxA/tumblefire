//! Tumblefire core: everything about the game that is neither networking nor engine.
//!
//! * [`protocol`] - every message that crosses the client/server boundary, plus the codec.
//! * [`cards`] / [`maps`] - static content shared by client and server.
//! * [`stats`] - the per-player numbers that cards modify.
//! * [`sim`] - the rapier world: blobs, bullets, props. Knows nothing about matches or connections.
//! * [`room`] - membership, match flow and per-client message outboxes, on top of the sim.
//! * [`offers`] - which cards a player gets to choose from.
//! * [`bots`] - AI that turns the sim state into the same input frames humans send.
//!
//! Conventions: metres, seconds, radians; **y points down**; the arena is centred on the origin.

pub mod bots;
pub mod cards;
pub mod maps;
pub mod math;
pub mod offers;
pub mod protocol;
pub mod room;
pub mod sim;
pub mod stats;

pub use math::Vec2;

/// Fixed simulation rate.
pub const TICK_RATE: u32 = 60;
/// Seconds per simulation step.
pub const DT: f32 = 1.0 / TICK_RATE as f32;
/// Snapshots per second. Must divide [`TICK_RATE`].
pub const SNAPSHOT_RATE: u32 = 30;
/// Simulation steps between snapshots.
pub const TICKS_PER_SNAPSHOT: u32 = TICK_RATE / SNAPSHOT_RATE;
/// Hard cap on players (humans + bots) in one room.
pub const MAX_PLAYERS: usize = 8;

/// Converts seconds to whole simulation ticks.
pub const fn ticks(seconds: f32) -> u32 {
    (seconds * TICK_RATE as f32) as u32
}
