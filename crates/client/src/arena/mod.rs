//! Everything drawn in the world. Screen-space overlays belong on a canvas layer above it.
//!
//! [`Arena`] is fed once per frame with the shown state and the events that just happened. Each
//! frame it paints the moving things into a few [`brush::Brush`]es; what never moves is painted
//! once per map.
//!
//! * [`brush`] - anti-aliased vector shapes as triangle meshes, and polygon helpers.
//! * [`layers`] - uploading brushes and text to the engine.
//! * [`ground`] - a picture of all platforms that never move.
//! * [`slab`], [`signs`] - what platforms are built from, and what is written on them.
//! * [`dressing`] - what makes a wall a place: things on it, words on its posters, specks in the
//!   air, and what grows on platforms.
//! * [`theme`], [`backdrop`], [`terrain`], [`props`], [`blob`], [`bullets`], [`tags`], [`zone`] -
//!   how each kind of thing looks.
//! * [`elements`] - zones, portals, belts, crumbling platforms, and what cards leave about.
//! * [`stencil`] - pictures written down as text, for the following and for icons.
//! * [`hats`], [`faces`], [`flair`] - what people can choose from for their blobs.
//! * [`hill`] - what the modes add: the hill, the bomb, lives, team colours.
//! * [`picture`] - small pictures of maps, for menus.
//! * [`reactions`] - which effects each game event causes.
//! * [`demo`] - `--fx-demo`, a staged match that shows everything.

mod backdrop;
pub mod blob;
pub mod brush;
mod bullets;
pub mod demo;
mod dressing;
pub mod edit;
pub(crate) mod elements;
pub mod faces;
pub mod flair;
mod ground;
pub mod hats;
mod hill;
pub mod layers;
pub mod picture;
mod props;
mod reactions;
mod signs;
mod slab;
pub mod stencil;
mod strays;
pub mod tags;
pub mod terrain;
pub mod theme;
mod zone;

use crate::fx::effects;
use crate::fx::particles::Particles;
use crate::fx::shake::{Shake, Shaken};
use crate::fx::stains::Stains;
use crate::style::finish::{self, Billboard, Pass, Plate};
use crate::style::{colors, fonts::Fonts};
use crate::view::{Frame, View};
use blob::{Blob, Look};
use brush::{Brush, PIXELS_PER_METRE, mix, px, v2};
use bullets::Bullets;
use elements::Elements;
pub use elements::Wet;
use godot::classes::Material;
use godot::prelude::*;
use ground::Ground;
use layers::{Flock, Layer, Text};
use props::Props;
use std::collections::BTreeMap;
use strays::Strays;
use tags::Tags;
use terrain::Terrain;
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;

/// Base resolution; the arena's origin is in the middle.
const SCREEN: Vector2 = Vector2::new(1920.0, 1080.0);
/// How much the last knock-out of a round zooms in, and for how long.
const FINALE_ZOOM: f32 = 0.2;
const FINALE_SECONDS: f32 = 1.3;

/// A round is over this soon after the knock-out that decided it, in seconds. The room waits a
/// moment in case the winner falls as well.
const DECIDED_BY: f32 = 1.0;

/// What to look at when a round ends: whoever holds the hill, or else the knock-out that decided
/// it. Nothing if it was not decided in the arena, such as when the others have left.
fn finale(
    hill: Option<Vector2>,
    winners: impl Iterator<Item = Vector2>,
    last_death: Option<(Vector2, f32)>,
    now: f32,
) -> Option<Vector2> {
    match hill {
        Some(hill) => winners.min_by(|a, b| a.distance_to(hill).total_cmp(&b.distance_to(hill))),
        None => last_death.filter(|d| now - d.1 < DECIDED_BY).map(|d| d.0),
    }
}

/// Pixels per arena pixel that make the whole map visible.
fn fit(half: Vector2) -> f32 {
    let half = v2(half.x.max(1.0), half.y.max(1.0));
    (SCREEN.x * 0.5 / half.x).min(SCREEN.y * 0.5 / half.y)
}

