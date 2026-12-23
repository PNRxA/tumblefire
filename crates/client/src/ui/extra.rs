//! What the menus about collecting, looking up and practising need to know, on top of
//! [`super::Shared`].

use crate::net::range::Setup;
use crate::progress::Book;
use crate::progress::goals::{Goal, Item, Slot};
use crate::progress::recorder::Summary;
use crate::tutorial::Coach;
use std::collections::VecDeque;
use tumblefire_core::protocol::PlayerLook;

#[derive(Default)]
pub struct Extra {
    pub book: Book,
    /// Something in it is not new any more, which has to be written down.
    pub looked: bool,
    /// Something to look at in the mirror that has not been unlocked.
    pub trying: Option<Item>,
    /// Shoulder buttons pressed: how many tabs to go to the right.
    pub turn: i32,
    /// Which tab is open on the pages that have some.
    pub wardrobe: usize,
    pub codex: usize,
    pub profile: usize,
    /// How the last match went, by seat; for the results.
    pub summaries: Vec<(usize, Summary)>,
    /// Being celebrated at the moment, with their age and whose they are.
    pub unlocks: VecDeque<(usize, &'static Goal, f32)>,
    /// In the tutorial: what to say.
    pub coach: Option<Coach>,
    /// On the practice range: how it is set.
    pub range: Option<Setup>,
    /// What came of the last thing done with the file.
    pub notice: String,
}

impl Extra {
    /// Somebody has had a good look at something they have unlocked.
    pub fn look_at(&mut self, seat: usize, item: Item) {
        self.looked |= self.book.seats[seat].fresh.remove(&item);
    }
}

impl super::Shared {
    pub fn record(&self) -> &crate::progress::Record {
        &self.extra.book.seats[self.selected]
    }
    /// The selected person's look, with whatever they are trying on.
    pub fn mirror(&self) -> PlayerLook {
        let mut look = self.settings.profiles[self.selected].look;
        if let Some(Item(slot, n)) = self.extra.trying {
            Slot::set(slot, &mut look, n);
        }
        look
    }
}
