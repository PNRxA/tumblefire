//! The card catalogue. Static data compiled into both sides; only [`CardId`]s go over the wire.

use crate::stats::Stats;
use serde::{Deserialize, Serialize};

/// Stable id. Never renumber or reuse one without bumping the protocol version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CardId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
}

pub struct CardDef {
    pub id: CardId,
    pub name: &'static str,
    /// One line of flavour/behaviour.
    pub description: &'static str,
    /// Stat lines for the card face: text and whether it is an upside.
    pub lines: &'static [(&'static str, bool)],
    pub rarity: Rarity,
    /// Icon name, one of [`ICONS`]; the client maps it to artwork.
    pub icon: &'static str,
    /// Accent colour, `0xRRGGBB`.
    pub color: u32,
    /// How many copies one player may own.
    pub max_stacks: u8,
    pub apply: fn(&mut Stats),
}

/// Every icon name in use, so that clients can check that they can draw them all.
pub const ICONS: &[&str] = &[
    "anvil",
    "armor",
    "bolt",
    "bomb",
    "boomerang",
    "boot",
    "bounce",
    "bullet",
    "burst",
    "crate",
    "dash",
    "feather",
    "flame",
    "fist",
    "glass",
    "grow",
    "gum",
    "heart",
    "homing",
    "hourglass",
    "leech",
    "life",
    "magazine",
    "magnet",
    "moon",
    "pierce",
    "poison",
    "pulse",
    "rage",
    "recoil",
    "regen",
    "reload",
    "ruler",
    "scatter",
    "shield",
    "shrink",
    "skull",
    "slam",
    "snow",
    "speed",
    "split",
    "spring",
    "star",
    "thorns",
    "trophy",
    "balloon",
    "comet",
    "cue",
    "decoy",
    "fish",
    "fuse",
    "ghost",
    "honey",
    "hook",
    "landmine",
    "orbit",
    "ramming",
    "socks",
    "stomp",
    "suitcase",
    "swap",
    "tree",
    "twin",
    "well",
    "yawn",
    "bee",
    "butter",
    "cactus",
    "campfire",
    "cart",
    "cling",
    "coin",
    "couch",
    "cow",
    "curtain",
    "drum",
    "envelope",
    "flower",
    "foil",
    "hug",
    "ledger",
    "mask",
    "mullet",
    "note",
    "penguin",
    "plane",
    "pocket",
    "rope",
    "shoe",
    "soap",
    "ticket",
    "umbrella",
    "wreck",
];

pub fn get(id: CardId) -> Option<&'static CardDef> {
    CARDS.iter().find(|c| c.id == id)
}

/// Declares the catalogue without repeating the field names fifty times.
macro_rules! cards {
    ($( $id:literal $rarity:ident $name:literal, $icon:literal, $color:literal, x $stacks:literal;
        $desc:literal;
        [$( $sign:tt $line:literal ),+];
        |$s:ident| $body:block )+) => {
        &[$( CardDef {
            id: CardId($id),
            name: $name,
            description: $desc,
            lines: &[$( ($line, cards!(@good $sign)) ),+],
            rarity: Rarity::$rarity,
            icon: $icon,
            color: $color,
            max_stacks: $stacks,
            apply: |$s: &mut Stats| $body,
        } ),+]
    };
    (@good +) => { true };
    (@good -) => { false };
}