/// World position (metres) under a point in the 1920x1080 viewport.
pub fn to_world(map: &MapDef, screen: Vector2) -> Vec2 {
    let p = (screen - SCREEN * 0.5) / (fit(px(map.half_size)) * PIXELS_PER_METRE);
    Vec2 { x: p.x, y: p.y }
}
/// The opposite of [`to_world`], ignoring camera shake.
pub fn to_screen(map: &MapDef, world: Vec2) -> Vector2 {
    px(world) * fit(px(map.half_size)) + SCREEN * 0.5
}

/// How large the window is, compared with the design.
fn window_scale(root: &Gd<Node2D>) -> f32 {
    let viewport = root.get_viewport();
    viewport.map_or(1.0, |v| v.get_screen_transform().a.length()).clamp(0.5, 3.0)
}

pub struct Arena {
    root: Gd<Node2D>,
    layers: Layers,
    fonts: Fonts,
    text: Text,

    /// Which map the static layers show.
    map: Option<(Tick, String)>,
    terrain: Terrain,
    blobs: BTreeMap<PlayerId, Blob>,
    bullets: Bullets,
    props: Props,
    elements: Elements,
    particles: Particles,
    stains: Stains,
    tags: Tags,
    strays: Strays,
    shake: Shake,
    /// Middle of the action at the end of a round, and seconds since.
    finale: Option<(Vector2, f32)>,
    /// Smoothed position of the local player, for parallax.
    focus: Vector2,
    /// Place and time of the latest knock-out on this map.
    last_death: Option<(Vector2, f32)>,
    /// Place and time of the latest full explosion.
    last_blast: (Vector2, f32),
    /// The last time the bomb changed hands: from whom, to whom, seconds since.
    pass: Option<(Option<PlayerId>, PlayerId, f32)>,
    /// What the fuse of the current bomb started with, in ticks.
    fuse: u16,
    /// What people have said, and how long ago.
    speech: BTreeMap<PlayerId, (&'static str, f32)>,
    time: f32,
    brushes: Brushes,
}

/// Bottom to top. The first and last groups have their own transforms.
struct Layers {
    backdrop: Layer,
    /// Distant and near scenery, each on a plate of its own...
    far: Layer,
    near: Layer,
    /// ... and pictures of them, with what moves in between.
    scene: [Layer; 2],
    moving: Layer,
    /// Prints what is below it on a wall.
    billboard: (Billboard, Layer),
    /// What hangs on that wall, or is written on it. Part of the same picture.
    tags: Layer,
    world: Layer,
    ground_shadow: Layer,
    /// Tinted areas behind everything, printed as dots.
    dots: Layer,
    shadow: Layer,
    ground: Ground,
    /// On the parts of it that never move.
    stains: Layer,
    /// Platforms that move or change, with the texture of the ground.
    slabs: Flock,
    /// What is on them.
    movers: Layer,
    props: Flock,
    main: Layer,
    /// Dots in front of everybody: water.
    wash: Layer,
    glow: Layer,
    over: Layer,
    labels: Layer,
}

#[derive(Default)]
struct Brushes {
    moving: Brush,
    dots: Brush,
    wash: Brush,
    /// Shadows and hazards, behind platforms.
    shadow: Brush,
    movers: Brush,
    main: Brush,
    glow: Brush,
    over: Brush,
}

impl Arena {
    /// Adds itself under `parent`.
    pub fn new(parent: Gd<Node>) -> Self {
        let mut root = Node2D::new_alloc();
        root.set_name("Arena");
        parent.clone().add_child(&root);
        let item = root.get_canvas_item();
        let add = layers::additive();
        let print = Billboard::new(&mut root.clone().upcast());
        let backdrop = Layer::new(item, 0)
            .with_material(finish::material(Pass::Backdrop).upcast())
            .picture(&print.texture(), finish::BILLBOARD);
        let world = Layer::new(item, 1);
        let scenery = |plate: &Plate, i, pass| {
            Layer::new(print.scene(), i)
                .with_material(finish::material(pass).upcast())
                .picture(&plate.texture(), finish::SCENERY)
        };
        let back = |i| Layer::new(print.canvas(), i);
        let front = |i| Layer::new(world.rid(), i);
        let concrete: Gd<Material> = finish::material(Pass::Concrete).upcast();
        let dots: Gd<Material> = finish::material(Pass::Dots).upcast();
        let poster = back(0).filter(print.material(), finish::BILLBOARD);
        let fonts = Fonts::load();
        let layers = Layers {
            far: Layer::new(print.far.canvas(), 0),
            near: Layer::new(print.near.canvas(), 0),
            scene: [scenery(&print.far, 0, Pass::Backdrop), scenery(&print.near, 2, Pass::Picture)],
            moving: Layer::new(print.scene(), 1),
            tags: back(1),
            billboard: (print, poster),
            ground_shadow: front(0),
            dots: front(1).with_material(dots.clone()),
            shadow: front(2),
            ground: Ground::new(&mut root.clone().upcast(), front(3), front(4), concrete.clone()),
            stains: front(5),
            slabs: Flock::new(front(6), concrete.clone()),
            movers: front(7).with_material(concrete.clone()),
            props: Flock::new(front(8), concrete),
            main: front(9),
            wash: front(10).with_material(dots),
            glow: front(11).with_material(add),
            over: front(12),
            labels: front(13),
            backdrop,
            world,
        };
        Self {
            root,
            layers,
            text: Text::new(&fonts),
            fonts,
            map: None,
            terrain: Terrain::new(&MapDef::default()),
            blobs: BTreeMap::new(),
            bullets: Bullets::default(),
            props: Props::default(),
            elements: Elements::default(),
            particles: Particles::default(),
            stains: Stains::default(),
            tags: Tags::default(),
            strays: Strays::default(),
            shake: Shake::default(),
            finale: None,
            focus: v2(0.0, 0.0),
            last_death: None,
            last_blast: (v2(0.0, 0.0), -1.0),
            pass: None,
            fuse: 0,
            speech: BTreeMap::new(),
            time: 0.0,
            brushes: Brushes::default(),
        }
    }

