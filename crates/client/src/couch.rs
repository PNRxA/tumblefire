//! Who plays on this machine, with what, and how each of them is doing with the room. Free of
//! Godot types.
//!
//! There are four seats. Everybody on the couch has one, along with a device; whoever has none
//! joins by pressing a button. Each seat has a connection of its own to the room, so to the
//! server they are ordinary players; see [`crate::session`].
//!
//! While only one person plays, their device is not set in stone: it is the one they used first,
//! or use to walk through the menus.

use crate::app::sentence;
use tumblefire_core::protocol::ErrorCode;

pub const SEATS: usize = 4;
/// How long somebody without a controller stays in the game, in seconds.
const GRACE: f64 = 20.0;
/// How long to hold the button for leaving, and from when on that is shown.
const LEAVE_SECONDS: f64 = 1.2;
const LEAVE_SHOWN: f64 = 0.35;
/// Seconds between attempts to get back in, and how many there are.
const RETRY_SECONDS: f64 = 1.5;
const RETRIES: u32 = 6;
/// There is not much room for what a server says.
const WORDS: usize = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Device {
    /// And mouse.
    Keyboard,
    /// By Godot's number.
    Pad(i32),
}

/// How a seat's connection is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    /// Wants one, if there is a game.
    #[default]
    Out,
    Connecting,
    In,
    /// Lost it; the next attempt is in this many seconds.
    Waiting(f64),
    /// The room does not want them, for this reason. They can ask again.
    Refused(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    pub device: Device,
    /// Seconds until a player whose controller is gone is taken out.
    pub lost: Option<f64>,
    pub status: Status,
    /// Failed attempts in a row.
    tries: u32,
    /// Seconds for which the button for leaving has been held.
    held: Option<f64>,
}

impl Seat {
    fn new(device: Device) -> Self {
        Self { device, lost: None, status: Status::Out, tries: 0, held: None }
    }
    /// How far they are with leaving, once that is clearly what they are doing.
    pub fn leaving(&self) -> f64 {
        let held = self.held.unwrap_or(0.0);
        if held > LEAVE_SHOWN { (held / LEAVE_SECONDS).min(1.0) } else { 0.0 }
    }
}

/// What a button means to somebody who does not play yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// A, Start, or Enter.
    Join,
    /// The d-pad.
    Steer,
    /// Any other key, button or click.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Some menu without a game behind it.
    Menu,
    Fight,
    /// A page on top of the game.
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing special: it is for the game or the interface.
    Use,
    /// Is somebody new.
    Joined(usize),
    /// Has taken over a seat whose device was gone, or not settled yet.
    Took(usize),
    /// Tries again to get into the room.
    Again(usize),
    /// Would like to join, but there is no seat left.
    Full,
    /// Is for nobody.
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The controller is gone.
    Lost(usize),
    /// It is back.
    Found(usize),
    /// Has left, with or without meaning to.
    Left(usize),
}

pub struct Couch {
    seats: [Option<Seat>; SEATS],
    /// Somebody has touched the device of the first seat, so it is really theirs.
    claimed: bool,
    /// What the only player used before the current device.
    before: Option<Device>,
}

impl Default for Couch {
    fn default() -> Self {
        let seats = [Some(Seat::new(Device::Keyboard)), None, None, None];
        Self { seats, claimed: false, before: None }
    }
}

impl Couch {
    // ---------------------------------------------------------------- queries

    pub fn seats(&self) -> impl Iterator<Item = (usize, &Seat)> {
        self.seats.iter().enumerate().filter_map(|(i, s)| Some((i, s.as_ref()?)))
    }
    pub fn seat(&self, slot: usize) -> Option<&Seat> {
        self.seats.get(slot)?.as_ref()
    }
    pub fn count(&self) -> usize {
        self.seats().count()
    }
    pub fn solo(&self) -> bool {
        self.count() == 1
    }
    /// There always is somebody.
    pub fn first(&self) -> usize {
        self.seats().next().map_or(0, |s| s.0)
    }
    pub fn slot_of(&self, device: Device) -> Option<usize> {
        self.seats().find(|(_, s)| s.device == device).map(|s| s.0)
    }
    fn count_with_device(&self) -> usize {
        self.seats().filter(|(_, s)| s.lost.is_none()).count()
    }

    // ---------------------------------------------------------------- coming and going

    /// From now on, unknown devices are other people.
    pub fn claim(&mut self) {
        self.claimed = true;
    }

    pub fn join(&mut self, device: Device) -> Option<usize> {
        if self.slot_of(device).is_some() {
            return None;
        }
        let slot = self.seats.iter().position(Option::is_none)?;
        self.seats[slot] = Some(Seat::new(device));
        Some(slot)
    }

