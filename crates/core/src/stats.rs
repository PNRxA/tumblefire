use crate::cards::{self, CardId};
use crate::protocol::BulletFlags;

/// Everything about a player that cards can change. The sim reads these and nothing else, so a
/// new card is usually just a new entry in [`crate::cards::CARDS`]; a new *behaviour* is a new
/// field here plus the code in the sim that honours it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    // body
    pub max_hp: f32,
    pub radius: f32,
    /// Top running speed, m/s.
    pub speed: f32,
    pub jump_speed: f32,
    /// Jumps available without touching anything.
    pub air_jumps: u8,
    pub gravity_scale: f32,

    // gun
    pub damage: f32,
    /// Seconds between shots.
    pub fire_interval: f32,
    pub magazine: u8,
    pub reload_time: f32,
    pub pellets: u8,
    /// Half-angle of the random cone, radians.
    pub spread: f32,
    /// Impulse on the shooter per trigger pull, N s.
    pub recoil: f32,

    // bullet
    pub bullet_speed: f32,
    pub bullet_radius: f32,
    pub bullet_gravity: f32,
    pub bounces: u8,
    /// Impulse on whatever is hit, N s.
    pub knockback: f32,
    /// Purely descriptive; behaviour comes from the other fields.
    pub bullet_kind: BulletFlags,

    // pulse
    pub pulse_radius: f32,
    /// Speed given to things at the centre, m/s.
    pub pulse_strength: f32,
    pub pulse_cooldown: f32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            max_hp: 100.0,
            radius: 0.5,
            speed: 9.0,
            jump_speed: 13.0,
            air_jumps: 0,
            gravity_scale: 1.0,
            damage: 25.0,
            fire_interval: 0.28,
            magazine: 6,
            reload_time: 1.3,
            pellets: 1,
            spread: 0.02,
            recoil: 1.6,
            bullet_speed: 34.0,
            bullet_radius: 0.13,
            bullet_gravity: 0.15,
            bounces: 0,
            knockback: 4.0,
            bullet_kind: BulletFlags::empty(),
            pulse_radius: 2.4,
            pulse_strength: 14.0,
            pulse_cooldown: 4.0,
        }
    }
}

impl Stats {
    /// Base stats with every owned card applied in pick order. Unknown ids are ignored.
    pub fn from_cards(owned: &[CardId]) -> Self {
        let mut stats = Self::default();
        for card in owned.iter().filter_map(|&id| cards::get(id)) {
            (card.apply)(&mut stats);
        }
        stats
    }
}
