use crate::protocol::InputFrame;
use std::collections::VecDeque;

/// Frames that may wait; about as many as a hiccup of the connection holds up.
const MAX_WAITING: usize = 10;
/// Ticks over which the shortest queue is determined.
const WINDOW: u32 = 45;

/// The input of one member, evened out. Frames are sent once per tick but do not arrive like
/// that. Using each for exactly one tick makes a player's movement independent of the
/// connection, so that their client can predict it.
///
/// The queue finds the shortest delay that achieves this by itself: a late frame makes the ones
/// after it wait, and when none has had to wait for less than some time, that time is cut.
#[derive(Default)]
pub(super) struct InputQueue {
    waiting: VecDeque<InputFrame>,
    /// Number of the last frame used, and the last one received.
    used: u32,
    received: u32,
    /// Fewest frames left waiting after any tick in this window, and the age of the window.
    spare: usize,
    age: u32,
}

impl InputQueue {
    pub fn used(&self) -> u32 {
        self.used
    }

    pub fn push(&mut self, input: InputFrame) {
        // Out-of-order frames cannot happen on a reliable transport, but a client could still
        // send nonsense.
        if input.seq > self.received {
            self.received = input.seq;
            self.waiting.push_back(input);
        }
    }

    /// Passes on what is to be used on this tick: usually one frame, but several in order to
    /// catch up, or none if nothing has arrived.
    pub fn next(&mut self, mut use_input: impl FnMut(InputFrame)) {
        if self.age == 0 {
            self.spare = MAX_WAITING;
        }
        self.age += 1;
        let mut count = 1 + (self.waiting.len().saturating_sub(MAX_WAITING + 1));
        if self.age >= WINDOW {
            self.age = 0;
            count = count.max(1 + self.spare.div_ceil(2));
        }
        for input in self.waiting.drain(..count.min(self.waiting.len())) {
            self.used = input.seq;
            use_input(input);
        }
        self.spare = self.spare.min(self.waiting.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds frames that arrive on the given ticks; returns the frames used per tick.
    fn run(arrivals: &[u32], ticks: u32) -> Vec<Vec<u32>> {
        let mut queue = InputQueue::default();
        (0..ticks)
            .map(|tick| {
                for (i, _) in arrivals.iter().enumerate().filter(|a| *a.1 == tick) {
                    queue.push(InputFrame { seq: i as u32 + 1, ..Default::default() });
                }
                let mut used = vec![];
                queue.next(|input| used.push(input.seq));
                used
            })
            .collect()
    }

    #[test]
    fn steady_input_does_not_wait() {
        let used = run(&(0..200).collect::<Vec<_>>(), 200);
        assert!(used.iter().enumerate().all(|(tick, used)| *used == [tick as u32 + 1]));
    }

    #[test]
    fn uneven_input_is_evened_out() {
        // Two at a time, every other tick.
        let used = run(&(0..200).map(|i| i / 2 * 2 + 1).collect::<Vec<_>>(), 200);
        assert!(used[2..].iter().all(|used| used.len() == 1));
    }

    #[test]
    fn catches_up_after_a_hiccup() {
        // Nothing for 30 ticks, then everything at once.
        let arrivals: Vec<u32> = (0..600).map(|i| if i < 30 { 30 } else { i }).collect();
        let used = run(&arrivals, 600);
        let all: Vec<u32> = used.iter().flatten().copied().collect();
        assert!(all.iter().enumerate().all(|(i, seq)| *seq == i as u32 + 1), "none is lost");
        let behind = |tick: usize| tick as u32 + 1 - used[tick].last().unwrap();
        assert_eq!(behind(30), MAX_WAITING as u32);
        assert_eq!(behind(400), 0);
    }
}