    /// The last one stays: somebody has to be there.
    pub fn leave(&mut self, slot: usize) -> bool {
        let ok = self.count() > 1 && self.seat(slot).is_some();
        if ok {
            self.seats[slot] = None;
            self.claimed = true;
        }
        ok
    }

    fn give(&mut self, slot: usize, device: Device) -> Outcome {
        let seat = self.seats[slot].as_mut().expect("somebody sits there");
        self.before = (self.claimed && seat.lost.is_none()).then_some(seat.device);
        (seat.device, seat.lost, seat.held) = (device, None, None);
        self.claimed = true;
        Outcome::Took(slot)
    }

    /// Somebody clicked on a free seat, which only a mouse can do. To get there, it had to take
    /// over from the pad of the only player, who gets that back.
    pub fn add_keyboard(&mut self) -> Option<usize> {
        if self.solo()
            && self.slot_of(Device::Keyboard).is_some()
            && let Some(pad) = self.before.take()
        {
            self.give(self.first(), pad);
        }
        self.join(Device::Keyboard)
    }

    /// The only player goes on with another device.
    pub fn follow(&mut self, device: Device) {
        if self.solo() && self.slot_of(device).is_none() {
            self.give(self.first(), device);
        }
    }

    /// Somebody pressed something.
    pub fn press(&mut self, device: Device, press: Press, place: Place) -> Outcome {
        if let Some(slot) = self.slot_of(device) {
            self.claimed = true;
            let seat = self.seats[slot].as_mut().expect("just found");
            if press == Press::Join
                && place == Place::Fight
                && matches!(seat.status, Status::Refused(_))
            {
                (seat.status, seat.tries) = (Status::Out, 0);
                return Outcome::Again(slot);
            }
            return Outcome::Use;
        }
        let pad = matches!(device, Device::Pad(_));
        // Somebody is looking for a controller; this looks like one.
        let empty = self.seats().find(|(_, s)| s.lost.is_some()).map(|s| s.0);
        if let Some(slot) = empty
            && (pad || press == Press::Join || self.solo())
        {
            return self.give(slot, device);
        }
        if !self.claimed && self.solo() {
            let took = self.give(self.first(), device);
            // The first press of a pad only says which one it is.
            return if pad && press == Press::Join { took } else { Outcome::Use };
        }
        // Walking through the menus with something else.
        let walking = place != Place::Fight && (press == Press::Steer || !pad);
        if self.solo() && walking {
            self.give(self.first(), device);
            return Outcome::Use;
        }
        if press == Press::Join && (pad || place == Place::Fight) {
            return self.join(device).map_or(Outcome::Full, Outcome::Joined);
        }
        // The mouse can always be used on menus, whoever it belongs to.
        if pad || place == Place::Fight { Outcome::Ignore } else { Outcome::Use }
    }

    /// The button for leaving went down or up.
    pub fn hold(&mut self, device: Device, down: bool) {
        if let Some(seat) = self.slot_of(device).and_then(|s| self.seats[s].as_mut()) {
            seat.held = down.then_some(0.0);
        }
    }

    /// Passes time. `there` says whether a pad is connected.
    pub fn update(&mut self, dt: f64, there: impl Fn(i32) -> bool) -> Vec<Change> {
        let mut changes = vec![];
        for slot in 0..SEATS {
            let several = self.count() > 1;
            let others = self.count_with_device();
            let Some(seat) = &mut self.seats[slot] else { continue };
            let here = match seat.device {
                Device::Keyboard => true,
                Device::Pad(n) => there(n),
            };
            match (&mut seat.lost, here) {
                (Some(_), true) => {
                    seat.lost = None;
                    changes.push(Change::Found(slot));
                }
                (None, false) => {
                    (seat.lost, seat.held) = (Some(GRACE), None);
                    changes.push(Change::Lost(slot));
                }
                // With nobody else around there is nobody in whose way they are.
                (Some(left), false) if several && others > 0 => *left -= dt,
                _ => {}
            }
            if let Status::Waiting(left) = &mut seat.status {
                *left -= dt;
                if *left <= 0.0 {
                    seat.status = Status::Out;
                }
            }
            if let Some(held) = &mut seat.held {
                *held += dt;
            }
            let gone = seat.lost.is_some_and(|left| left <= 0.0)
                || seat.held.is_some_and(|held| held >= LEAVE_SECONDS);
            if gone && several {
                self.leave(slot);
                changes.push(Change::Left(slot));
            }
        }
        changes
    }

    // ---------------------------------------------------------------- connections

    /// A new game, or none: everybody starts from scratch.
    pub fn disconnect(&mut self) {
        for seat in self.seats.iter_mut().flatten() {
            (seat.status, seat.tries) = (Status::Out, 0);
        }
    }
    pub fn set_status(&mut self, slot: usize, status: Status) {
        if let Some(seat) = self.seats.get_mut(slot).and_then(Option::as_mut) {
            if status == Status::In {
                seat.tries = 0;
            }
            seat.status = status;
        }
    }
    /// Those who should be in the game and have not asked yet.
    pub fn waiting(&self) -> Vec<usize> {
        self.seats().filter(|(_, s)| s.status == Status::Out).map(|s| s.0).collect()
    }

