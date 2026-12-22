//! Rough balance check: scripted duels between a plain blob and one with a card (at one copy and
//! at the maximum). Prints win rates; about 50% means that the card made no difference *to these
//! simple fighters*, who do not use movement or pulse cards cleverly.
//!
//! `cargo run --release -p tumblefire-core --example card_duel -- [rounds per card] [names...]`

use rand::{RngExt, SeedableRng, rngs::StdRng};
use tumblefire_core::cards::CARDS;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::{GRAVITY, Sim};
use tumblefire_core::stats::Stats;
use tumblefire_core::{TICK_RATE, Vec2, maps};

struct Fighter {
    rng: StdRng,
    axis: f32,
    error: f32,
}

impl Fighter {
    fn think(&mut self, sim: &Sim, me: PlayerId, foe: PlayerId, tick: u32) -> InputFrame {
        let states = sim.player_states();
        let find = |id| states.iter().find(|p| p.id == id).expect("both exist");
        let (a, b) = (find(me), find(foe));
        let (pa, pb) = (a.pos.get(), b.pos.get());
        let mut buttons = Buttons::empty();
        if tick.is_multiple_of(22) {
            self.axis = [-1.0, 1.0, 0.0][self.rng.random_range(0..3)];
            self.error = self.rng.random_range(-0.13..=0.13);
            if pa.x.abs() > 7.0 {
                self.axis = -pa.x.signum();
            }
        }
        if self.rng.random_range(0..40) == 0 {
            buttons |= Buttons::JUMP;
        }
        // Lead the target and make up for the drop.
        let stats = sim.blobs()[&me].stats();
        let time = pa.distance(pb) / stats.bullet_speed;
        let drop = 0.5 * GRAVITY * stats.bullet_gravity * time * time;
        let lead = pb + b.vel.get() * (time * 0.7) + vec2(0.0, -drop);
        let aim = pa + (lead - pa).rotated(self.error);
        if pa.distance(pb) < 16.0 && self.rng.random_range(0..10) > 0 {
            buttons |= Buttons::FIRE;
        }
        let threat = |b: &tumblefire_core::sim::Bullet| {
            b.owner != me && b.pos.distance(pa) < stats.pulse_radius * 0.9
        };
        if (sim.bullets().values().any(threat) || pa.distance(pb) < 1.8)
            && self.rng.random_range(0..4) == 0
        {
            buttons |= Buttons::PULSE;
        }
        InputFrame::new(tick, self.axis, aim, buttons)
    }
}

/// 1 when blob 0 wins, 0.5 for a draw.
fn duel(stats: &Stats, seed: u64) -> f32 {
    let mut map = maps::all().swap_remove([0, 1, 4][seed as usize % 3]);
    map.hazards.clear();
    // Close the pits: this is about cards.
    map.statics.push(StaticDef::block(0.0, 8.9, 32.0, 1.0));
    let mut sim = Sim::new(map, seed);
    let fighters = [1, 2].map(|i| StdRng::seed_from_u64(seed * 2 + i));
    let mut fighters = fighters.map(|rng| Fighter { rng, axis: 0.0, error: 0.0 });
    let side = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
    for (id, x) in [(0, -5.0 * side), (1, 5.0 * side)] {
        sim.add_blob(id, if id == 0 { stats.clone() } else { Stats::default() });
        sim.spawn_blob(id, Vec2 { x, y: 1.0 }, 0, SpawnKind::RoundStart);
    }
    for tick in 1..40 * TICK_RATE {
        for id in 0..2 {
            let input = fighters[id as usize].think(&sim, id, 1 - id, tick);
            sim.set_input(id, input);
        }
        sim.step();
        sim.drain_events();
        match (sim.blobs()[&0].alive(), sim.blobs()[&1].alive()) {
            (true, true) => {}
            (true, false) => return 1.0,
            (false, true) => return 0.0,
            (false, false) => return 0.5,
        }
    }
    0.5
}

fn main() {
    let rounds: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(300);
    let rate = |stats: &Stats| {
        (0..rounds).map(|seed| duel(stats, seed)).sum::<f32>() / rounds as f32 * 100.0
    };
    println!("{:>5.0}%         (no card)", rate(&Stats::default()));
    let only: Vec<_> = std::env::args().skip(2).collect();
    let wanted = |name: &str| only.is_empty() || only.iter().any(|n| n == name);
    for card in CARDS.iter().filter(|c| wanted(c.name)) {
        let one = rate(&Stats::from_cards(&[card.id]));
        let max = rate(&Stats::from_cards(&vec![card.id; card.max_stacks as usize]));
        println!("{one:>5.0}% {max:>5.0}%  {} ({:?} x{})", card.name, card.rarity, card.max_stacks);
    }
}
