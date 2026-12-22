use crate::DT;
use crate::cards::{self, CardId};
use crate::protocol::BulletFlags;

/// Everything about a player that cards can change. The sim reads these and nothing else, so a
/// new card is usually just a new entry in [`crate::cards::CARDS`]; a new *behaviour* is a new
/// field here plus the code in the sim that honours it.
///
/// "Share" fields are fractions: 0.5 means 50%.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    // ---- body ----
    pub max_hp: f32,
    pub radius: f32,
    /// kg per square metre. Heavier blobs are shoved around less and shove props more.
    pub density: f32,
    /// Top running speed, m/s.
    pub speed: f32,
    pub jump_speed: f32,
    /// Jumps available without touching anything.
    pub air_jumps: u8,
    pub gravity_scale: f32,
    /// Holding jump while falling glides.
    pub glide: bool,
    /// Multiplier on all incoming damage.
    pub damage_taken: f32,
    /// Health per second, a few seconds after last being hurt.
    pub regen: f32,
    /// Share of hits returned to the attacker.
    pub thorns: f32,
    /// Lethal hits survived per spawn.
    pub extra_lives: u8,
    /// Damage of the shockwave when slamming (DOWN) into the ground at 20 m/s; 0 = none.
    pub slam_damage: f32,
    /// Absorbs this much damage while reloading and shortly after.
    pub reload_shield: f32,
    /// Extra damage and fire rate share below 40% health.
    pub rage: f32,
    /// Damage of the explosion on death.
    pub death_blast: f32,
    /// Share of maximum health regained per kill.
    pub kill_heal: f32,
    /// Kills refill the magazine.
    pub kill_reload: bool,
    /// Seconds of extra speed, damage and fire rate per kill.
    pub kill_frenzy: f32,
    /// Does not slide down walls while pressing against them.
    pub wall_cling: bool,
    /// Share of all pushes by others, wind and wells that has no effect.
    pub sturdy: f32,
    /// Damage of running into somebody at 18 m/s.
    pub ram: f32,
    /// Damage of falling onto somebody at 16 m/s.
    pub stomp: f32,
    /// Moons that circle the body and swallow bullets.
    pub moons: u8,
    /// Health gained from using a bounce pad or portal, at most once per second.
    pub travel_heal: f32,
    /// Wind, magnets, wells and odd gravity do nothing to it.
    pub aloof: bool,
    /// Multiplier on damage by lava, saws, spikes and lasers.
    pub hazard_taken: f32,
    /// Seconds of frenzy, and a full magazine, from using a pad, portal or cannon.
    pub travel_frenzy: f32,
    /// Health per second for oneself; allies nearby get three times that.
    pub aura: f32,
    /// Damage of touching somebody.
    pub prickle: f32,
    /// Chance that a bullet slides off.
    pub slippery: f32,

    // ---- gun ----
    pub damage: f32,
    /// Seconds between shots.
    pub fire_interval: f32,
    pub magazine: u8,
    pub reload_time: f32,
    pub pellets: u8,
    /// Extra volleys per trigger pull; they cost no ammo.
    pub burst: u8,
    /// Half-angle of the random cone, radians.
    pub spread: f32,
    /// Impulse on the shooter per volley, N s.
    pub recoil: f32,
    /// Damage multiplier of the last bullet in the magazine.
    pub last_shot: f32,
    /// Extra damage share of the first shot after a pause.
    pub rested_shot: f32,
    /// Extra damage share at a running speed of 15 m/s.
    pub momentum: f32,
    /// Damage of the mine left behind by reloading; 0 = none.
    pub mine: f32,
    /// Extra damage share of shots fired in the air.
    pub air_damage: f32,
    /// Extra damage share of shots fired while standing still.
    pub still_damage: f32,
    /// Extra damage share of the first bullet in the magazine.
    pub first_shot: f32,
    /// Bullets that come out of the other end, per volley.
    pub back_shots: u8,
    /// Extra damage share of every other shot, more or less; the rest does next to nothing.
    pub gamble: f32,
    /// Health that each volley costs.
    pub toll: f32,

    // ---- bullet ----
    pub bullet_speed: f32,
    pub bullet_radius: f32,
    pub bullet_gravity: f32,
    /// Share of speed lost per second.
    pub bullet_drag: f32,
    /// Seconds.
    pub bullet_lifetime: f32,
    pub bounces: u8,
    /// Damage gained per bounce, share.
    pub bounce_damage: f32,
    /// Damage gained per metre travelled, share. Total is capped at +150%.
    pub distance_damage: f32,
    /// Bodies a bullet passes through.
    pub pierce: u8,
    /// Smaller bullets released on the first impact.
    pub split: u8,
    /// Turn rate towards the nearest enemy, rad/s.
    pub homing: f32,
    /// Bullets turn around and fly back to their owner.
    pub boomerang: bool,
    /// Seconds from sticking to something until detonation; 0 = not sticky.
    pub sticky_time: f32,
    /// Metres; 0 = no explosion.
    pub explosive_radius: f32,
    /// Share of the bullet's damage dealt at the centre of its explosion.
    pub explosive_damage: f32,
    /// Impulse on whatever is hit, N s.
    pub knockback: f32,
    /// Multiplier on `knockback` for props.
    pub prop_force: f32,
    /// Multiplier on damage dealt by props this player sent flying.
    pub crush: f32,
    /// Share of a hit's damage dealt again as poison.
    pub poison: f32,
    /// Damage dealt over time by each hit.
    pub burn: f32,
    /// Share of speed taken from the victim for a while.
    pub slow: f32,
    /// Seconds the victim cannot act.
    pub stun: f32,
    /// Share of hit damage gained as health.
    pub lifesteal: f32,
    /// Flies at the nearest enemy after each bounce.
    pub seeking: bool,
    /// Growth per metre travelled, share.
    pub swell: f32,
    /// Seconds that the gravity well at the point of impact lasts; 0 = none.
    pub well: f32,
    /// Trades places with whoever is hit.
    pub swap: bool,
    /// Flies through walls.
    pub ghost: bool,
    /// Speed at which impacts pull the shooter towards them, m/s. Victims are pulled as well.
    pub tether: f32,
    /// Damage of the explosion of props that were shot; 0 = they do not explode.
    pub prop_fuse: f32,
    /// How sharply bullets weave, rad/s.
    pub wobble: f32,
    /// Speed gained per second, share.
    pub accelerate: f32,
    /// Speed at which hits throw people upwards, m/s.
    pub lift: f32,
    /// Bullets that a hit knocks out of the magazine of the victim.
    pub fumble: u8,
    /// Hits put a bullet back into the magazine.
    pub pickpocket: bool,
    /// Multiplier on damage to props and breakable blocks.
    pub wreck: f32,
    /// Share of a direct hit that somebody else close to the victim gets as well.
    pub arc: f32,
    /// Extra damage share that the victim takes from everybody for a while.
    pub mark: f32,
    /// Extra damage share to whoever last hurt the shooter.
    pub grudge: f32,
    /// Extra damage share to those below 40% health.
    pub finisher: f32,
    /// Health that a hit gives to an ally.
    pub ally_heal: f32,
    /// Purely descriptive; behaviour comes from the other fields. See [`Stats::sanitize`].
    pub bullet_kind: BulletFlags,

    // ---- pulse ----
    pub pulse_radius: f32,
    /// Speed given to things at the centre, m/s.
    pub pulse_strength: f32,
    pub pulse_cooldown: f32,
    pub pulse_damage: f32,
    /// Extra damage share of deflected bullets. Above zero they also fly where the owner aims.
    pub pulse_reflect: f32,
    /// Pull instead of push.
    pub pulse_pull: bool,
    /// Speed at which the pulse throws its owner towards the crosshair, m/s.
    pub pulse_dash: f32,
    /// The pulse also launches a crate towards the crosshair.
    pub pulse_crate: bool,
    /// A second pulse can be used while the first recharges. It takes twice as long.
    pub spare_pulse: bool,
    /// Seconds for which a pulse leaves something behind that slows others and their bullets.
    pub molasses: f32,
    /// Damage of the explosion of the decoy left behind by a pulse; 0 = none.
    pub decoy: f32,
    /// Health from each pulse; allies within reach get three times that.
    pub pulse_heal: f32,
    /// Damage that the shield from each pulse absorbs, for allies as well.
    pub pulse_shield: f32,
    /// Speed at which the pulse reels its owner in to the closest ally or prop, m/s.
    pub pulse_tow: f32,
    /// Pulses fill the magazine.
    pub pulse_reload: bool,
    /// Share of speed taken from whoever is hit by the pulse.
    pub pulse_chill: f32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            max_hp: 100.0,
            radius: 0.5,
            density: 1.0,
            speed: 9.5,
            jump_speed: 14.0,
            air_jumps: 0,
            gravity_scale: 1.0,
            glide: false,
            damage_taken: 1.0,
            regen: 0.0,
            thorns: 0.0,
            extra_lives: 0,
            slam_damage: 0.0,
            reload_shield: 0.0,
            rage: 0.0,
            death_blast: 0.0,
            kill_heal: 0.0,
            kill_reload: false,
            kill_frenzy: 0.0,
            wall_cling: false,
            sturdy: 0.0,
            ram: 0.0,
            stomp: 0.0,
            moons: 0,
            travel_heal: 0.0,
            aloof: false,
            hazard_taken: 1.0,
            travel_frenzy: 0.0,
            aura: 0.0,
            prickle: 0.0,
            slippery: 0.0,

            damage: 28.0,
            fire_interval: 0.28,
            magazine: 6,
            reload_time: 1.3,
            pellets: 1,
            burst: 0,
            spread: 0.02,
            recoil: 1.6,
            last_shot: 1.0,
            rested_shot: 0.0,
            momentum: 0.0,
            mine: 0.0,
            air_damage: 0.0,
            still_damage: 0.0,
            first_shot: 0.0,
            back_shots: 0,
            gamble: 0.0,
            toll: 0.0,

            bullet_speed: 31.0,
            bullet_radius: 0.14,
            bullet_gravity: 0.1,
            bullet_drag: 0.0,
            bullet_lifetime: 3.0,
            bounces: 0,
            bounce_damage: 0.0,
            distance_damage: 0.0,
            pierce: 0,
            split: 0,
            homing: 0.0,
            boomerang: false,
            sticky_time: 0.0,
            explosive_radius: 0.0,
            explosive_damage: 0.6,
            knockback: 4.0,
            prop_force: 1.0,
            crush: 1.0,
            poison: 0.0,
            burn: 0.0,
            slow: 0.0,
            stun: 0.0,
            lifesteal: 0.0,
            seeking: false,
            swell: 0.0,
            well: 0.0,
            swap: false,
            ghost: false,
            tether: 0.0,
            prop_fuse: 0.0,
            wobble: 0.0,
            accelerate: 0.0,
            lift: 0.0,
            fumble: 0,
            pickpocket: false,
            wreck: 1.0,
            arc: 0.0,
            mark: 0.0,
            grudge: 0.0,
            finisher: 0.0,
            ally_heal: 0.0,
            bullet_kind: BulletFlags::empty(),

            pulse_radius: 2.5,
            pulse_strength: 14.0,
            pulse_cooldown: 3.5,
            pulse_damage: 0.0,
            pulse_reflect: 0.0,
            pulse_pull: false,
            pulse_dash: 0.0,
            pulse_crate: false,
            spare_pulse: false,
            molasses: 0.0,
            decoy: 0.0,
            pulse_heal: 0.0,
            pulse_shield: 0.0,
            pulse_tow: 0.0,
            pulse_reload: false,
            pulse_chill: 0.0,
        }
    }
}

