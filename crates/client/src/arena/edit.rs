//! Showing a map that is being edited, or a picture of one: the arena without a room.

use super::*;
use crate::view::PropView;
use std::sync::OnceLock;
use tumblefire_core::room::RoomConfig;

/// They have no effect here.
static SETTINGS: OnceLock<RoomSettings> = OnceLock::new();

/// Which part of the world is shown where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Of the world, m.
    pub center: Vec2,
    /// Where that is on the canvas.
    pub at: Vector2,
    /// Pixels per metre.
    pub zoom: f32,
}

impl Camera {
    pub fn to_screen(self, p: Vec2) -> Vector2 {
        let d = p - self.center;
        self.at + v2(d.x, d.y) * self.zoom
    }
    pub fn to_world(self, p: Vector2) -> Vec2 {
        let d = (p - self.at) / self.zoom;
        self.center + Vec2 { x: d.x, y: d.y }
    }
    /// So that all of a map can be seen, as in a game.
    pub fn whole(map: &MapDef, size: Vector2) -> Self {
        let zoom = (size.x * 0.5 / map.half_size.x).min(size.y * 0.5 / map.half_size.y);
        Self { center: Vec2::ZERO, at: size * 0.5, zoom }
    }
}

/// A map without anybody on it, seen at the moment it starts.
pub fn view_of(map: MapDef) -> View {
    View::new(Welcome {
        version: PROTOCOL_VERSION,
        you: 0,
        tick: 0,
        tick_rate: 0,
        snapshot_rate: 0,
        room: RoomInfo {
            code: String::new(),
            private: true,
            max_players: 1,
            points_to_win: 1,
            bot_fill: 0,
            founded_private: true,
        },
        map: MapInstance { started: 0, def: map },
        extra_props: vec![],
        roster: vec![],
        phase: PhaseInfo::default(),
        rejoin: RejoinToken(0),
        settings: Box::new(
            SETTINGS.get_or_init(|| RoomConfig::default().initial_settings()).clone(),
        ),
        setup: RoundSetup::default(),
        team_scores: vec![],
        host: None,
    })
}

/// Everything where the map says it is.
pub fn still(map: &MapDef) -> Frame {
    let prop = |(i, p): (usize, &PropDef)| PropView {
        state: PropState {
            id: i as PropId,
            pos: p.pos.into(),
            rot: p.rot.into(),
            hp: 1.0f32.into(),
        },
        pos: p.pos,
        rot: p.rot,
    };
    Frame { props: map.props.iter().enumerate().map(prop).collect(), ..Default::default() }
}

impl Arena {
    /// Like [`Arena::update`], with a camera of one's own. `changed`: the map is a different one
    /// than before.
    pub fn show_map(
        &mut self,
        dt: f64,
        view: &View,
        frame: &Frame,
        events: &[GameEvent],
        changed: bool,
        camera: Camera,
    ) {
        let dt = (dt as f32).min(0.05);
        self.time += dt;
        self.root.set_visible(true);
        let map = &view.map.def;
        // The scenery takes long to paint, and hardly ever changes.
        let scenery = (0, format!("{:?} {:?}", map.theme, map.half_size));
        if self.map.as_ref() != Some(&scenery) {
            self.map = Some(scenery);
            self.load(map);
        } else if changed {
            self.terrain = Terrain::new(map);
            self.elements = Elements::new(map);
            self.props.clear();
            self.stains.clear();
            let (mut shadow, mut ground) = <(Brush, Brush)>::default();
            self.terrain.paint_static(&mut shadow, &mut ground);
            self.layers.ground_shadow.show(&shadow);
            self.show_ground(&ground);
        }
        self.terrain.update(
            view.map.time_at(frame.present),
            &frame.crumbles,
            &frame.plates,
            &frame.bricks,
            dt,
        );
        self.elements.update(dt);
        for event in events {
            self.react(view, event);
        }
        self.props.update(view, &frame.props, self.terrain.palette.line, dt);
        self.tags.update(dt);
        self.update_particles(view, frame, dt);
        let shake = self.shake.update(dt).offset * (camera.zoom / PIXELS_PER_METRE);
        self.finale = None;

        let origin = camera.to_screen(Vec2::ZERO) + shake;
        let at = |scale: f32| {
            Transform2D::from_angle_scale_skew_origin(0.0, Vector2::ONE * scale, 0.0, origin)
        };
        let scale = camera.zoom / PIXELS_PER_METRE;
        self.layers.world.set_transform(at(scale));
        self.layers.backdrop.set_transform(at(scale / fit(self.terrain.half)));
        self.layers.ground.focus(None, 1.0);
        let [far, near] = &self.layers.scene;
        for layer in [far, &self.layers.moving, near] {
            layer.set_transform(Transform2D::IDENTITY);
        }
        self.paint(view, frame, &[]);
    }

    /// For pictures of single things.
    pub fn hide_backdrop(&mut self) {
        let mut rs = godot::classes::RenderingServer::singleton();
        rs.canvas_item_set_visible(self.layers.backdrop.rid(), false);
    }
}
