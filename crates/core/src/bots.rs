//! Bot players. A bot sees the sim and answers with the same [`InputFrame`] a human would send.
//!
//! This is a stand-in that keeps the arena busy: it wanders, hops and shoots at the nearest blob.

use crate::math::vec2;
use crate::protocol::*;
use crate::sim::Sim;
use rand::{RngExt, SeedableRng, rngs::StdRng};

pub const BOT_NAMES: &[&str] =
    &["Dumpling", "Pudding", "Gnocchi", "Mochi", "Meatball", "Profiterole", "Falafel", "Truffle"];

pub struct Bot {
    rng: StdRng,
    seq: u32,
    move_x: f32,
    /// Ticks until the next change of mind.
    think_in: u32,
    trigger: bool,
}

impl Bot {
    pub fn new(seed: u64) -> Self {
        Self { rng: StdRng::seed_from_u64(seed), seq: 0, move_x: 0.0, think_in: 0, trigger: false }
    }

    pub fn think(&mut self, sim: &Sim, me: PlayerId) -> InputFrame {
        self.seq += 1;
        let pos = sim.blob_pos(me).unwrap_or_default();
        let target = sim
            .blobs()
            .iter()
            .filter(|&(&id, b)| id != me && b.alive())
            .filter_map(|(&id, _)| sim.blob_pos(id))
            .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)));

        let mut buttons = Buttons::empty();
        if self.think_in == 0 {
            self.think_in = self.rng.random_range(15..50);
            self.move_x = self.rng.random_range(-1.0..=1.0);
            self.trigger = self.rng.random_bool(0.5);
            if self.rng.random_bool(0.6) {
                buttons |= Buttons::JUMP;
            }
            if target.is_some_and(|t| t.distance(pos) < 2.5) {
                buttons |= Buttons::PULSE;
            }
        }
        self.think_in -= 1;
        // Stay away from the pits at the edges.
        if pos.x.abs() > 10.5 {
            self.move_x = -pos.x.signum();
        }
        // Tap rather than hold, so that every shot is a separate decision.
        if self.trigger && target.is_some() && self.seq.is_multiple_of(30) {
            buttons |= Buttons::FIRE;
        }
        let wobble = vec2(self.rng.random_range(-0.5..0.5), self.rng.random_range(-0.5..0.5));
        let aim = target.unwrap_or(pos + vec2(self.move_x, 0.0)) + wobble;
        InputFrame::new(self.seq, self.move_x, aim, buttons)
    }
}
