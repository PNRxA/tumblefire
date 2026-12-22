//! A book as if somebody had played for weeks, for `--profile=demo` and tests.

use super::goals::GOALS;
use super::recorder::Summary;
use super::{Book, CardStat, Match, Record, Records, Tally, Totals, mode_key};
use tumblefire_core::cards::CARDS;
use tumblefire_core::protocol::Mode;

/// Deterministic, evenly spread.
fn hash(n: u64) -> u64 {
    let n = (n ^ 0x9e37_79b9).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb) >> 33
}

pub fn book() -> Book {
    let mut book = Book::default();
    book.seats[0] = record(57, 0);
    book.seats[1] = record(9, 1);
    book
}

fn record(matches: u32, seed: u64) -> Record {
    let n = matches;
    let mut r = Record {
        ranked: Totals {
            matches: n,
            wins: n * 2 / 5,
            rounds: n * 9,
            round_wins: n * 3,
            kills: n * 7,
            deaths: n * 5,
            blunders: n / 2,
            damage: n as u64 * 812,
            shots: n * 180,
            hits: n * 66,
            seconds: n as f64 * 262.0,
        },
        easy: Totals { matches: 4, wins: 3, rounds: 23, round_wins: 15, ..Default::default() },
        streak: 2,
        best: Records { streak: 4, cards: 8, fastest: 6.4, kills: 4, damage: 2210 },
        ..Default::default()
    };
    for card in CARDS {
        let h = hash(card.id.0 as u64 * 7 + seed);
        if !h.is_multiple_of(5) && h % 60 < matches as u64 + 20 {
            let seen = 1 + (h % 17) as u32 * n / 40;
            let picked = seen * (h / 64 % 8) as u32 / 10;
            let won = picked * (h / 512 % 9) as u32 / 5;
            r.cards.insert(card.id.0, CardStat { seen, picked, won });
        }
    }
    let maps: Vec<String> =
        tumblefire_core::maps::all().iter().map(|m| tumblefire_core::maps::slug(&m.name)).collect();
    for (i, map) in maps.iter().enumerate() {
        let played = (hash(i as u64 + seed) % 40) as u32 * n / 57;
        if played > 0 {
            r.maps.insert(map.clone(), Tally { played, won: played * (i as u32 % 5) / 9 });
        }
    }
    for (i, mode) in Mode::ALL.into_iter().take(3).enumerate() {
        let played = n / (i as u32 + 2);
        r.modes.insert(mode_key(mode), Tally { played, won: played * 2 / 5 });
    }
    for (name, times) in
        [("tutorial", 1), ("couch", 6), ("triple", 9), ("close", 2), ("wall_jumps", 83)]
    {
        r.feats.insert(name.into(), times);
    }
    r.feats.insert("pulses".into(), 118);
    for i in 0..12u64.min(n as u64) {
        let h = hash(i * 31 + seed + 5);
        let cards = CARDS.iter().filter(|c| hash(c.id.0 as u64 + h).is_multiple_of(11));
        r.recent.push(Match {
            when: 1_790_000_000 - i * 9000 - h % 5000,
            mode: mode_key(Mode::ALL[(h % 3) as usize]),
            map: maps[(h / 8) as usize % maps.len()].clone(),
            place: 1 + ((h / 32) % 5 * (h / 256 % 2)) as u8,
            players: 6,
            kills: (h / 16 % 12) as u16,
            easy: i == 9,
            cards: cards.take(3 + (h % 5) as usize).map(|c| c.id).collect(),
        });
    }
    r.collect();
    // Most of it has been looked at.
    let news = r.fresh.len().min(3);
    r.fresh = r.fresh.into_iter().take(news).collect();
    r
}

/// How a match went.
pub fn summary() -> Summary {
    let book = book();
    Summary {
        sums: Totals {
            rounds: 9,
            round_wins: 3,
            kills: 11,
            damage: 1460,
            shots: 96,
            hits: 41,
            ..Default::default()
        },
        entry: book.seats[0].recent[0].clone(),
        bests: vec!["4 knock-outs in one round".into()],
        goals: GOALS[..1].iter().collect(),
        ranked: true,
    }
}
