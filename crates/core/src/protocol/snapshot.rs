use super::*;

/// Complete dynamic state at one tick.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: Tick,
    /// Newest [`InputFrame::seq`] of the recipient that has been used, up to and including this
    /// tick (0 = none yet). This and `own` are all that differs between recipients.
    pub ack_seq: u32,
    pub phase: PhaseInfo,
    /// Sudden death: how far the safe area has shrunk; 0 = not active.
    /// Turn it into a rectangle with [`MapDef::safe_half_size`].
    pub closing: QFrac,
    /// Everyone in the roster except spectators, dead or alive (see [`PlayerFlags::ALIVE`]).
    pub players: Vec<PlayerState>,
    pub bullets: Vec<BulletState>,
    pub props: Vec<PropState>,
    /// About the recipient's blob, while it is alive.
    pub own: Option<OwnState>,
    pub objective: Objective,
    /// Things that cards have left lying around.
    pub gadgets: Vec<GadgetState>,
    /// Crumbling platforms that are not in their normal state.
    pub crumbles: Vec<CrumbleState>,
    /// Buttons that are not simply up.
    pub plates: Vec<PlateState>,
    /// Breakable blocks that are not whole.
    pub bricks: Vec<BrickState>,
}

/// See [`PlateDef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlateState {
    pub index: u8,
    /// Ticks for which it stays down; 0 = it is up.
    pub down: u16,
    /// Ticks into the way of its platforms, see [`PlateDef::shift`].
    pub open: u16,
}

/// See [`StaticDef::brick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrickState {
    pub index: u16,
    /// Share of its health; 0 = it is gone.
    pub hp: QFrac,
    /// Until it is back.
    pub ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GadgetState {
    pub id: u16,
    pub kind: GadgetKind,
    pub owner: PlayerId,
    pub pos: QVec,
    /// Of its effect; for mines and decoys, of the thing itself.
    pub radius: QLen,
    /// Ticks until it is gone.
    pub ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GadgetKind {
    /// Blows up when somebody else comes near.
    Mine,
    /// Looks like its owner and catches bullets.
    Decoy,
    /// Pulls in everybody but its owner, and props.
    Well,
    /// Slows down others and their bullets.
    Molasses,
}

/// See [`StaticDef::crumble`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrumbleState {
    /// Into [`MapDef::statics`].
    pub index: u16,
    /// Not there at the moment; otherwise it is about to give way.
    pub gone: bool,
    /// Ticks until that changes.
    pub ticks: u16,
}

/// What nobody else needs to know about a blob, but its owner does in order to carry on
/// simulating it from here (see [`crate::sim::Sim::rewind`]). Durations are in ticks and saturate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnState {
    /// Angular velocity in 1/64 rad/s.
    pub spin: i16,
    /// Until the next shot, in 1/64 ticks. Slightly negative values carry over to the next shot.
    pub fire_cooldown: i16,
    pub flags: OwnFlags,
    /// Little control after a shove.
    pub stagger: u8,
    /// Since last on the ground.
    pub airborne: u8,
    pub air_jumps: u8,
    pub jump_buffer: u8,
    pub jump_lockout: u8,
    /// Falling through one-way platforms.
    pub drop: u8,
    pub burst_left: u8,
    pub burst_wait: u8,
    /// Untouchable for hazards.
    pub hazard: u8,
    pub stun: u8,
    pub frenzy: u8,
    pub slow_ticks: u8,
    /// Share of speed lost while `slow_ticks` last.
    pub slow: QFrac,
    /// Ticks until the spare pulse is ready.
    pub spare_pulse: u16,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct OwnFlags: u8 {
        const SLAMMING = 1;
        /// With [`PlayerFlags::ON_WALL`]: the wall is on the left.
        const WALL_LEFT = 1 << 1;
    }
}