    /// Hides the arena, e.g. behind a menu. [`Arena::update`] shows it again.
    pub fn hide(&mut self) {
        self.root.set_visible(false);
        self.map = None;
        self.blobs.clear();
        self.speech.clear();
    }
    /// Shows a line of quick chat.
    pub fn say(&mut self, id: PlayerId, words: &'static str) {
        self.speech.insert(id, (words, 0.0));
    }
    /// Strength of camera shake and zoom punches, 0..=1.
    pub fn set_shake(&mut self, scale: f32) {
        self.shake.scale = scale.clamp(0.0, 1.0);
    }
    /// How hard the picture is shaken at the moment, 0..=1.
    pub fn trauma(&self) -> f32 {
        self.shake.strength()
    }
    fn show_ground(&mut self, mesh: &Brush) {
        let Self { terrain, fonts, layers, .. } = self;
        let theme = terrain.palette.theme;
        layers.ground.show(mesh, fit(terrain.half), |layer| {
            signs::notices(layer, terrain, theme, fonts);
        });
    }

    /// Shows one frame. `events` are what [`View::advance`] just returned; `local_aim` is the
    /// point in the world under the local player's cursor, which their gun follows without delay.
    pub fn update(
        &mut self,
        dt: f64,
        view: &View,
        frame: &Frame,
        events: &[GameEvent],
        aims: &[(PlayerId, Vec2)],
        seats: &[(PlayerId, usize)],
    ) {
        // A long hitch should not fling particles across the screen.
        let dt = (dt as f32).min(0.05);
        self.time += dt;
        self.root.set_visible(true);

        let map = (view.map.started, view.map.def.name.clone());
        if self.map.as_ref() != Some(&map) {
            self.map = Some(map);
            self.load(&view.map.def);
        }

        let clock = view.map.time_at(frame.present);
        self.terrain.update(clock, &frame.crumbles, &frame.plates, &frame.bricks, dt);
        self.elements.update(dt);
        // They are elsewhere already.
        for event in events {
            if let GameEvent::Spawned { id, .. } = event {
                self.elements.wet.forget(*id);
            }
        }
        self.update_blobs(view, frame, aims, dt);
        for event in events {
            self.react(view, event);
        }
        let plays = |id: &PlayerId| view.roster.get(id).is_some_and(|r| !r.spectator);
        self.blobs.retain(|id, _| plays(id));
        self.props.update(view, &frame.props, self.terrain.palette.line, dt);
        let color = |id| self.blobs.get(&id).map_or(Color::WHITE, |b: &Blob| b.look.color);
        self.bullets.update(&frame.bullets, color, dt, &mut self.particles);
        self.tags.update(dt);
        self.strays.update(view, frame);
        if let Some(pass) = &mut self.pass {
            pass.2 += dt;
        }
        match frame.objective {
            Objective::Bomb { carrier: Some(_), fuse } => self.fuse = self.fuse.max(fuse),
            _ => self.fuse = 0,
        }
        self.speech.retain(|_, (_, age)| {
            *age += dt;
            *age < hill::SPEECH_LIFE
        });
        self.update_particles(view, frame, dt);
        self.place_camera(dt);
        self.paint(view, frame, seats);
    }

