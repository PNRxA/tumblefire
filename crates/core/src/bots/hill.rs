use super::arena::Arena;
use super::nav::Nav;
use crate::Vec2;
use crate::math::vec2;

/// The blob that has to fit.
const RADIUS: f32 = 0.5;
/// So many places are looked at closely.
const SHORTLIST: usize = 24;
/// Enough to find them on any map that has some, in terms of [`Arena::work`].
const SEARCH: u64 = 4_000_000;

/// Places for a hill of this size: where a blob would stand in the middle of it, and how good the
/// place is (in metres of detour, higher is better). Good is central, wide, never crossed by a
/// hazard, and as far from one spawn point as from another. `moments` is the same arena at
/// different times.
pub fn hill_spots(moments: &[Arena], half: Vec2) -> Vec<(Vec2, f32)> {
    let Some(arena) = moments.first() else { return vec![] };
    let size = arena.map.def.half_size;
    let mut places: Vec<(Vec2, f32)> = vec![];
    let (columns, rows) = ((size.x * 1.4) as i32, (size.y * 3.2) as i32);
    let work = || moments.iter().map(Arena::work).sum::<u64>();
    for i in (-columns..=columns).take_while(|_| work() < SEARCH) {
        for j in -rows..=rows {
            let p = vec2(i as f32 * 0.5, j as f32 * 0.5);
            if p.y.abs() < size.y - 1.0
                && p.x.abs() < size.x - half.x
                && let Some(feet) = stand(arena, p)
            {
                places.push((feet, -feet.x.abs() * 0.6 - feet.y.abs() * 0.3));
            }
        }
    }
    // The best ones first, since most of the work is to see whether they are comfortable.
    places.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut spots: Vec<(Vec2, f32)> = vec![];
    for place in places {
        if spots.len() == SHORTLIST || work() > SEARCH {
            break;
        }
        if spots.last().is_none_or(|s| s.0.distance(place.0) >= 0.3)
            && moments.iter().all(|m| comfortable(m, place.0, half))
        {
            spots.push(place);
        }
    }

    let mut nav = Nav::new(arena);
    let spawns = &arena.map.def.spawns;
    spots.retain_mut(|(at, score)| {
        nav.set_goal(*at, arena);
        let ways: Vec<f32> = spawns.iter().filter_map(|&s| nav.distance(s)).collect();
        let (near, far) = ways.iter().fold((f32::MAX, 0f32), |(n, f), &w| (n.min(w), f.max(w)));
        *score -= (far - near).max(0.0) * 0.15 + (4.0 - near).max(0.0) * 0.5;
        // Everybody has to get there.
        ways.len() == spawns.len()
    });
    spots
}

/// Where a blob near `p` would stand, if there is a floor that stays where it is.
fn stand(arena: &Arena, p: Vec2) -> Option<Vec2> {
    let floor = arena.nearest(p, 0.0, RADIUS + 0.5, |s| !s.moving && !s.prop)?;
    (floor.normal.y < -0.95 && floor.dist > RADIUS - 0.05)
        .then(|| p + vec2(0.0, floor.dist - RADIUS))
}

fn comfortable(arena: &Arena, feet: Vec2, half: Vec2) -> bool {
    (-2..=2).all(|i| {
        let x = half.x * 0.8 * i as f32 / 2.0;
        let (low, high) = (feet + vec2(x, 0.0), feet + vec2(x, -1.2));
        let floor = arena.nearest(low, 0.0, RADIUS + 0.45, |s| !s.moving && !s.prop);
        let head = |s: &super::arena::Solid| !s.prop && !s.one_way;
        floor.is_some_and(|f| f.normal.y < -0.5)
            && arena.nearest(low, 0.0, RADIUS - 0.2, head).is_none()
            && arena.nearest(high, 0.0, RADIUS - 0.1, head).is_none()
            && !arena.in_hazard(low, 0.0, RADIUS + 0.3)
            && !arena.in_hazard(high, 0.0, RADIUS + 0.3)
    })
}
