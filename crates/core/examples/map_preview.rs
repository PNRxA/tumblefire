//! Draws every map as an SVG, after letting its physics settle for a moment.
//!
//! `cargo run -p tumblefire-core --example map_preview -- <out_dir> [seconds] [hills]`
//!
//! With `hills`, also where King of the Hill may put its hill.

use std::fmt::Write;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{Room, RoomConfig, Timing};
use tumblefire_core::sim::Sim;
use tumblefire_core::{TICK_RATE, Vec2, maps};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "map_previews".into());
    let seconds: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let hills = args.next().is_some_and(|a| a == "hills");
    std::fs::create_dir_all(&out)?;
    for map in maps::all() {
        let hills = if hills { hills_of(&map) } else { vec![] };
        let mut sim = Sim::new(map, 1);
        for _ in 0..(seconds * TICK_RATE as f32) as u32 {
            sim.step();
        }
        let file = format!("{out}/{}.svg", sim.map().def.name.to_lowercase().replace(' ', "_"));
        std::fs::write(&file, draw(&sim, &hills))?;
        println!("{file}");
        for hill in hills {
            println!("    hill at {:.2} {:.2}", hill.feet().x, hill.feet().y);
        }
    }
    Ok(())
}

/// The different places in 24 tries.
fn hills_of(map: &MapDef) -> Vec<HillZone> {
    let mut all: Vec<HillZone> = vec![];
    for seed in 0..24 {
        let timing = Timing { warmup_grace: 0.0, ..Default::default() };
        let (mode, maps) = (Mode::KingOfTheHill, vec![map.clone()]);
        let config = RoomConfig {
            mode,
            maps,
            seed,
            timing,
            attract: true,
            bot_fill: 2,
            ..Default::default()
        };
        let mut room = Room::new(config);
        while room.setup().hill.is_none() {
            room.tick();
        }
        all.extend(room.setup().hill.filter(|h| !all.contains(h)));
    }
    all
}

fn shape(svg: &mut String, shape: &Shape, pos: Vec2, rot: f32, style: &str) {
    let place = format!("transform='translate({} {}) rotate({})'", pos.x, pos.y, rot.to_degrees());
    let _ = match shape {
        Shape::Ball { radius } => writeln!(
            svg,
            "<g {place} {style}><circle r='{radius}'/><path d='M0 0H{radius}' stroke-opacity='.5'/></g>"
        ),
        Shape::Box { half } => writeln!(
            svg,
            "<rect {place} {style} x='{}' y='{}' width='{}' height='{}'/>",
            -half.x,
            -half.y,
            half.x * 2.0,
            half.y * 2.0
        ),
        Shape::Poly { points } => {
            let list: Vec<String> = points.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
            writeln!(svg, "<polygon {place} {style} points='{}'/>", list.join(" "))
        }
    };
}