    fn load(&mut self, map: &MapDef) {
        self.terrain = Terrain::new(map);
        self.elements = Elements::new(map);
        self.particles.clear();
        self.stains.clear();
        self.bullets.clear();
        self.props.clear();
        self.layers.props.clear();
        self.layers.slabs.clear();
        self.tags.clear();
        self.strays.clear();
        (self.finale, self.last_death, self.pass) = (None, None, None);
        let palette = &theme::scenery(map.theme);
        let show = |layer: &Layer, paint: &dyn Fn(&mut Brush)| {
            let mut brush = Brush::default();
            paint(&mut brush);
            layer.show(&brush);
        };
        show(&self.layers.far, &|b| backdrop::paint_far(b, map.theme, palette));
        show(&self.layers.near, &|b| backdrop::paint_near(b, map.theme, palette));
        let (mut shadow, mut ground) = <(Brush, Brush)>::default();
        self.terrain.paint_static(&mut shadow, &mut ground);
        self.layers.ground_shadow.show(&shadow);
        self.show_ground(&ground);
        dressing::wall(&self.layers.tags, map.theme, &self.fonts);
        // Maps of the same theme have different posters, whichever their names are.
        let sum = |h: u32, c: u8| h.wrapping_mul(59).wrapping_add(c as u32);
        let which = (map.name.bytes().fold(0, sum) >> 7) as usize;
        let tone = mix(palette.sky[1], palette.near, 0.4);
        dressing::print_headlines(&self.layers.far, map.theme, which, &self.fonts, tone);
        let lit = theme::lightest(palette);
        let site = colors::site(map.theme);
        let seed = map.theme as u8 as f32;
        self.layers.billboard.0.paint(seed, &site, palette.near, lit);
    }

