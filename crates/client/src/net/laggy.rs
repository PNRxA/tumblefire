use super::{Backend, NetEvent};
use std::collections::VecDeque;
use tumblefire_core::protocol::ClientMsg;

/// Resolution of the pretended link, in seconds.
const STEP: f64 = 0.002;
/// Seconds between stalls, on average.
const STALL_EVERY: f64 = 4.0;

/// `--lag=<one way>[,<jitter>[,<stall>]]`, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lag {
    pub one_way: f64,
    /// Every message takes up to this much more or less.
    pub jitter: f64,
    /// Now and then, everything takes this much longer, as when a packet had to be resent.
    pub stall: f64,
}

impl Lag {
    pub fn parse(s: &str) -> Option<Self> {
        let numbers: Option<Vec<f64>> = s.split(',').map(|n| n.trim().parse().ok()).collect();
        let numbers = numbers?;
        let fine = |n: &f64| (0.0..=2000.0).contains(n);
        if numbers.is_empty() || numbers.len() > 3 || !numbers.iter().all(fine) {
            return None;
        }
        let get = |i: usize| numbers.get(i).copied().unwrap_or(0.0);
        Some(Self { one_way: get(0), jitter: get(1), stall: get(2) })
    }
}

/// Makes any backend behave as if it were far away. Like on a real (TCP) connection, messages
/// are never lost or reordered: a late one holds up those behind it.
pub struct Laggy {
    inner: Box<dyn Backend>,
    lag: Lag,
    now: f64,
    up: Wire<ClientMsg>,
    down: Wire<NetEvent>,
    random: u32,
}

struct Wire<T> {
    /// With their time of arrival.
    messages: VecDeque<(f64, T)>,
    /// When the last one arrives.
    last: f64,
    next_stall: f64,
}

impl<T> Wire<T> {
    fn new(next_stall: f64) -> Self {
        Self { messages: VecDeque::new(), last: 0.0, next_stall }
    }
    fn push(&mut self, now: f64, lag: Lag, random: &mut u32, message: T) {
        let mut delay = lag.one_way + lag.jitter * (unit(random) * 2.0 - 1.0);
        if lag.stall > 0.0 && now >= self.next_stall {
            delay += lag.stall;
            self.next_stall = now + STALL_EVERY * (0.5 + unit(random));
        }
        self.last = self.last.max(now + delay.max(0.0) / 1000.0);
        self.messages.push_back((self.last, message));
    }
    fn pop(&mut self, now: f64) -> Option<T> {
        self.messages.pop_front_if(|m| m.0 <= now).map(|m| m.1)
    }
}

/// xorshift; good enough for pretending, and the same every time.
fn unit(state: &mut u32) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state as f64 / u32::MAX as f64
}

impl Laggy {
    pub fn new(inner: Box<dyn Backend>, lag: Lag) -> Self {
        let (up, down) = (Wire::new(STALL_EVERY), Wire::new(STALL_EVERY * 1.4));
        Self { inner, lag, now: 0.0, up, down, random: 0x2545_f491 }
    }
}

impl Backend for Laggy {
    fn send(&mut self, msg: ClientMsg) {
        self.up.push(self.now, self.lag, &mut self.random, msg);
    }

    fn poll(&mut self, dt: f64) -> Vec<NetEvent> {
        let mut out = vec![];
        let steps = (dt / STEP).ceil().max(1.0);
        for _ in 0..steps as u32 {
            self.now += dt / steps;
            while let Some(msg) = self.up.pop(self.now) {
                self.inner.send(msg);
            }
            for event in self.inner.poll(dt / steps) {
                let event = match event {
                    NetEvent::Latency(ms) => NetEvent::Latency(ms + 2.0 * self.lag.one_way as f32),
                    event => event,
                };
                self.down.push(self.now, self.lag, &mut self.random, event);
            }
            while let Some(event) = self.down.pop(self.now) {
                out.push(event);
            }
        }
        out
    }

    fn shut_down(&mut self) {
        while let Some((_, msg)) = self.up.messages.pop_front() {
            self.inner.send(msg);
        }
        self.inner.shut_down();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo(Vec<NetEvent>);
    impl Backend for Echo {
        fn send(&mut self, msg: ClientMsg) {
            let ClientMsg::Emote(n) = msg else { panic!("{msg:?}") };
            self.0.push(NetEvent::Closed(n.to_string()));
        }
        fn poll(&mut self, _: f64) -> Vec<NetEvent> {
            std::mem::take(&mut self.0)
        }
    }

    #[test]
    fn delays_without_reordering() {
        let lag = Lag::parse("50, 20").unwrap();
        assert_eq!(lag, Lag { one_way: 50.0, jitter: 20.0, stall: 0.0 });
        assert!(Lag::parse("x").is_none() && Lag::parse("1,2,3,4").is_none());
        let mut link = Laggy::new(Box::new(Echo(vec![])), lag);
        let mut seen = vec![];
        for frame in 0..100u8 {
            link.send(ClientMsg::Emote(frame));
            for event in link.poll(0.01) {
                let NetEvent::Closed(n) = event else { unreachable!() };
                let sent: u8 = n.parse().unwrap();
                // Up to ten milliseconds are lost to the frame rate.
                assert!((6..=15).contains(&(frame - sent)), "{sent} at {frame}");
                seen.push(sent);
            }
        }
        assert!(seen.len() > 80 && seen.is_sorted());
    }
}