// `+ "text"` is an upside, `- "text"` a downside.
pub static CARDS: &[CardDef] = cards! {
    // ---- body ----
    1 Common "Second Helping", "heart", 0xff6b6b, x 2;
        "There is simply more of you now.";
        [+ "+35% health", - "+15% size"];
        |s| { s.max_hp *= 1.35; s.radius *= 1.15; }

    11 Common "Roller Skates", "speed", 0x4fd1ff, x 3;
        "Brakes sold separately.";
        [+ "+25% speed", - "-10% health"];
        |s| { s.speed *= 1.25; s.max_hp *= 0.9; }

    12 Common "Spring Loaded", "spring", 0x8be35a, x 3;
        "Boing is a lifestyle.";
        [+ "+1 air jump", + "+30% jump height"];
        |s| { s.air_jumps += 1; s.jump_speed *= 1.15; }

    16 Common "Bubble Wrap", "armor", 0x9fb4d8, x 2;
        "Pop pop pop. Is that all you've got?";
        [+ "-18% damage taken", - "-8% speed"];
        |s| { s.damage_taken *= 0.82; s.speed *= 0.92; }

    17 Common "Scab Factory", "regen", 0x63d98b, x 3;
        "Don't pick at it.";
        [+ "+6 health per second after 3 s unhurt", - "-10% damage"];
        |s| { s.regen += 6.0; s.damage *= 0.9; }

    50 Common "Anvil Genes", "anvil", 0x8792a8, x 2;
        "Runs in the family. Sinks, too.";
        [+ "+80% weight: much harder to shove", + "+15% health", - "-15% jump height"];
        |s| { s.density *= 1.8; s.max_hp *= 1.15; s.jump_speed *= 0.92; }

    13 Uncommon "Pocket Edition", "shrink", 0xffa1e0, x 3;
        "Same attitude, less target.";
        [+ "-25% size", + "+10% speed", - "-20% health"];
        |s| { s.radius *= 0.75; s.speed *= 1.1; s.max_hp *= 0.8; s.density *= 1.3; }

    29 Uncommon "Hedgehog Hug", "thorns", 0xc98a4b, x 2;
        "Free cuddles, small print applies.";
        [+ "Attackers take 30% of what they deal", - "-8% speed"];
        |s| { s.thorns += 0.3; s.speed *= 0.92; }

    30 Uncommon "Do Not Disturb", "shield", 0x6fc3ff, x 2;
        "Reloading. Please hold.";
        [+ "Reloading grants a 20 health shield", - "+20% reload time"];
        |s| { s.reload_shield += 20.0; s.reload_time *= 1.2; }

    31 Uncommon "Grudge", "rage", 0xff4545, x 2;
        "It is going to hold this against you.";
        [+ "+45% damage and fire rate below 40% health"];
        |s| { s.rage += 0.45; }

    42 Uncommon "Dandelion", "feather", 0xf4f1c9, x 1;
        "Hold jump to drift. Make a wish.";
        [+ "Hold jump to glide", + "+1 air jump", - "-10% weight"];
        |s| { s.glide = true; s.air_jumps += 1; s.density *= 0.9; }

    48 Uncommon "Meteor Habit", "slam", 0xff8a3a, x 3;
        "Hold down. Way down.";
        [+ "Slamming the ground deals up to 40 damage around you", + "+10% health"];
        |s| { s.slam_damage += 40.0; s.max_hp *= 1.1; }

    35 Uncommon "Parting Gift", "skull", 0xd06bff, x 2;
        "You really shouldn't have.";
        [+ "Explode for 65 damage when you die", + "+10% health"];
        |s| { s.death_blast += 65.0; s.max_hp *= 1.1; }

    4 Rare "Moon Boots", "moon", 0x9d8cff, x 2;
        "Gravity becomes more of a suggestion.";
        [+ "-40% gravity", + "+1 air jump"];
        |s| { s.gravity_scale *= 0.6; s.air_jumps += 1; s.jump_speed *= 0.95; }

    47 Rare "Spare Self", "life", 0xffe27a, x 2;
        "Keep one in the cupboard.";
        [+ "Survive one lethal hit per round at 25% health", - "-20% health"];
        |s| { s.extra_lives += 1; s.max_hp *= 0.8; }

    54 Common "Sticky Socks", "socks", 0x7fd18c, x 1;
        "Unwashed since the last tournament.";
        [+ "Push against a wall to hang on to it", + "+20% jump height"];
        |s| { s.wall_cling = true; s.jump_speed *= 1.0955; }

    55 Common "Stubborn Streak", "tree", 0x7a9c59, x 2;
        "Was told to move. Did not move.";
        [+ "Shoves, blasts, wind and wells push you 45% less", + "+10% health"];
        |s| { s.sturdy = 1.0 - (1.0 - s.sturdy) * 0.55; s.max_hp *= 1.1; }

    56 Common "Tourist Trap", "suitcase", 0xffb86b, x 2;
        "You have to see everything at least once.";
        [+ "Bounce pads and portals heal you by 15", + "+10% speed", + "+10% health"];
        |s| { s.travel_heal += 15.0; s.speed *= 1.1; s.max_hp *= 1.1; }

    57 Uncommon "Battering Lamb", "ramming", 0xe8dcc8, x 2;
        "Fluffy at rest. Not at rest.";
        [+ "Ramming somebody at full tilt deals 40 damage", + "+15% speed", + "+10% weight"];
        |s| { s.ram += 40.0; s.speed *= 1.15; s.density *= 1.1; }

    58 Uncommon "Bad Landing", "stomp", 0xd98cff, x 2;
        "Their head broke your fall. And vice versa.";
        [+ "Landing on somebody deals up to 45 damage", + "You bounce off them", + "+25% jump height"];
        |s| { s.stomp += 45.0; s.jump_speed *= 1.118; }

    59 Uncommon "Pet Moon", "orbit", 0xc9c3e6, x 3;
        "House-trained. Mostly.";
        [+ "+1 small moon that circles you and eats bullets"];
        |s| { s.moons += 1; }

    // ---- gun ----
    5 Common "Espresso Shot", "bolt", 0xc58b5a, x 3;
        "Can't sleep, shooting.";
        [+ "+45% fire rate", - "-15% damage"];
        |s| { s.fire_interval /= 1.45; s.damage *= 0.85; }

    6 Common "Deep Pockets", "magazine", 0xe0b04c, x 3;
        "Mostly bullets, some lint.";
        [+ "+4 ammo", - "+10% reload time"];
        |s| { s.magazine += 4; s.reload_time *= 1.1; }

    7 Common "Greasy Fingers", "reload", 0xffd66b, x 3;
        "It practically slides in.";
        [+ "-35% reload time", - "Slightly wider aim"];
        |s| { s.reload_time *= 0.65; s.spread += 0.025; }

    19 Common "Kickback", "recoil", 0xff9d5c, x 2;
        "The gun is now mostly an engine.";
        [+ "Massive recoil: shoot down to fly", + "+20% damage", - "Massive recoil"];
        |s| { s.recoil = s.recoil * 1.8 + 3.0; s.damage *= 1.2; }

    3 Uncommon "Gravel Mouth", "scatter", 0xffb03a, x 1;
        "Why spit one when you can spit five?";
        [+ "+4 pellets", - "-75% damage each", - "Wide spread"];
        |s| {
            s.pellets += 4;
            s.damage *= 0.25;
            s.spread += 0.18;
            s.recoil *= 1.5;
            s.knockback *= 0.55;
        }

    20 Uncommon "Hiccups", "burst", 0xffcf5c, x 2;
        "Excuse m- excuse m- excuse me.";
        [+ "+2 free follow-up shots per trigger pull", - "-55% damage", - "-30% fire rate"];
        |s| { s.burst += 2; s.damage *= 0.45; s.fire_interval /= 0.7; }

    32 Uncommon "Last Word", "hourglass", 0xffb3a1, x 2;
        "And another thing!";
        [+ "Last bullet deals +150% damage", - "-1 ammo"];
        |s| { s.last_shot += 1.5; s.magazine = s.magazine.saturating_sub(1); }

    45 Rare "Souffle", "glass", 0xffe9c7, x 2;
        "Magnificent. Do not touch it.";
        [+ "+80% damage", - "-40% health"];
        |s| { s.damage *= 1.8; s.max_hp *= 0.6; }

    40 Rare "Garden Hose", "bullet", 0x4fe0a5, x 1;
        "Accuracy by volume.";
        [+ "x3 fire rate", + "+18 ammo", - "-60% damage", - "Wild spread"];
        |s| {
            s.fire_interval /= 3.0;
            s.magazine += 18;
            s.damage *= 0.4;
            s.spread += 0.1;
            s.recoil *= 0.5;
            s.knockback *= 0.5;
            s.bullet_radius *= 0.85;
        }

    43 Rare "The Big One", "grow", 0xff5a36, x 1;
        "One bullet. It has a name. It is Gary.";
        [
            + "x3 damage", + "x2.2 bullet size", + "x3 knockback", - "-60% fire rate",
            - "Third of the ammo"
        ];
        |s| {
            s.damage *= 3.0;
            s.bullet_radius *= 2.2;
            s.knockback *= 3.0;
            s.recoil *= 2.5;
            s.fire_interval *= 2.5;
            s.magazine = s.magazine.div_ceil(3);
            s.bullet_speed *= 0.8;
        }

    60 Common "Deep Breath", "yawn", 0x9ad0ff, x 2;
        "In. Hold. Hold. Hold. Out.";
        [+ "First shot after 1.2 s without shooting: +90% damage"];
        |s| { s.rested_shot += 0.9; }

    61 Common "Running Start", "comet", 0xff8f6b, x 2;
        "Physics teachers hate this one bullet.";
        [+ "Up to +60% damage while moving fast", - "-10% damage"];
        |s| { s.momentum += 0.6; s.damage *= 0.9; }

    62 Uncommon "Potholes", "landmine", 0xb0a08c, x 2;
        "The council has been informed.";
        [+ "Reloading leaves a mine behind (40 damage, at most 3)", - "+10% reload time"];
        |s| { s.mine += 40.0; s.reload_time *= 1.1; }

    // ---- bullets ----
    2 Common "Rubber Rounds", "bounce", 0x7be36b, x 4;
        "Miss first, hit later.";
        [+ "+2 bullet bounces", - "-5% damage"];
        |s| { s.bounces += 2; s.damage *= 0.95; }

    9 Common "Lead Dumplings", "bullet", 0x9a9fb5, x 3;
        "Dense. Filling. Served hot.";
        [+ "+40% damage", + "+50% bullet size", - "-25% bullet speed", - "Bullets drop"];
        |s| {
            s.damage *= 1.4;
            s.bullet_radius *= 1.5;
            s.bullet_speed *= 0.75;
            s.bullet_gravity += 0.2;
        }

    10 Common "Slingshot Spine", "ruler", 0x7fd4c1, x 2;
        "Posture is everything.";
        [+ "+45% bullet speed", + "Flatter shots", - "+20% recoil"];
        |s| { s.bullet_speed *= 1.45; s.bullet_gravity *= 0.3; s.recoil *= 1.2; }

    18 Common "Shove Off", "fist", 0xffa94d, x 3;
        "Personal space, enforced.";
        [+ "+90% knockback", - "+20% recoil"];
        |s| { s.knockback *= 1.9; s.recoil *= 1.2; }

    51 Common "Forklift Licence", "crate", 0xd9a066, x 2;
        "Fully certified to throw furniture.";
        [+ "Bullets shove props 2.5x harder", + "Your flying props deal +75% damage"];
        |s| { s.prop_force *= 2.5; s.crush += 0.75; }

    8 Uncommon "Hot Sauce", "flame", 0xff5b2e, x 3;
        "Goes on everything. Everything.";
        [+ "Hits burn for 18 damage over 3 s", - "-15% damage"];
        |s| { s.burn += 18.0; s.damage *= 0.85; }

    26 Uncommon "Swamp Water", "poison", 0x8fce3c, x 3;
        "Locally sourced. Do not ask where.";
        [+ "Hits deal 70% again as poison over 4 s", - "-20% damage"];
        |s| { s.poison += 0.7; s.damage *= 0.8; }

    27 Uncommon "Brain Freeze", "snow", 0x9be7ff, x 2;
        "You drank it too fast.";
        [+ "Hits slow by 35% for 1.5 s", - "-10% damage"];
        |s| { s.slow = 1.0 - (1.0 - s.slow) * 0.65; s.damage *= 0.9; }

    21 Uncommon "Popcorn", "bomb", 0xffc93a, x 3;
        "Every kernel, every time.";
        [+ "Bullets explode (1.8 m; +0.8 m per extra copy)", - "-10% fire rate"];
        |s| {
            s.explosive_radius = if s.explosive_radius > 0.0 { s.explosive_radius + 0.8 } else { 1.8 };
            s.explosive_damage += 0.45;
            s.fire_interval *= 1.11;
        }

    22 Uncommon "Nosy Bullets", "homing", 0xff6fc2, x 3;
        "They just want to know what you're up to.";
        [+ "Bullets steer towards enemies", - "-20% bullet speed", - "-20% damage"];
        |s| { s.homing += 2.0; s.bullet_speed *= 0.8; s.damage *= 0.8; }

    23 Uncommon "Skewer", "pierce", 0xd8e0ea, x 2;
        "Best served in rows.";
        [+ "Bullets pass through 2 more bodies", + "+15% bullet speed", - "-20% damage"];
        |s| { s.pierce += 2; s.bullet_speed *= 1.15; s.damage *= 0.8; }

    25 Uncommon "Chewed Gum", "gum", 0xff8fc8, x 2;
        "Found under a desk. Still ticking.";
        [
            + "Bullets stick, then blow up after 0.6 s",
            + "2.2 m blast (+0.7 m per extra copy)",
            + "Other effects of hits wait for that",
            - "-10% bullet speed"
        ];
        |s| {
            s.sticky_time = 0.6;
            s.explosive_radius = if s.explosive_radius > 0.0 { s.explosive_radius + 0.7 } else { 2.2 };
            s.explosive_damage += 1.4;
            s.bullet_speed *= 0.9;
        }

    28 Uncommon "Mosquito Mode", "leech", 0xe0426f, x 3;
        "Bzzzz. Thank you for your donation.";
        [+ "Heal for 30% of damage dealt", - "-10% health"];
        |s| { s.lifesteal += 0.3; s.max_hp *= 0.9; }

    33 Uncommon "Long Haul", "ruler", 0x7aa7ff, x 2;
        "Bullets that have seen the world.";
        [+ "+7% damage per metre flown (max +150%)", - "-20% damage up close"];
        |s| { s.distance_damage += 0.07; s.damage *= 0.8; }

    34 Uncommon "Cranky Ricochet", "bounce", 0xffe05c, x 3;
        "Angrier every time it hits a wall.";
        [+ "+1 bounce", + "+45% damage per bounce", - "-10% damage"];
        |s| { s.bounces += 1; s.bounce_damage += 0.45; s.damage *= 0.9; }

    49 Uncommon "Homesick", "boomerang", 0x5be0d0, x 1;
        "They always come back. Mind your head.";
        [+ "Bullets return to you", + "Bullets pass through 2 more bodies", - "-15% bullet speed", - "-15% damage"];
        |s| { s.boomerang = true; s.pierce += 2; s.bullet_speed *= 0.85; s.damage *= 0.85; }

    24 Rare "Mitosis", "split", 0xb6f05a, x 2;
        "Biology homework, weaponised.";
        [+ "Bullets split into 3 half-strength bits on impact", - "-15% damage"];
        |s| { s.split += 3; s.damage *= 0.85; }

    46 Rare "Doorknob Zap", "bolt", 0xfff06b, x 1;
        "Socks on carpet, but forever.";
        [+ "Hits stun for 0.35 s", - "-15% fire rate"];
        |s| { s.stun = 0.35; s.fire_interval *= 1.18; }

    63 Common "Fish Story", "fish", 0x6fb8ff, x 2;
        "And every time it was THIS big.";
        [+ "Bullets grow 15% per metre flown (up to x3)", - "-10% bullet speed"];
        |s| { s.swell += 0.15; s.bullet_speed *= 0.9; }

    64 Common "Contrary Rounds", "balloon", 0xff7a9c, x 1;
        "Gravity said down. They took that personally.";
        [+ "+25% damage", - "Bullets fall upwards"];
        |s| { s.damage *= 1.25; s.bullet_gravity -= 0.45; }

    65 Uncommon "Second Opinion", "cue", 0x4fd18a, x 2;
        "The first wall was wrong about you.";
        [+ "+1 bounce", + "After a bounce, bullets fly straight at an enemy", - "-10% damage"];
        |s| { s.bounces += 1; s.seeking = true; s.damage *= 0.9; }

    66 Uncommon "Loose Fuse", "fuse", 0xff6a3d, x 2;
        "Everything is a bomb if you believe in it.";
        [+ "Props you shoot blow up for 50 damage after 0.8 s", + "+10% fire rate"];
        |s| { s.prop_fuse += 50.0; s.fire_interval /= 1.1; }

    67 Uncommon "Sinkhole", "well", 0x8a6bff, x 2;
        "Mind the gap. The gap minds you.";
        [+ "Impacts leave a well that pulls others in for 0.9 s", - "-10% damage"];
        |s| { s.well += 0.9; s.damage *= 0.9; }

    68 Uncommon "Frog Tongue", "hook", 0xff6f91, x 1;
        "Thip.";
        [+ "Bullets yank you to what they hit, and victims to you", + "+15% fire rate"];
        |s| { s.tether = 12.0; s.fire_interval /= 1.15; }

    69 Rare "Swap Meet", "swap", 0x59e0c5, x 1;
        "One slightly used position, no refunds.";
        [+ "Hits make you trade places with the victim", + "+10% damage"];
        |s| { s.swap = true; s.damage *= 1.1; }

    70 Rare "Tunnel Vision", "ghost", 0xd5d9f2, x 1;
        "Walls are a matter of opinion.";
        [+ "Bullets fly through walls", - "-15% damage", - "-15% bullet speed"];
        |s| { s.ghost = true; s.damage *= 0.85; s.bullet_speed *= 0.85; }

    // ---- pulse ----
    14 Common "Big Breath", "pulse", 0x6fe0ff, x 3;
        "In through the nose, out through everyone.";
        [+ "+35% pulse size", + "+35% pulse force", - "+10% pulse cooldown"];
        |s| { s.pulse_radius *= 1.35; s.pulse_strength *= 1.35; s.pulse_cooldown *= 1.1; }

    15 Common "Quick Exhale", "pulse", 0xa7f0ff, x 3;
        "Huff. Puff. Repeat.";
        [+ "-35% pulse cooldown"];
        |s| { s.pulse_cooldown *= 0.65; }

    36 Uncommon "Backhand", "fist", 0xffd23f, x 2;
        "Return to sender, with interest.";
        [
            + "Pulse deals 20 damage", + "Deflected bullets hit +75% harder and go where you aim",
            - "+10% pulse cooldown"
        ];
        |s| { s.pulse_damage += 20.0; s.pulse_reflect += 0.75; s.pulse_cooldown *= 1.1; }

    37 Uncommon "Undertow", "magnet", 0x5a7bff, x 1;
        "Come closer. Closer. Perfect.";
        [+ "Pulse pulls instead of pushing", + "Pulse deals 25 damage", + "+30% pulse size"];
        |s| { s.pulse_pull = true; s.pulse_damage += 25.0; s.pulse_radius *= 1.3; }

    52 Uncommon "Exhaust Pipe", "dash", 0xff7d4f, x 2;
        "Forward is just backward, aimed properly.";
        [+ "Pulse throws you towards the crosshair", + "-15% pulse cooldown"];
        |s| { s.pulse_dash = (s.pulse_dash + 6.0).max(18.0); s.pulse_cooldown *= 0.85; }

    53 Rare "Special Delivery", "crate", 0xc9834a, x 1;
        "Signature not required.";
        [+ "Pulse launches a crate at your crosshair", + "Your flying props deal +25% damage"];
        |s| { s.pulse_crate = true; s.crush += 0.25; }

    71 Uncommon "Double Take", "twin", 0x8ff0e0, x 1;
        "Wait. What? WHAT?";
        [+ "A second pulse while the first one recharges", - "It takes twice as long to come back"];
        |s| { s.spare_pulse = true; }

    72 Uncommon "Molasses", "honey", 0xd98a2b, x 2;
        "Everything in good time. A lot of time.";
        [+ "Pulse leaves a puddle of slow air for 2.5 s", + "Slows others and their bullets", + "+15% pulse size"];
        |s| { s.molasses += 2.5; s.pulse_radius *= 1.15; }

    73 Uncommon "Understudy", "decoy", 0xffd1a6, x 2;
        "Knows all your lines. Bursts into tears.";
        [+ "Pulse leaves a decoy that stops a bullet and blows up", + "The blast deals 35 damage"];
        |s| { s.decoy += 35.0; }

    // ---- kills and odds and ends ----
    38 Uncommon "Snack Break", "trophy", 0xffa07a, x 2;
        "Defeat tastes like chicken.";
        [+ "Kills heal 40% health", + "Kills refill your ammo"];
        |s| { s.kill_heal += 0.4; s.kill_reload = true; }

    39 Uncommon "Victory Lap", "boot", 0xffe24a, x 2;
        "Somebody play the music.";
        [+ "Kills grant 4 s of +30% speed, damage and fire rate"];
        |s| { s.kill_frenzy += 4.0; }

    44 Rare "Everything Bagel", "star", 0xf5d58a, x 2;
        "A bit of this, a bit of that, a lot of seeds.";
        [
            + "+15% health", + "+15% damage", + "+10% speed", + "+10% fire rate", + "+1 ammo",
            + "+10% pulse size"
        ];
        |s| {
            s.max_hp *= 1.15;
            s.damage *= 1.15;
            s.speed *= 1.1;
            s.fire_interval /= 1.1;
            s.magazine += 1;
            s.pulse_radius *= 1.1;
        }

    // ---- with friends, or without ----
    74 Common "Group Hug", "hug", 0xff9ec2, x 2;
        "Consent was implied.";
        [+ "Pulse gives you 12 health", + "Allies in range get three times that"];
        |s| { s.pulse_heal += 12.0; }
    75 Uncommon "Umbrella Policy", "umbrella", 0x8fb8ff, x 2;
        "Covers everything except acts of you.";
        [+ "Pulse shields you against 16 damage", + "Allies in range as well"];
        |s| { s.pulse_shield += 16.0; }
    76 Common "Tow Rope", "rope", 0xd9b26f, x 2;
        "Attached to the nearest mistake.";
        [+ "Pulse reels you in to the nearest ally or loose thing", + "-20% pulse cooldown"];
        |s| { s.pulse_tow += 14.0; s.pulse_cooldown *= 0.8; }
    77 Uncommon "Campfire Stories", "campfire", 0xffa04d, x 2;
        "And then the crate said: I AM the floor.";
        [+ "Regain 2.5 health per second, always", + "Allies within 4 m get three times that"];
        |s| { s.aura += 2.5; }
    78 Common "Get Well Card", "envelope", 0xffc9d6, x 2;
        "Signed by everyone. Delivered at speed.";
        [+ "+20% damage", + "Bullets give allies 15 health instead"];
        |s| { s.damage *= 1.2; s.ally_heal += 15.0; }

    // ---- when and how one shoots ----
    79 Common "Air Mail", "plane", 0x9fd8ff, x 2;
        "No signature required on landing.";
        [+ "+40% damage for shots fired in mid-air"];
        |s| { s.air_damage += 0.4; }
    80 Common "Couch Cannon", "couch", 0xb58cff, x 2;
        "Peak performance, horizontally.";
        [+ "+60% damage for shots fired standing still"];
        |s| { s.still_damage += 0.6; }
    81 Common "Mullet", "mullet", 0xc98a5a, x 2;
        "Business in front, bullets in the back.";
        [+ "+1 bullet out of the back of your gun", + "+15% damage", + "-50% recoil"];
        |s| { s.back_shots += 1; s.damage *= 1.15; s.recoil *= 0.5; }
    82 Common "Drunk Bee", "bee", 0xffd23f, x 2;
        "It knows where it is going. Roughly.";
        [+ "+35% damage", + "+30% bullet size", - "Bullets weave about"];
        |s| { s.damage *= 1.35; s.bullet_radius *= 1.3; s.wobble += 5.0; }
    83 Uncommon "Cow Launcher", "cow", 0xf2ece0, x 2;
        "The cows are fine. The cows are up there.";
        [+ "Hits throw people upwards at 6 m/s", + "+15% damage"];
        |s| { s.lift += 6.0; s.damage *= 1.15; }
    84 Uncommon "Butterfingers", "butter", 0xffe58a, x 2;
        "Theirs, not yours. For once.";
        [+ "Hits knock 1 bullet out of their gun", + "+10% damage"];
        |s| { s.fumble += 1; s.damage *= 1.1; }
    85 Uncommon "Pickpocket", "pocket", 0x7fb2a0, x 1;
        "It was falling out anyway.";
        [+ "Hits put a bullet back into your gun", + "+1 ammo"];
        |s| { s.pickpocket = true; s.magazine = s.magazine.saturating_add(1); }
    86 Common "Demolition Permit", "wreck", 0xff8a3d, x 2;
        "Stamped, dated, on fire.";
        [+ "x3 damage to props and breakable blocks", + "+15% damage"];
        |s| { s.wreck *= 3.0; s.damage *= 1.15; }
    87 Common "Welding Mask", "mask", 0x8d9bb5, x 2;
        "Now you can stare at it.";
        [+ "-50% damage from lava, saws, spikes and lasers", + "+20% health"];
        |s| { s.hazard_taken *= 0.5; s.max_hp *= 1.2; }
    88 Common "Tin Foil Hat", "foil", 0xc9d3e6, x 1;
        "They laughed. Then the magnets came on.";
        [+ "Wind, magnets and odd gravity leave you alone", + "+25% health"];
        |s| { s.aloof = true; s.max_hp *= 1.25; }
    89 Uncommon "Frequent Flyer", "ticket", 0x6fd0e8, x 2;
        "Your seat is also a flotation cannon.";
        [
            + "Pads, portals and cannons fill your gun",
            + "They also give you 2.5 s of fury",
            + "+15% speed"
        ];
        |s| { s.travel_frenzy += 2.5; s.speed *= 1.15; }

    // ---- bad ideas ----
    90 Rare "Coin Flip", "coin", 0xffd700, x 1;
        "Heads you win. Tails, also somebody wins.";
        [+ "Half of your shots do 2.4 times the damage", - "The other half does a fifth"];
        |s| { s.gamble += 1.4; }
    91 Rare "Self-Checkout", "cart", 0xff6b6b, x 2;
        "Unexpected organ in the bagging area.";
        [+ "+80% damage", - "Every shot costs you 3 health"];
        |s| { s.damage *= 1.8; s.toll += 3.0; }

    // ---- tricks ----
    92 Uncommon "Drum Solo", "drum", 0xe86f9e, x 1;
        "Nobody asked. Everybody ducked.";
        [+ "Pulse fills your gun", + "-10% pulse cooldown"];
        |s| { s.pulse_reload = true; s.pulse_cooldown *= 0.9; }
    93 Uncommon "Static Cling", "cling", 0xa5b8ff, x 2;
        "Shocking what sticks to people.";
        [+ "Hits jump to somebody close for 40% of the damage", + "+10% damage"];
        |s| { s.arc += 0.4; s.damage *= 1.1; }
    94 Uncommon "Sticky Note", "note", 0xfff07a, x 2;
        "KICK ME, but in nice handwriting.";
        [+ "Whoever you hit takes 25% more damage for 3 s", + "From everybody"];
        |s| { s.mark += 0.25; }
    95 Common "Cactus Hug", "cactus", 0x6fbf5a, x 2;
        "Free hugs. No refunds.";
        [+ "Touching somebody does 18 damage", + "+15% health"];
        |s| { s.prickle += 18.0; s.max_hp *= 1.15; }
    96 Common "Late Bloomer", "flower", 0xff8fd8, x 1;
        "Give it a minute. Then duck.";
        [+ "+50% damage", + "Bullets keep speeding up", - "-35% bullet speed"];
        |s| { s.damage *= 1.5; s.accelerate += 1.6; s.bullet_speed *= 0.65; }
    97 Common "Opening Act", "curtain", 0xd94f5c, x 2;
        "The rest of the show is just reloading.";
        [+ "+90% damage for the first bullet in the magazine"];
        |s| { s.first_shot += 0.9; }
    98 Uncommon "Cold Shoulder", "penguin", 0x9fe8ff, x 2;
        "It is not you. It is also you.";
        [+ "Pulse slows whoever it hits by 35%", + "+20% pulse size"];
        |s| { s.pulse_chill += 0.35; s.pulse_radius *= 1.2; }
    99 Uncommon "Wet Soap", "soap", 0xbfe6ff, x 2;
        "Clean getaway. Very clean.";
        [+ "15% of bullets slide right off you"];
        |s| { s.slippery += 0.15; }
    100 Common "Old Score", "ledger", 0xc7a27c, x 2;
        "Kept in a little book. In pen.";
        [+ "+45% damage to whoever last hurt you"];
        |s| { s.grudge += 0.45; }
    101 Common "Low Blow", "shoe", 0xe0785a, x 2;
        "Technically still inside the rules.";
        [+ "+50% damage to anybody below 40% health"];
        |s| { s.finisher += 0.5; }
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_well_formed() {
        let mut ids: Vec<_> = CARDS.iter().map(|c| c.id).collect();
        let mut names: Vec<_> = CARDS.iter().map(|c| c.name).collect();
        ids.sort();
        ids.dedup();
        names.sort();
        names.dedup();
        assert_eq!((ids.len(), names.len()), (CARDS.len(), CARDS.len()));
        assert!(CARDS.len() >= 40);
        for c in CARDS {
            assert!(!c.description.is_empty() && c.description.len() < 60, "{}", c.name);
            assert!(!c.lines.is_empty() && c.lines.len() <= 6, "{}", c.name);
            assert!(c.lines.iter().any(|l| l.1), "{} has no upside", c.name);
            assert!(c.lines.iter().all(|l| !l.0.is_empty() && l.0.len() < 64), "{}", c.name);
            assert!((1..=4).contains(&c.max_stacks), "{}", c.name);
            assert!(c.color <= 0xffffff && c.name.is_ascii(), "{}", c.name);
            assert!(ICONS.contains(&c.icon), "{}: {}", c.name, c.icon);
        }
        for icon in ICONS {
            assert!(CARDS.iter().any(|c| c.icon == *icon), "unused icon {icon}");
        }
        for r in [Rarity::Common, Rarity::Uncommon, Rarity::Rare] {
            assert!(CARDS.iter().filter(|c| c.rarity == r).count() >= 8);
        }
    }

    #[test]
    fn every_card_does_something_at_every_stack() {
        for c in CARDS {
            let mut owned = vec![];
            let mut before = Stats::default();
            for n in 1..=c.max_stacks {
                owned.push(c.id);
                let after = Stats::from_cards(&owned);
                assert_ne!(before, after, "{} x{n}", c.name);
                before = after;
            }
        }
    }

    /// A copy that a limit makes worthless should not be on offer.
    #[test]
    fn no_copy_is_wasted() {
        let mut wasted = vec![];
        for c in CARDS {
            let mut raw = Stats::default();
            (0..c.max_stacks).for_each(|_| (c.apply)(&mut raw));
            let mut limited = raw.clone();
            limited.sanitize();
            raw.bullet_kind = limited.bullet_kind;
            if raw != limited {
                wasted.push(c.name);
            }
        }
        assert!(wasted.is_empty(), "{wasted:?}");
    }

    #[test]
    fn any_pile_of_cards_is_sane() {
        let in_order: Vec<CardId> =
            CARDS.iter().flat_map(|c| vec![c.id; c.max_stacks as usize]).collect();
        let mut reversed = in_order.clone();
        reversed.reverse();
        let single = CARDS.iter().map(|c| vec![c.id; c.max_stacks as usize]);
        for pile in single.chain([in_order, reversed]) {
            let s = Stats::from_cards(&pile);
            let mut again = s.clone();
            again.sanitize();
            assert_eq!(s, again);
            assert!(s.max_hp >= 15.0 && s.damage >= 1.0 && s.magazine >= 1, "{pile:?}");
            assert!(s.radius >= 0.21 && s.speed >= 4.0 && s.pellets >= 1, "{pile:?}");
        }
    }

    #[test]
    fn stacks_and_ignores_unknown() {
        let s = Stats::from_cards(&[CardId(2), CardId(2), CardId(9999)]);
        assert_eq!(s.bounces, 4);
        assert_eq!(s.max_hp, Stats::default().max_hp);
    }
}