impl Stats {
    /// Base stats with every owned card applied in pick order. Unknown ids are ignored.
    pub fn from_cards(owned: &[CardId]) -> Self {
        let mut stats = Self::default();
        for card in owned.iter().filter_map(|&id| cards::get(id)) {
            (card.apply)(&mut stats);
            stats.sanitize();
        }
        stats
    }

    /// Keeps every value within what the simulation and the wire format can take, whatever pile
    /// of cards produced it, and derives [`Stats::bullet_kind`].
    pub fn sanitize(&mut self) {
        // `clamp` keeps NaN; `max` then `min` replaces it.
        fn fix(v: &mut f32, lo: f32, hi: f32) {
            *v = v.max(lo).min(hi);
        }
        fix(&mut self.max_hp, 15.0, 800.0);
        fix(&mut self.radius, 0.21, 1.0);
        fix(&mut self.density, 0.4, 5.0);
        fix(&mut self.speed, 4.0, 19.0);
        fix(&mut self.jump_speed, 9.0, 21.5);
        self.air_jumps = self.air_jumps.min(5);
        fix(&mut self.gravity_scale, 0.3, 2.0);
        fix(&mut self.damage_taken, 0.35, 3.0);
        fix(&mut self.regen, 0.0, 25.0);
        fix(&mut self.thorns, 0.0, 0.8);
        self.extra_lives = self.extra_lives.min(3);
        fix(&mut self.slam_damage, 0.0, 150.0);
        fix(&mut self.reload_shield, 0.0, 150.0);
        fix(&mut self.rage, 0.0, 1.5);
        fix(&mut self.death_blast, 0.0, 200.0);
        fix(&mut self.kill_heal, 0.0, 1.0);
        fix(&mut self.kill_frenzy, 0.0, 10.0);
        fix(&mut self.sturdy, 0.0, 0.85);
        fix(&mut self.ram, 0.0, 120.0);
        fix(&mut self.stomp, 0.0, 120.0);
        self.moons = self.moons.min(6);
        fix(&mut self.travel_heal, 0.0, 60.0);
        fix(&mut self.hazard_taken, 0.1, 3.0);
        fix(&mut self.travel_frenzy, 0.0, 6.0);
        fix(&mut self.aura, 0.0, 10.0);
        fix(&mut self.prickle, 0.0, 60.0);
        fix(&mut self.slippery, 0.0, 0.5);

        fix(&mut self.damage, 1.0, 250.0);
        fix(&mut self.fire_interval, 0.05, 2.5);
        self.magazine = self.magazine.clamp(1, 60);
        fix(&mut self.reload_time, 0.25, 4.0);
        self.pellets = self.pellets.clamp(1, 12);
        self.burst = self.burst.min(4);
        // Room for the follow-up shots.
        self.fire_interval = self.fire_interval.max((self.burst + 1) as f32 * DT + 0.002);
        fix(&mut self.spread, 0.0, 0.6);
        fix(&mut self.recoil, 0.0, 14.0);
        fix(&mut self.last_shot, 1.0, 6.0);
        fix(&mut self.rested_shot, 0.0, 4.0);
        fix(&mut self.momentum, 0.0, 2.0);
        fix(&mut self.mine, 0.0, 120.0);
        fix(&mut self.air_damage, 0.0, 2.0);
        fix(&mut self.still_damage, 0.0, 2.0);
        fix(&mut self.first_shot, 0.0, 4.0);
        self.back_shots = self.back_shots.min(4);
        fix(&mut self.gamble, 0.0, 3.0);
        fix(&mut self.toll, 0.0, 12.0);

        fix(&mut self.bullet_speed, 9.0, 70.0);
        fix(&mut self.bullet_radius, 0.07, 0.6);
        fix(&mut self.bullet_gravity, -0.5, 1.5);
        fix(&mut self.bullet_drag, 0.0, 3.0);
        fix(&mut self.bullet_lifetime, 0.3, 5.0);
        self.bounces = self.bounces.min(12);
        fix(&mut self.bounce_damage, 0.0, 1.5);
        fix(&mut self.distance_damage, 0.0, 0.3);
        self.pierce = self.pierce.min(8);
        self.split = self.split.min(6);
        fix(&mut self.homing, 0.0, 9.0);
        fix(&mut self.sticky_time, 0.0, 2.0);
        fix(&mut self.explosive_radius, 0.0, 4.5);
        fix(&mut self.explosive_damage, 0.0, 3.5);
        fix(&mut self.knockback, 0.0, 28.0);
        fix(&mut self.prop_force, 0.2, 8.0);
        fix(&mut self.crush, 0.2, 5.0);
        fix(&mut self.poison, 0.0, 2.5);
        fix(&mut self.burn, 0.0, 80.0);
        fix(&mut self.slow, 0.0, 0.7);
        fix(&mut self.stun, 0.0, 0.8);
        fix(&mut self.lifesteal, 0.0, 1.0);
        fix(&mut self.swell, 0.0, 0.5);
        fix(&mut self.well, 0.0, 3.0);
        fix(&mut self.tether, 0.0, 22.0);
        fix(&mut self.prop_fuse, 0.0, 120.0);
        fix(&mut self.wobble, 0.0, 12.0);
        fix(&mut self.accelerate, 0.0, 4.0);
        fix(&mut self.lift, 0.0, 16.0);
        self.fumble = self.fumble.min(4);
        fix(&mut self.wreck, 0.2, 10.0);
        fix(&mut self.arc, 0.0, 1.0);
        fix(&mut self.mark, 0.0, 0.8);
        fix(&mut self.grudge, 0.0, 2.0);
        fix(&mut self.finisher, 0.0, 2.0);
        fix(&mut self.ally_heal, 0.0, 60.0);

        fix(&mut self.pulse_radius, 1.0, 6.2);
        fix(&mut self.pulse_strength, 4.0, 35.0);
        fix(&mut self.pulse_cooldown, 0.8, 8.0);
        fix(&mut self.pulse_damage, 0.0, 100.0);
        fix(&mut self.pulse_reflect, 0.0, 4.0);
        fix(&mut self.pulse_dash, 0.0, 32.0);
        fix(&mut self.molasses, 0.0, 6.0);
        fix(&mut self.decoy, 0.0, 120.0);
        fix(&mut self.pulse_heal, 0.0, 40.0);
        fix(&mut self.pulse_shield, 0.0, 80.0);
        fix(&mut self.pulse_tow, 0.0, 28.0);
        fix(&mut self.pulse_chill, 0.0, 0.7);

        let looks = [
            (BulletFlags::EXPLOSIVE, self.explosive_radius > 0.0),
            (BulletFlags::HOMING, self.homing > 0.0),
            (BulletFlags::POISON, self.poison > 0.0),
            (BulletFlags::FIRE, self.burn > 0.0),
            (BulletFlags::ICE, self.slow > 0.0),
            (BulletFlags::SPLITTING, self.split > 0),
            (BulletFlags::BOUNCY, self.bounces > 0),
            (BulletFlags::PIERCING, self.pierce > 0),
            (BulletFlags::LEECH, self.lifesteal > 0.0),
            (BulletFlags::HEAVY, self.damage >= 45.0 || self.bullet_radius >= 0.28),
            (BulletFlags::STICKY, self.sticky_time > 0.0),
            (BulletFlags::SHOCK, self.stun > 0.0),
            (BulletFlags::BOOMERANG, self.boomerang),
            (BulletFlags::SEEKING, self.seeking),
            (BulletFlags::SWELLING, self.swell > 0.0),
            (BulletFlags::WELL, self.well > 0.0),
            (BulletFlags::SWAP, self.swap),
            (BulletFlags::GHOST, self.ghost),
            (BulletFlags::TETHER, self.tether > 0.0),
            (BulletFlags::FUSE, self.prop_fuse > 0.0),
            (BulletFlags::WOBBLY, self.wobble > 0.0),
            (BulletFlags::ARCING, self.arc > 0.0),
            (BulletFlags::MARKING, self.mark > 0.0),
            (BulletFlags::KIND, self.ally_heal > 0.0),
        ];
        for (flag, on) in looks {
            self.bullet_kind.set(flag, on);
        }
    }
}