    /// One of several connections ended; `why` if the server said so, and its words.
    pub fn dropped(&mut self, slot: usize, why: Option<(ErrorCode, &str)>) {
        let Some(seat) = self.seats.get_mut(slot).and_then(Option::as_mut) else { return };
        // It takes the server a moment to say why, and then to hang up.
        if matches!(seat.status, Status::Refused(_)) {
            return;
        }
        seat.tries += 1;
        let reason = match why {
            Some((ErrorCode::RoomFull, _)) => "The room is full".into(),
            Some((ErrorCode::ServerFull, _)) => "The server is full".into(),
            // There are many reasons, and some pass.
            Some((ErrorCode::Closed, words)) if !words.trim().is_empty() => {
                sentence(&words.chars().take(WORDS).collect::<String>())
            }
            Some((ErrorCode::RoomNotFound | ErrorCode::Closed, _)) => "The room is gone".into(),
            Some((ErrorCode::Kicked, _)) => "Removed from the room".into(),
            Some(_) => "The server said no".into(),
            None if seat.tries > RETRIES => "Lost the connection".into(),
            None => {
                seat.status = Status::Waiting(RETRY_SECONDS);
                return;
            }
        };
        seat.status = Status::Refused(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Device::{Keyboard, Pad};

    fn devices(c: &Couch) -> Vec<Option<Device>> {
        c.seats.iter().map(|s| s.as_ref().map(|s| s.device)).collect()
    }

    fn with_pads(n: i32) -> Couch {
        let mut c = Couch::default();
        c.claim();
        for i in 0..n {
            assert_eq!(c.press(Pad(i), Press::Join, Place::Menu), Outcome::Joined(i as usize + 1));
        }
        c
    }

    #[test]
    fn the_first_device_used_is_player_one() {
        let mut c = Couch::default();
        // The first press only wakes it up: it must not start a game.
        assert_eq!(c.press(Pad(3), Press::Join, Place::Menu), Outcome::Took(0));
        assert_eq!(c.press(Pad(3), Press::Join, Place::Menu), Outcome::Use);
        assert_eq!(devices(&c), [Some(Pad(3)), None, None, None]);
        assert_eq!(c.press(Pad(1), Press::Join, Place::Menu), Outcome::Joined(1));

        let mut c = Couch::default();
        assert_eq!(c.press(Keyboard, Press::Other, Place::Menu), Outcome::Use);
        assert_eq!(c.press(Pad(0), Press::Join, Place::Menu), Outcome::Joined(1));
    }

    #[test]
    fn a_single_player_can_change_devices_in_menus() {
        let mut c = with_pads(0);
        assert_eq!(c.press(Pad(0), Press::Other, Place::Menu), Outcome::Ignore);
        assert_eq!(c.press(Pad(0), Press::Steer, Place::Menu), Outcome::Use);
        assert_eq!(devices(&c)[0], Some(Pad(0)));
        // Not in the middle of a fight: that is somebody else.
        assert_eq!(c.press(Keyboard, Press::Other, Place::Fight), Outcome::Ignore);
        assert_eq!(c.press(Keyboard, Press::Other, Place::Page), Outcome::Use);
        assert_eq!(devices(&c)[0], Some(Keyboard));
        assert_eq!(c.press(Pad(0), Press::Steer, Place::Fight), Outcome::Ignore);
        assert_eq!(c.press(Pad(0), Press::Join, Place::Fight), Outcome::Joined(1));
        // With several people, everybody keeps theirs.
        assert_eq!(c.press(Pad(1), Press::Steer, Place::Menu), Outcome::Ignore);
        assert_eq!(devices(&c), [Some(Keyboard), Some(Pad(0)), None, None]);
    }

    #[test]
    fn the_keyboard_drops_in_too() {
        let mut c = Couch::default();
        c.press(Pad(0), Press::Join, Place::Menu);
        assert_eq!(c.press(Keyboard, Press::Join, Place::Fight), Outcome::Joined(1));
        assert_eq!(devices(&c), [Some(Pad(0)), Some(Keyboard), None, None]);
    }

    #[test]
    fn the_keyboard_joins_with_a_click() {
        let mut c = Couch::default();
        c.press(Pad(0), Press::Steer, Place::Menu);
        c.press(Keyboard, Press::Other, Place::Menu);
        assert_eq!(c.add_keyboard(), Some(1));
        assert_eq!(devices(&c), [Some(Pad(0)), Some(Keyboard), None, None]);
        assert_eq!(c.add_keyboard(), None);
        let mut c = with_pads(0);
        assert_eq!(c.add_keyboard(), None);
    }

    #[test]
    fn four_seats_and_their_numbers() {
        let mut c = with_pads(3);
        assert_eq!(c.press(Pad(7), Press::Join, Place::Fight), Outcome::Full);
        assert!(c.leave(1));
        assert_eq!(devices(&c), [Some(Keyboard), None, Some(Pad(1)), Some(Pad(2))]);
        assert_eq!(c.press(Pad(7), Press::Join, Place::Fight), Outcome::Joined(1));
        for slot in 0..3 {
            assert!(c.leave(slot));
        }
        assert!(!c.leave(3), "somebody has to stay");
        assert_eq!((c.first(), c.solo()), (3, true));
    }

    #[test]
    fn holding_a_button_leaves() {
        let mut c = with_pads(1);
        c.hold(Pad(0), true);
        assert!(c.update(1.0, |_| true).is_empty());
        assert!(c.seat(1).unwrap().leaving() > 0.5);
        c.hold(Pad(0), false);
        assert!(c.update(1.0, |_| true).is_empty());
        c.hold(Pad(0), true);
        assert_eq!(c.update(1.3, |_| true), [Change::Left(1)]);
        // Alone, that is for the menu.
        c.follow(Pad(0));
        c.hold(Pad(0), true);
        assert!(c.update(9.0, |_| true).is_empty());
        assert_eq!(c.count(), 1);
    }

    #[test]
    fn lost_controllers() {
        let mut c = with_pads(2);
        assert_eq!(c.update(0.1, |n| n != 0), [Change::Lost(1)]);
        assert!(c.update(5.0, |n| n != 0).is_empty());
        assert_eq!(c.update(0.1, |_| true), [Change::Found(1)]);
        // Any other pad will do as well.
        c.update(0.1, |n| n != 0);
        assert_eq!(c.press(Pad(5), Press::Other, Place::Fight), Outcome::Took(1));
        assert_eq!(c.seat(1).unwrap().lost, None);
        // Nobody comes back.
        c.update(0.1, |n| n != 5);
        let mut changes = vec![];
        for _ in 0..250 {
            changes.extend(c.update(0.1, |n| n != 5));
        }
        assert_eq!(changes, [Change::Left(1)]);
        assert_eq!(c.count(), 2);
    }

    #[test]
    fn a_single_player_without_controller_stays() {
        let mut c = Couch::default();
        c.press(Pad(0), Press::Steer, Place::Menu);
        assert_eq!(c.update(0.1, |_| false), [Change::Lost(0)]);
        assert!(c.update(500.0, |_| false).is_empty());
        assert_eq!(c.press(Keyboard, Press::Other, Place::Fight), Outcome::Took(0));
    }

    #[test]
    fn connections() {
        let mut c = with_pads(2);
        assert_eq!(c.waiting(), [0, 1, 2]);
        c.set_status(0, Status::In);
        c.set_status(1, Status::Connecting);
        c.set_status(2, Status::Connecting);
        // The third one does not fit in, and does not hurt the others.
        c.dropped(2, Some((ErrorCode::RoomFull, "that room is full")));
        c.dropped(2, None);
        assert_eq!(c.seat(2).unwrap().status, Status::Refused("The room is full".into()));
        assert!(c.waiting().is_empty());
        assert_eq!(c.press(Pad(1), Press::Join, Place::Page), Outcome::Use);
        assert_eq!(c.press(Pad(1), Press::Join, Place::Fight), Outcome::Again(2));
        assert_eq!(c.waiting(), [2]);
        // A hiccup is worth several attempts, but not forever.
        for _ in 0..RETRIES {
            c.set_status(1, Status::Connecting);
            c.dropped(1, None);
            assert!(matches!(c.seat(1).unwrap().status, Status::Waiting(_)));
            c.update(RETRY_SECONDS, |_| true);
            assert!(c.waiting().contains(&1));
        }
        c.dropped(1, None);
        assert!(matches!(c.seat(1).unwrap().status, Status::Refused(_)));
        c.disconnect();
        assert_eq!(c.waiting(), [0, 1, 2]);
    }

    /// The game goes on without the one who could not come in.
    #[test]
    fn a_closed_door_is_not_the_end_of_the_room() {
        let refused = |why: &str| {
            let mut c = with_pads(1);
            c.set_status(0, Status::In);
            c.set_status(1, Status::Connecting);
            c.dropped(1, Some((ErrorCode::Closed, why)));
            match c.seat(1).unwrap().status.clone() {
                Status::Refused(why) => why,
                other => panic!("{other:?}"),
            }
        };
        let shut = "nobody new can join at the moment";
        assert_eq!(refused(shut), "Nobody new can join at the moment.");
        assert_eq!(refused(""), "The room is gone");
    }
}
