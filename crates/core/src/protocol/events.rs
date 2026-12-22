use super::*;

/// Everything that happened on one tick, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventBatch {
    pub tick: Tick,
    pub events: Vec<GameEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GameEvent {
    // ---- roster ----
    /// Not sent to the player who joined (they get a `Welcome` that already lists them). Somebody
    /// who returns (see [`Hello::rejoin`]) has the same id as before, and their score and cards.
    PlayerJoined(RosterEntry),
    PlayerLeft {
        id: PlayerId,
    },
    /// Replaces the whole entry (rename, new look, score/kill changes, card changes).
    RosterUpdated(RosterEntry),
    /// Comes with `SettingsChanged`.
    BotFillChanged(u8),
    Emote {
        id: PlayerId,
        emote: u8,
    },

    // ---- match flow ----
    /// Sent on every transition. Phase-specific details come in the events below, same batch.
    PhaseChanged(PhaseInfo),
    /// All previous props and bullets are gone.
    MapChanged(Box<MapInstance>),
    /// With `PhaseChanged(RoundEnd)`. `scores` lists everybody but spectators.
    RoundEnded {
        /// `None` for a draw, and always with teams.
        winner: Option<PlayerId>,
        scores: Vec<(PlayerId, u8)>,
        /// The winners, with teams.
        team: Option<u8>,
        /// Rounds won by each team; empty without teams.
        team_scores: Vec<u8>,
    },
    /// With `PhaseChanged(CardPick)`: who is choosing, so that others can be shown waiting. Sent
    /// again, replacing the earlier list, when somebody joins in the middle of the phase.
    PicksStarted {
        pickers: Vec<PlayerId>,
    },
    /// Sent only to the player it is for. Can arrive in any phase (catch-up cards).
    CardOffered(CardOffer),
    /// `auto` when the timer chose. The card is now in the player's roster entry; clients append it.
    CardPicked {
        id: PlayerId,
        card: CardId,
        auto: bool,
    },
    /// The arena starts closing in; progress is in [`Snapshot::closing`].
    SuddenDeath,
    /// With `PhaseChanged(MatchEnd)`. Best first.
    MatchEnded {
        /// Without spectators. With teams, the members of the best team come first.
        standings: Vec<Standing>,
        /// Best first; empty without teams.
        teams: Vec<TeamStanding>,
        /// Nobody has won: the host changed the mode in the middle of the match.
        cut_short: bool,
    },
    /// A new match begins: clear all scores, kills, deaths and cards.
    MatchReset,

    // ---- blobs ----
    Spawned {
        id: PlayerId,
        pos: QVec,
        shield_ticks: u16,
        kind: SpawnKind,
    },
    Jumped {
        id: PlayerId,
        pos: QVec,
        kind: JumpKind,
    },
    /// `speed` is the impact speed in m/s.
    Landed {
        id: PlayerId,
        pos: QVec,
        speed: u8,
    },
    PulseUsed {
        id: PlayerId,
        pos: QVec,
        radius: QLen,
    },
    ReloadStarted {
        id: PlayerId,
        ticks: u16,
    },
    ReloadFinished {
        id: PlayerId,
    },
    /// `source` is the player responsible (may be the victim itself).
    Damaged {
        id: PlayerId,
        source: Option<PlayerId>,
        kind: DamageKind,
        amount: u16,
        pos: QVec,
        /// Direction the hit travelled in.
        dir: QAngle,
    },
    Healed {
        id: PlayerId,
        amount: u16,
    },
    Died {
        id: PlayerId,
        killer: Option<PlayerId>,
        cause: DamageKind,
        pos: QVec,
        dir: QAngle,
        /// `None`: out until the next round.
        respawn_ticks: Option<u16>,
    },

    // ---- bullets ----
    /// One per trigger pull, however many pellets it produced.
    ShotFired {
        id: PlayerId,
        pos: QVec,
        dir: QAngle,
        kind: BulletFlags,
        pellets: u8,
    },
    BulletBounced {
        bullet: BulletId,
        pos: QVec,
        normal: QAngle,
    },
    /// A hit on anything. `consumed` is false when the bullet lives on (piercing).
    BulletHit {
        bullet: BulletId,
        pos: QVec,
        normal: QAngle,
        target: HitTarget,
        consumed: bool,
    },
    /// Gone without hitting anything (lifetime, out of bounds).
    BulletExpired {
        bullet: BulletId,
        pos: QVec,
    },
    BulletDeflected {
        bullet: BulletId,
        by: PlayerId,
        pos: QVec,
    },

    // ---- world ----
    Explosion {
        pos: QVec,
        radius: QLen,
        owner: Option<PlayerId>,
    },
    PropSpawned {
        id: PropId,
        def: PropDef,
    },
    PropDestroyed {
        id: PropId,
        pos: QVec,
        by: Option<PlayerId>,
    },
    /// A prop hit something hard enough to be heard. `speed` in m/s.
    PropImpact {
        id: PropId,
        pos: QVec,
        speed: u8,
    },
    /// `pad` indexes [`MapDef::bounce_pads`].
    BouncePadUsed {
        pad: u8,
        id: Option<PlayerId>,
    },
    /// A card-granted shield ([`StatusFlags::SHIELDED`]) absorbed a hit completely. When it only
    /// absorbed part, this comes with a `Damaged` for the rest.
    ShieldHit {
        id: PlayerId,
        pos: QVec,
        broken: bool,
    },
    /// Survived a lethal hit thanks to a card.
    Revived {
        id: PlayerId,
        pos: QVec,
    },
    /// Pulled the trigger with nothing to fire, i.e. while reloading.
    DryFire {
        id: PlayerId,
    },

    // ---- settings and rules ----
    /// What the host has set; when that takes effect depends, see [`RoomSettings`].
    SettingsChanged(Box<RoomSettings>),
    /// The rules in force from now on. With every new map, right after `MapChanged`; also when the
    /// room returns to warmup, and when the settings change during that.
    RoundSetup(Box<RoundSetup>),
    /// Cards that nobody chose, with [`Mutators`] that deal them: before a round, or `gained` by
    /// somebody and lost by somebody else. Only for show; `RosterUpdated` has the consequences.
    CardsDealt {
        reason: DealReason,
        gained: Vec<(PlayerId, CardId)>,
    },

    // ---- objectives ----
    /// Another side has the hill to itself (`None`: nobody has).
    HillTaken {
        by: Option<Side>,
        contested: bool,
    },
    /// Somebody has the bomb now, from somebody else or (`None`) out of thin air.
    BombPassed {
        from: Option<PlayerId>,
        to: PlayerId,
        /// Until it goes off.
        fuse: u16,
    },
    /// The bomb went off (`Died` and `Explosion` follow), or its carrier died of something else.
    BombGone {
        id: PlayerId,
        exploded: bool,
    },

    // ---- social ----
    /// `preset` indexes [`CHAT_PRESETS`].
    Chat {
        id: PlayerId,
        preset: u8,
    },
    /// Also sent to whoever joins while a vote is going on.
    VoteStarted {
        by: PlayerId,
        target: PlayerId,
        /// Until it fails for lack of interest.
        ticks_left: u16,
    },
    /// After `VoteStarted`, and whenever a number changes.
    VoteProgress {
        yes: u8,
        no: u8,
        /// Yes votes it takes.
        needed: u8,
    },
    VoteEnded {
        target: PlayerId,
        result: VoteResult,
    },
    /// See [`Welcome::host`].
    HostChanged {
        id: PlayerId,
    },

    // ---- map elements and what cards leave about ----
    /// Something went through a portal: a blob, or `None` for anything else.
    Teleported {
        id: Option<PlayerId>,
        portal: u8,
        /// The end it went in at.
        end: u8,
    },
    /// A bullet went through a portal.
    BulletTeleported {
        bullet: BulletId,
        from: QVec,
        to: QVec,
    },
    /// A platform was touched and will give way in a moment. `index` is into [`MapDef::statics`],
    /// as in the next two.
    PlatformCrumbling {
        index: u16,
    },
    PlatformFell {
        index: u16,
    },
    PlatformBack {
        index: u16,
    },
    GadgetPlaced(GadgetState),
    /// It went off, was used up or ran out.
    GadgetGone {
        id: u16,
        pos: QVec,
        used: bool,
    },
    /// Two players have traded places; both positions are those before the swap.
    Swapped {
        a: PlayerId,
        from_a: QVec,
        b: PlayerId,
        from_b: QVec,
    },
    /// Pulled towards a point by a tether.
    Yanked {
        id: PlayerId,
        to: QVec,
    },
    /// This prop will blow up in `ticks`.
    PropPrimed {
        id: PropId,
        ticks: u8,
    },
    /// A cannon shoots somebody, or `None` for something.
    CannonFired {
        cannon: u8,
        id: Option<PlayerId>,
    },
    /// A button goes down or comes up again.
    PlateSwitched {
        plate: u8,
        down: bool,
    },
    /// `index` is into [`MapDef::statics`], as in the next one.
    BrickBroken {
        index: u16,
        by: Option<PlayerId>,
    },
    BrickBack {
        index: u16,
    },
    /// A spark jumps from one victim to the next.
    Arced {
        from: QVec,
        to: QVec,
    },
    /// A bullet slid off somebody without doing anything.
    Slipped {
        id: PlayerId,
        pos: QVec,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealReason {
    /// [`Mutators::HEAD_START`]
    HeadStart,
    /// [`Mutators::SAME_FOR_ALL`]
    SameForAll,
    /// [`Mutators::MUSICAL_CARDS`]
    Musical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpawnKind {
    RoundStart,
    Respawn,
    /// Joined in the middle of a round, falling in from the top.
    DropIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JumpKind {
    Ground,
    Wall,
    Air,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DamageKind {
    Bullet,
    Explosion,
    Pulse,
    Poison,
    Fire,
    /// Hit or squashed by a prop.
    Crush,
    Lava,
    Saw,
    Spikes,
    /// Left the arena.
    RingOut,
    SuddenDeath,
    /// Ran into or landed on by another blob.
    Ram,
    /// A [`BeamDef`].
    Laser,
    /// The price of one's own shots.
    Toll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitTarget {
    World,
    Player(PlayerId),
    Prop(PropId),
    Bullet(BulletId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardOffer {
    /// Quote it in [`ClientMsg::PickCard`]. A newer offer replaces an older one.
    pub offer_id: u16,
    pub cards: Vec<CardId>,
    pub ticks_left: u16,
    /// Compensation for joining late rather than a regular pick.
    pub catch_up: bool,
    /// Further offers that will follow this one.
    pub more: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    pub id: PlayerId,
    pub score: u8,
    pub kills: u16,
    pub deaths: u16,
    pub damage: u32,
}