    fn update_blobs(&mut self, view: &View, frame: &Frame, aims: &[(PlayerId, Vec2)], dt: f32) {
        let (mut center, mut n) = (v2(0.0, 0.0), 0.0);
        for p in &frame.players {
            let id = p.state.id;
            let Some(entry) = view.roster.get(&id) else { continue };
            let blob = self
                .blobs
                .entry(id)
                .or_insert_with(|| Blob::new(id, Look::new(entry, view.setup.mutators)));
            blob.look = Look::new(entry, view.setup.mutators);
            let mut p = p.clone();
            if let Some((_, point)) = aims.iter().find(|a| a.0 == id) {
                p.aim = (*point - p.pos).normalize_or(Vec2::from_angle(p.aim)).angle();
            }
            let around =
                view.map.def.ambience(p.pos, p.state.radius.get(), view.map.time_at(frame.present));
            blob.update(&p, around.gravity < 0.0, dt, &mut self.particles.rng);
            if !blob.alive {
                self.elements.wet.forget(id);
            } else if self.elements.wet.crossed(id, around.water).is_some() {
                effects::splash(&mut self.particles, blob.pos, blob.vel);
            }
            if blob.alive {
                blob.emit(dt, &mut self.particles);
            }
            if view.is_local(id) && blob.alive {
                (center, n) = (center + blob.pos, n + 1.0);
            }
        }
        if n > 0.0 {
            self.focus += (center / n - self.focus) * (dt * 2.5).min(1.0);
        }
    }

    fn update_particles(&mut self, view: &View, frame: &Frame, dt: f32) {
        if self.terrain.has_lava() && self.particles.rng.chance(24.0, dt) {
            let rng = &mut self.particles.rng;
            for spot in self.terrain.lava_spots(|| rng.unit()) {
                effects::ember(&mut self.particles, spot);
            }
        }
        if frame.closing > 0.0 {
            let safe = px(view.map.def.safe_half_size(frame.closing));
            zone::emit(&mut self.particles, safe, dt);
        }
        let terrain = &self.terrain;
        let splashes = self.particles.update(dt, |p| terrain.solid(p));
        for s in splashes {
            let seed = (self.particles.rng.unit() * 1e6) as u32;
            let r = (s.size * 0.95).max(5.0);
            self.stains.goo(&self.terrain.pieces, s.piece, s.pos, s.normal, r, s.color, seed);
        }
    }

    fn place_camera(&mut self, dt: f32) {
        let Shaken { offset, roll, zoom } = self.shake.update(dt);
        // Quickly towards the action, slowly back.
        let mut pull = 0.0;
        if let Some((_, age)) = &mut self.finale {
            *age += dt;
            let t = *age / FINALE_SECONDS;
            pull = (t * 9.0).min(1.0) * (1.0 - ((t - 0.45) / 0.55).clamp(0.0, 1.0)).powi(2);
            pull = pull * pull * (3.0 - 2.0 * pull) * self.shake.scale;
        }
        let center = self.finale.map_or(v2(0.0, 0.0), |f| f.0);
        if self.finale.is_some_and(|f| f.1 > FINALE_SECONDS) {
            self.finale = None;
        }
        let zoom = 1.0 + zoom + FINALE_ZOOM * pull;
        let at = |scale: f32, offset: Vector2, roll: f32| {
            Transform2D::from_angle_scale_skew_origin(
                roll,
                Vector2::ONE * scale,
                0.0,
                SCREEN * 0.5 + offset,
            )
        };
        let fit = fit(self.terrain.half);
        let drift = center * (fit * (1.0 - zoom));
        self.layers.world.set_transform(at(fit * zoom, offset + drift, roll));
        self.layers.ground.focus(Some(zoom), window_scale(&self.root));
        self.layers.backdrop.set_transform(at(
            1.0 + (zoom - 1.0) * 0.4,
            offset * 0.3 + drift * 0.3,
            0.0,
        ));
        // By whole pixels, so that pictures stay sharp.
        let shift = |k: f32| {
            let most = Vector2::ONE * finish::PARALLAX;
            Transform2D::IDENTITY.translated((self.focus * -k).clamp(-most, most).round())
        };
        let [far, near] = &self.layers.scene;
        far.set_transform(shift(0.008));
        self.layers.moving.set_transform(shift(0.018));
        near.set_transform(shift(0.032));
    }