fn draw(sim: &Sim, hills: &[HillZone]) -> String {
    let map = &sim.map().def;
    let time = sim.map().time_at(sim.tick() as f64);
    let (sky, ground) = match map.theme {
        Theme::Dusk => ("#2b2440", "#6d5a8c"),
        Theme::Foundry => ("#2a1c1c", "#6b5750"),
        Theme::Glacier => ("#173042", "#7fb2cc"),
        Theme::Meadow => ("#bfe3ea", "#5a8f4e"),
        Theme::Neon => ("#120c26", "#4336a0"),
        Theme::Desert => ("#f0d9a8", "#b5834a"),
        Theme::Lagoon => ("#10283f", "#7a6a58"),
        Theme::Orbit => ("#0b0e22", "#76809c"),
        Theme::Cloudtop => ("#8fc7ee", "#c79a6b"),
        Theme::Carnival => ("#1d1a45", "#b8433f"),
        Theme::Candy => ("#f3a9c4", "#a86a4e"),
        Theme::Fungus => ("#0f2a2c", "#5d5a78"),
        Theme::Playroom => ("#e2c79a", "#4f7fc4"),
    };
    let mut svg = String::new();
    let half = map.half_size;
    let (x, y) = (-half.x - 1.5, -half.y - 1.5);
    let (w, h) = (-2.0 * x, -2.0 * y);
    let _ = writeln!(
        svg,
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{x} {y} {w} {h}' width='{}' height='{}'>\
         <rect x='{x}' y='{y}' width='{w}' height='{h}' fill='#111'/>\
         <rect x='{}' y='{}' width='{}' height='{}' fill='{sky}'/>",
        w * 40.0,
        h * 40.0,
        -half.x,
        -half.y,
        half.x * 2.0,
        half.y * 2.0,
    );
    for z in &map.zones {
        let (fill, arrow) = match z.kind {
            ZoneKind::Wind { push, .. } => ("#ffffff", push * 0.05),
            ZoneKind::Gravity { scale } => ("#b05cff", Vec2 { x: 0.0, y: scale * 2.0 }),
            ZoneKind::Water => ("#2f9bd6", Vec2::ZERO),
        };
        let style = format!("fill='{fill}' fill-opacity='.25'");
        shape(&mut svg, &Shape::Box { half: z.half }, z.pos, 0.0, &style);
        path(&mut svg, z.pos, z.pos + arrow, fill);
    }
    for h in &map.hazards {
        let (pos, rot) = h.motion.map_or((h.pos, h.rot), |m| m.pose(h.pos, h.rot, time));
        if let Some(m) = h.motion {
            path(&mut svg, h.pos, h.pos + m.offset, "#f55");
        }
        let style = match h.kind {
            HazardKind::Lava => "fill='#ff5a1f'",
            HazardKind::Saw => {
                "fill='#dfe5ec' stroke='#e33' stroke-width='.12' stroke-dasharray='.2 .15'"
            }
            HazardKind::Spikes => "fill='#e33'",
        };
        shape(&mut svg, &h.shape, pos, rot, style);
    }
    for s in &map.statics {
        let (pos, rot) = s.motion.map_or((s.pos, s.rot), |m| m.pose(s.pos, s.rot, time));
        if let Some(m) = s.motion {
            path(&mut svg, s.pos, s.pos + m.offset, "#fff");
        }
        let fill = match s.surface {
            Surface::Normal => ground,
            Surface::Ice => "#d8f3ff",
            Surface::Rubber => "#ff5fa8",
        };
        let edge = if s.brick.is_some() {
            "stroke='#fff' stroke-width='.08' stroke-dasharray='.4 .1'"
        } else if s.crumble.is_some() {
            "stroke='#fc3' stroke-width='.1' stroke-dasharray='.1 .2'"
        } else if s.one_way {
            "stroke='#fff' stroke-width='.06' stroke-dasharray='.25 .15'"
        } else {
            ""
        };
        shape(&mut svg, &s.shape, pos, rot, &format!("fill='{fill}' {edge}"));
    }
    for s in map.statics.iter().filter(|s| s.belt != 0.0) {
        let top = match &s.shape {
            Shape::Ball { radius } => *radius,
            Shape::Box { half } => half.length(),
            Shape::Poly { points } => points.iter().map(|p| p.length()).fold(0.0, f32::max),
        };
        let at = s.pos - Vec2 { x: 0.0, y: top.min(0.8) };
        path(&mut svg, at, at + Vec2 { x: s.belt * 0.5, y: 0.0 }, "#fc3");
    }
    for (p, color) in map.portals.iter().zip(["#ff8a1f", "#3fd0ff", "#9cff57", "#ff5fd0"]) {
        for e in &p.ends {
            let along = Vec2::from_angle(e.facing + std::f32::consts::FRAC_PI_2) * p.half;
            path(&mut svg, e.pos - along, e.pos + along, color);
            path(&mut svg, e.pos, e.pos + Vec2::from_angle(e.facing) * 0.8, color);
        }
    }
    for m in &map.magnets {
        let color = if m.pull * m.strength_at(time) > 0.0 { "#e53" } else { "#39f" };
        let ring = format!("fill='{color}' fill-opacity='.13' stroke='{color}' stroke-width='.05'");
        shape(&mut svg, &Shape::Ball { radius: m.radius }, m.pos, 0.0, &ring);
        shape(&mut svg, &Shape::Ball { radius: 0.4 }, m.pos, 0.0, &format!("fill='{color}'"));
    }
    for b in &map.beams {
        let (from, to) = b.ends_at(time);
        path(&mut svg, from, to, if b.lit(time) { "#f33" } else { "#933" });
    }
    for c in &map.cannons {
        let style = "fill='#445' stroke='#fc3' stroke-width='.1'";
        shape(&mut svg, &Shape::Ball { radius: CannonDef::REACH }, c.pos, 0.0, style);
        for turn in [-0.87, 0.0, 0.87] {
            // Where its shots go.
            let mut vel = Vec2::from_angle(c.facing + c.swing * turn) * c.power;
            let mut at = c.pos;
            for _ in 0..24 {
                let next = at + vel * 0.05;
                vel.y += 28.0 * 0.05;
                path(&mut svg, at, next, "#fc3");
                at = next;
            }
        }
    }
    for p in &map.plates {
        shape(&mut svg, &Shape::Box { half: p.half }, p.pos, p.rot, "fill='#ff3'");
        for d in &p.doors {
            let s = &map.statics[d.piece as usize];
            path(&mut svg, s.pos, s.pos + d.offset, "#ff3");
            shape(&mut svg, &s.shape, s.pos + d.offset, s.rot, "fill='#ff3' fill-opacity='.2'");
        }
    }
    for p in &map.bounce_pads {
        shape(&mut svg, &Shape::Box { half: p.half }, p.pos, p.rot, "fill='#3df58a'");
        path(&mut svg, p.pos, p.pos + p.launch * 0.1, "#3df58a");
    }
    let body = |r: BodyRef, anchor: Vec2| match r {
        BodyRef::World => Some(anchor),
        BodyRef::Prop(i) => {
            let s = sim.prop_states().into_iter().find(|s| s.id == i)?;
            Some(s.pos.get() + anchor.rotated(s.rot.get()))
        }
    };
    for (state, prop) in sim.prop_states().iter().zip(sim.props().values()) {
        let fill = match (prop.def.kind, prop.def.material) {
            (PropKind::ExplosiveBarrel, _) => "#e5402f",
            (_, Material::Wood) => "#c08d54",
            (_, Material::Metal) => "#8a93a6",
            (_, Material::Stone) => "#857a70",
            (_, Material::Glass) => "#c7f4ff",
            (_, Material::Ice) => "#9fe0ff",
            (_, Material::Rubber) => "#ff8fd0",
        };
        let style = format!("fill='{fill}' stroke='#0008' stroke-width='.07'");
        shape(&mut svg, &prop.def.shape, state.pos.get(), state.rot.get(), &style);
    }
    for j in &map.joints {
        let (Some(a), Some(b)) = (body(j.a, j.anchor_a), body(j.b, j.anchor_b)) else { continue };
        if matches!(j.kind, JointKind::Rope { .. }) {
            path(&mut svg, a, b, "#fd6");
        }
        let _ = writeln!(svg, "<circle cx='{}' cy='{}' r='.1' fill='#fd6'/>", b.x, b.y);
    }
    for (i, s) in map.spawns.iter().enumerate() {
        let _ = writeln!(
            svg,
            "<circle cx='{x}' cy='{y}' r='.5' fill='#3af6' stroke='#3af' stroke-width='.05'/>\
             <text x='{x}' y='{}' font-size='.6' text-anchor='middle' fill='#fff'>{i}</text>",
            s.y + 0.2,
            x = s.x,
            y = s.y
        );
    }
    for h in hills {
        let style = "fill='#ff0' fill-opacity='.12' stroke='#ff0' stroke-width='.05'";
        shape(&mut svg, &Shape::Box { half: h.half }, h.pos, 0.0, style);
        shape(&mut svg, &Shape::Ball { radius: 0.12 }, h.feet(), 0.0, "fill='#ff0'");
    }
    let safe = map.safe_half_size(1.0);
    let _ = writeln!(
        svg,
        "<rect x='{}' y='{}' width='{}' height='{}' fill='none' stroke='#f0f' stroke-width='.04' stroke-dasharray='.3'/>\
         <text x='{}' y='{}' font-size='.7' fill='#fff' stroke='#000' stroke-width='.02'>{}</text></svg>",
        -safe.x,
        -safe.y,
        safe.x * 2.0,
        safe.y * 2.0,
        0.3 - half.x,
        0.8 - half.y,
        map.name
    );
    svg
}

fn path(svg: &mut String, a: Vec2, b: Vec2, color: &str) {
    let _ = writeln!(
        svg,
        "<path d='M{} {}L{} {}' stroke='{color}' stroke-width='.06' fill='none'/>",
        a.x, a.y, b.x, b.y
    );
}
