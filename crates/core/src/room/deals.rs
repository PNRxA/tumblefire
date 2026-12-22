//! Cards that nobody chooses, courtesy of some [`Mutators`].

use super::*;
use crate::cards::{self, CARDS};
use crate::offers;

impl Room {
    /// Before a round, when nobody has spawned yet.
    pub(super) fn deal_cards(&mut self) {
        let mutators = self.settings.mutators;
        if mutators.contains(Mutators::HEAD_START) && self.round == 1 {
            self.deal_head_start();
        }
        if mutators.contains(Mutators::MUSICAL_CARDS) && self.round > 1 {
            self.pass_cards_on();
        }
        if mutators.contains(Mutators::SAME_FOR_ALL) {
            self.deal_the_same();
        }
    }

    /// Reports what has been dealt, and applies it.
    fn dealt(&mut self, reason: DealReason, gained: Vec<(PlayerId, CardId)>) {
        if gained.is_empty() {
            return;
        }
        let ids: Vec<PlayerId> = self.fighters().map(|m| m.entry.id).collect();
        for id in ids {
            self.update_stats(id);
            self.update_entry(id, |_| {});
        }
        self.emit(GameEvent::CardsDealt { reason, gained });
    }

    fn deal_head_start(&mut self) {
        let mut gained = vec![];
        for m in self.members.values_mut().filter(|m| !m.entry.spectator) {
            for _ in 0..HEAD_START_CARDS {
                let offer =
                    offers::draw(&mut self.rng, &m.entry.cards, &self.settings.banned_cards);
                let Some(&card) = offer.first() else { continue };
                m.entry.cards.push(card);
                gained.push((m.entry.id, card));
            }
        }
        self.dealt(DealReason::HeadStart, gained);
    }

    fn deal_the_same(&mut self) {
        // Somebody may be full of one card or another, so all their cards together decide.
        let hands: Vec<&[CardId]> = self.fighters().map(|m| &m.entry.cards[..]).collect();
        let open = |c: &&cards::CardDef| {
            hands.iter().all(|h| has_room(h, c.id)) && !self.settings.banned_cards.contains(&c.id)
        };
        let open: Vec<CardId> = CARDS.iter().filter(open).map(|c| c.id).collect();
        if open.is_empty() {
            return;
        }
        let card = open[self.rng.random_range(0..open.len())];
        let mut gained = vec![];
        for m in self.members.values_mut().filter(|m| !m.entry.spectator) {
            m.entry.cards.push(card);
            gained.push((m.entry.id, card));
        }
        self.dealt(DealReason::SameForAll, gained);
    }

    /// Everybody sits in a circle and hands a random card to their neighbour.
    fn pass_cards_on(&mut self) {
        let mut circle: Vec<PlayerId> =
            self.fighters().filter(|m| !m.entry.cards.is_empty()).map(|m| m.entry.id).collect();
        circle.shuffle(&mut self.rng);
        if circle.len() < 2 {
            return;
        }
        let mut gifts = vec![];
        for (i, id) in circle.iter().enumerate() {
            let next = circle[(i + 1) % circle.len()];
            let n = self.members[id].entry.cards.len();
            let at = self.rng.random_range(0..n);
            let Some(m) = self.members.get_mut(id) else { continue };
            gifts.push((*id, next, m.entry.cards.remove(at)));
        }
        let mut gained = vec![];
        for (from, to, card) in gifts {
            // Cards that the neighbour cannot take go back.
            let fits = has_room(&self.members[&to].entry.cards, card);
            let id = if fits { to } else { from };
            if let Some(m) = self.members.get_mut(&id) {
                m.entry.cards.push(card);
            }
            if fits {
                gained.push((to, card));
            }
        }
        self.dealt(DealReason::Musical, gained);
    }
}

fn has_room(hand: &[CardId], card: CardId) -> bool {
    let owned = hand.iter().filter(|&&c| c == card).count();
    cards::get(card).is_some_and(|c| owned < c.max_stacks as usize)
}
