//! What the rules of a room are called. Free of Godot types.

use tumblefire_core::protocol::*;

pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "Last Blob Standing",
        Mode::KingOfTheHill => "King of the Hill",
        Mode::HotPotato => "Hot Potato",
        Mode::Stock => "Stock",
    }
}
pub fn mode_icon(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "skull",
        Mode::KingOfTheHill => "crown",
        Mode::HotPotato => "bomb",
        Mode::Stock => "heart",
    }
}
/// For the page where one is chosen.
pub fn mode_about(mode: Mode) -> &'static str {
    match mode {
        Mode::LastStanding => "Knock everybody out. The last one in one piece wins the round.",
        Mode::KingOfTheHill => "Be alone on the hill long enough. You come back when you go down.",
        Mode::HotPotato => "Touch somebody to pass the bomb. Guns only push.",
        Mode::Stock => "Everybody has a few lives. Outlast the others.",
    }
}

pub struct Twist {
    #[allow(dead_code)] // for whoever sets up a room
    pub flag: Mutators,
    pub name: &'static str,
    pub about: &'static str,
    pub icon: &'static str,
}

pub const TWISTS: [Twist; 10] = [
    Twist {
        flag: Mutators::HEAD_START,
        name: "Head Start",
        about: "Everybody begins with three random cards.",
        icon: "plus",
    },
    Twist {
        flag: Mutators::SAME_FOR_ALL,
        name: "Same for All",
        about: "One random card before each round, the same for everybody.",
        icon: "twin",
    },
    Twist {
        flag: Mutators::DOUBLE_PICKS,
        name: "Double Picks",
        about: "Choose two cards after a round instead of one.",
        icon: "cards",
    },
    Twist {
        flag: Mutators::WINNER_PICKS,
        name: "Winner Picks",
        about: "The winner of a round chooses a card, too.",
        icon: "trophy",
    },
    Twist {
        flag: Mutators::MUSICAL_CARDS,
        name: "Musical Cards",
        about: "Before each round, everybody passes a card on.",
        icon: "swap",
    },
    Twist {
        flag: Mutators::LOW_GRAVITY,
        name: "Low Gravity",
        about: "Blobs and bullets float.",
        icon: "moon",
    },
    Twist {
        flag: Mutators::RUSH,
        name: "Rush",
        about: "The arena closes in after a few seconds.",
        icon: "hourglass",
    },
    Twist {
        flag: Mutators::ONE_HIT,
        name: "One Hit",
        about: "Any hit is the last.",
        icon: "skull",
    },
    Twist { flag: Mutators::GIANTS, name: "Giants", about: "Everybody is huge.", icon: "grow" },
    Twist {
        flag: Mutators::BIG_SHOVES,
        name: "Big Shoves",
        about: "Recoil, bullets and pulses push much harder.",
        icon: "fist",
    },
];