    fn paint(&mut self, view: &View, frame: &Frame, seats: &[(PlayerId, usize)]) {
        let t = self.time;
        let Brushes { moving, dots, wash, shadow, movers, main, glow, over } = &mut self.brushes;
        for b in [&mut *dots, &mut *wash, &mut *shadow, &mut *movers, &mut *main, &mut *glow] {
            b.clear();
        }
        over.clear();
        moving.clear();
        let terrain = &self.terrain;
        let theme = view.map.def.theme;
        // Only when somebody takes a picture of it.
        if self.layers.billboard.0.update(t) {
            backdrop::paint_moving(moving, theme, &theme::scenery(theme), t);
            self.layers.moving.show(moving);
        }

        dressing::air(shadow, theme, terrain.half, t);
        terrain.paint_pits(shadow, dots, t);
        let clock = view.map.time_at(frame.present);
        elements::paint_zones(shadow, dots, glow, &view.map.def, clock, t);
        hill::paint_hill(
            view,
            &frame.objective,
            &self.blobs,
            t,
            shadow,
            dots,
            main,
            glow,
            over,
            &mut self.text,
        );
        elements::paint_fields(shadow, dots, glow, &view.map.def, clock, t);
        terrain.paint_hazards(shadow, glow, view.map.time_at(frame.present));

        // Painter's order, in as few meshes as possible.
        let mut cast = Brush::default();
        terrain.paint_moving(shadow, movers, Some(&mut self.layers.slabs), clock);
        self.layers.slabs.sweep();
        self.stains.paint(&terrain.pieces, main);
        if let Some(stains) = self.stains.still(&terrain.pieces) {
            self.layers.stains.show(&stains);
        }
        elements::paint_portals(main, glow, &view.map.def, &self.elements.portals, t);
        terrain.paint_pads(&mut cast, main, glow, t);
        elements::paint_plates(main, glow, &view.map.def, &frame.plates);
        elements::paint_magnets(main, glow, &view.map.def, clock, t);
        elements::paint_cannons(main, glow, &view.map.def, &self.elements.cannons, clock);
        let look = |id| self.blobs.get(&id).map(|b| b.look);
        elements::paint_gadgets(&frame.gadgets, look, shadow, main, glow, t);
        let ropes = main.points.len();
        self.props.paint(view, frame, &mut cast, &mut self.layers.props, main, glow, t);
        main.wear(ropes);
        self.layers.props.sweep();
        self.bullets.paint_trails(main, glow);
        let alive = |own: bool| {
            let blobs = self.blobs.iter();
            blobs.filter(move |(id, b)| b.alive && view.is_local(**id) == own)
        };
        for b in frame.bullets.iter().filter(|b| b.state.kind.contains(BulletFlags::TETHER)) {
            if let Some(owner) = self.blobs.get(&b.state.owner).filter(|o| o.alive) {
                elements::paint_tongue(main, owner.pos, px(b.pos), t);
            }
        }
        let color = |id| self.blobs.get(&id).map_or(Color::WHITE, |b: &Blob| b.look.color);
        // Nothing hides a player: of the water, only its dots are in front of them.
        elements::paint_water(main, wash, glow, &view.map.def, terrain, t);
        self.particles.draw_behind(main);
        self.particles.draw(main, glow);
        self.bullets.paint(&frame.bullets, color, true, main, glow);
        for (&id, blob) in alive(false).chain(alive(true)) {
            let own = view.is_local(id);
            if let Some(team) = view.roster.get(&id).and_then(|r| r.team) {
                hill::paint_rim(blob, team, main);
            }
            blob.paint(&mut cast, main, glow);
            elements::paint_moons(main, id, blob, if own { frame.own_tick } else { frame.tick });
        }
        elements::paint_cannon_fronts(main, &view.map.def, &self.elements.cannons, clock);
        elements::paint_beams(main, glow, &view.map.def, clock, t);
        self.bullets.paint(&frame.bullets, color, false, main, glow);
        shadow.append(&cast, brush::Xf::IDENTITY);

        if frame.closing > 0.0 {
            let safe = px(view.map.def.safe_half_size(frame.closing));
            zone::paint(over, wash, glow, terrain.half, safe, t);
        }
        // The people here come first, so that others make room for their names.
        let mut players: Vec<_> = frame.players.iter().collect();
        players.sort_by_key(|p| !view.is_local(p.state.id));
        for p in players {
            let id = p.state.id;
            let (Some(blob), Some(entry)) = (self.blobs.get(&id), view.roster.get(&id)) else {
                continue;
            };
            if blob.alive {
                let several = view.locals.len() > 1;
                let you = view.is_local(id).then(|| tags::Marker {
                    seat: seats.iter().find(|s| s.0 == id).filter(|_| several).map(|s| s.1),
                    color: if several { blob.look.color } else { brush::rgb(colors::YELLOW) },
                });
                let lives = match &frame.objective {
                    Objective::Lives(l) => l.iter().find(|l| l.0 == id).map(|l| l.1),
                    _ => None,
                };
                let extra = tags::Extra {
                    team: entry.team,
                    level: entry.bot_level,
                    lives: lives.map(|l| (l, view.setup.lives)),
                    king: matches!(&frame.objective, Objective::Hill { owner: Some(o), .. }
                        if *o == entry.side() && view.setup.hill.is_some_and(|h| h.contains(p.pos))),
                };
                self.tags.paint_status(
                    blob,
                    &p.state,
                    &entry.name,
                    you,
                    extra,
                    terrain.half,
                    t,
                    over,
                    &mut self.text,
                );
            }
        }
        self.strays.paint(
            view,
            frame,
            &self.blobs,
            seats,
            terrain.half,
            self.tags.follow,
            over,
            &mut self.text,
        );
        if let Objective::Bomb { carrier: Some(id), fuse } = frame.objective
            && let Some(blob) = self.blobs.get(&id).filter(|b| b.alive)
        {
            let rate = tumblefire_core::TICK_RATE as f32;
            let (left, total) = (fuse as f32 / rate, self.fuse.max(fuse) as f32 / rate);
            let own = view.is_local(id);
            hill::paint_bomb(blob, left, total, own, t, shadow, glow, over, &mut self.text);
        }
        if let Some((Some(from), to, age)) = self.pass
            && let (Some(from), Some(to)) = (self.blobs.get(&from), self.blobs.get(&to))
        {
            hill::paint_pass(from.pos, to.pos, age, over, glow);
        }
        for (id, &(words, age)) in &self.speech {
            if let Some(blob) = self.blobs.get(id).filter(|b| b.alive) {
                hill::paint_speech(blob, words, age, terrain.half, over, &mut self.text);
            }
        }
        self.tags.paint_emotes(&self.blobs, over);
        self.tags.paint_numbers(&mut self.text);

        self.layers.dots.show(dots);
        self.layers.wash.show(wash);
        self.layers.shadow.show(shadow);
        self.layers.movers.show(movers);
        self.layers.main.show(main);
        self.layers.glow.show(glow);
        self.layers.over.show(over);
        self.text.show(&self.layers.labels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_round_is_seen_where_it_happens() {
        let (left, middle, right) = (v2(-960.0, 100.0), v2(0.0, 0.0), v2(700.0, -50.0));
        let nobody = std::iter::empty;
        // Decided by a knock-out just now, not by one long ago.
        assert_eq!(finale(None, [right].into_iter(), Some((left, 20.0)), 20.3), Some(left));
        assert_eq!(finale(None, [right].into_iter(), Some((left, 20.0)), 40.0), None);
        assert_eq!(finale(None, nobody(), None, 40.0), None);
        // By the hill: whoever of the winners is on it, whatever happened elsewhere.
        for death in [None, Some((left, 20.0)), Some((left, 39.9))] {
            assert_eq!(finale(Some(right), [middle, right].into_iter(), death, 40.0), Some(right));
            assert_eq!(finale(Some(right), nobody(), death, 40.0), None);
        }
    }
}