/// A dead player keeps the position it died at; other fields are meaningless then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub flags: PlayerFlags,
    pub pos: QVec,
    pub vel: QVel,
    pub rot: QAngle,
    pub aim: QAngle,
    pub radius: QLen,
    /// Rounded up, so it is only 0 when dead.
    pub hp: u16,
    pub max_hp: u16,
    pub ammo: u8,
    pub max_ammo: u8,
    /// Remaining share of the reload; zero = not reloading.
    pub reload: QFrac,
    /// Remaining share of the pulse cooldown; zero = ready.
    pub pulse_cooldown: QFrac,
    pub status: StatusFlags,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct PlayerFlags: u8 {
        const ALIVE = 1;
        const GROUNDED = 1 << 1;
        /// Touching a wall that could be wall-jumped from.
        const ON_WALL = 1 << 2;
        /// Brief invulnerability after spawning.
        const SPAWN_SHIELD = 1 << 3;
        /// Inputs are ignored (countdown).
        const FROZEN = 1 << 4;
        /// Joined too late for this round; will be in the next one. Never set together with
        /// `ALIVE`. `pos` is meaningless.
        const WAITING = 1 << 5;
    }
}

bitflags::bitflags! {
    /// Ongoing effects on a player that deserve a visual.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct StatusFlags: u16 {
        const POISONED = 1;
        const BURNING = 1 << 1;
        const SLOWED = 1 << 2;
        const STUNNED = 1 << 3;
        const REGENERATING = 1 << 4;
        /// Temporary damage/fire-rate boost.
        const ENRAGED = 1 << 5;
        /// A card-granted damage-absorbing shield (unlike the spawn shield, it can be broken).
        const SHIELDED = 1 << 6;
        const LOW_GRAVITY = 1 << 7;
        /// Takes more damage from everybody.
        const MARKED = 1 << 8;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulletState {
    pub id: BulletId,
    /// Changes when a pulse deflects the bullet.
    pub owner: PlayerId,
    pub kind: BulletFlags,
    pub pos: QVec,
    pub vel: QVel,
    pub radius: QLen,
}

bitflags::bitflags! {
    /// What a bullet should look and sound like. Combinable.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct BulletFlags: u32 {
        const EXPLOSIVE = 1;
        const HOMING = 1 << 1;
        const POISON = 1 << 2;
        const FIRE = 1 << 3;
        const ICE = 1 << 4;
        const SPLITTING = 1 << 5;
        /// Has bounces left.
        const BOUNCY = 1 << 6;
        const PIERCING = 1 << 7;
        /// Drains life for its owner.
        const LEECH = 1 << 8;
        const HEAVY = 1 << 9;
        /// Was turned around by a pulse.
        const DEFLECTED = 1 << 10;
        /// Clings to what it hits and blows up a moment later. Once stuck, its velocity is zero.
        const STICKY = 1 << 11;
        /// Stuns.
        const SHOCK = 1 << 12;
        /// Turns around and returns to its owner.
        const BOOMERANG = 1 << 13;
        /// Turns towards somebody when it bounces.
        const SEEKING = 1 << 14;
        /// Leaves a gravity well.
        const WELL = 1 << 15;
        /// Swaps its owner with whoever it hits.
        const SWAP = 1 << 16;
        /// Passes through walls.
        const GHOST = 1 << 17;
        /// Yanks its owner along.
        const TETHER = 1 << 18;
        /// Turns props into bombs.
        const FUSE = 1 << 19;
        /// Grows on the way.
        const SWELLING = 1 << 20;
        /// Does not fly straight.
        const WOBBLY = 1 << 21;
        /// Jumps on to somebody else.
        const ARCING = 1 << 22;
        const MARKING = 1 << 23;
        /// Good for friends.
        const KIND = 1 << 24;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropState {
    pub id: PropId,
    pub pos: QVec,
    pub rot: QAngle,
    /// Remaining share of its health (always full for indestructible props).
    pub hp: QFrac,
}

impl PlayerState {
    pub fn alive(&self) -> bool {
        self.flags.contains(PlayerFlags::ALIVE)
    }
}
