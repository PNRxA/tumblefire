//! Little screens in the menus on which the real arena runs: scenes for the field guide, maps with
//! bots on them, and still pictures of maps.

use super::kit::*;
use crate::arena::Arena;
use crate::guide::Act;
use crate::net::range::{Habit, Order, Range};
use crate::session::Session;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{Control, ImageTexture, Node, SubViewport, Texture2D};
use godot::prelude::*;
use std::collections::BTreeMap;
use tumblefire_core::protocol::*;

/// What a screen shows.
#[derive(Clone, Copy)]
pub enum Show<'a> {
    /// A blob doing something.
    Scene(&'a MapDef, Act),
    /// Some bots fighting.
    Fight(&'a MapDef),
}

pub struct Screen {
    viewport: Gd<SubViewport>,
    arena: Arena,
    /// What is on, by the name it was given.
    on: Option<(String, Session, Range, f32)>,
}

impl Screen {
    pub fn new(parent: &Gd<Control>, size: (i32, i32)) -> Self {
        let mut viewport = SubViewport::new_alloc();
        viewport.set_size(Vector2i::new(size.0, size.1));
        // The arena always draws on something of this size.
        viewport.set_size_2d_override(Vector2i::new(W as i32, H as i32));
        viewport.set_size_2d_override_stretch(true);
        viewport.set_disable_input(true);
        viewport.set_update_mode(UpdateMode::DISABLED);
        parent.clone().add_child(&viewport);
        let node: Gd<Node> = viewport.clone().upcast();
        let mut arena = Arena::new(node);
        arena.set_shake(0.4);
        Self { viewport, arena, on: None }
    }

    /// Goes on with what is on, or starts it. Call every frame while it can be seen.
    pub fn play(&mut self, name: &str, show: Show, look: PlayerLook, dt: f32) {
        if self.on.as_ref().is_none_or(|o| o.0 != name) {
            let (map, bots) = match show {
                Show::Scene(map, _) => (map, 0),
                Show::Fight(map) => (map, 3),
            };
            // By its name, the arena notices that it is another one.
            let map = MapDef { name: name.into(), ..map.clone() };
            let range = Range::exhibit(map, 11);
            let hello = Hello {
                version: PROTOCOL_VERSION,
                name: String::new(),
                look,
                room: RoomSelector::Quick,
                rejoin: None,
                spectate: false,
            };
            for i in 0..bots {
                let level = BotLevel::ALL[(i + 1) % BotLevel::ALL.len()];
                range.order(Order::AddTarget { habit: Habit::Fighting, level });
            }
            range.order(Order::Feud(true));
            let Some(visitor) = range.join(hello) else { return };
            // Somebody has to be there; in a fight, they play along.
            let fights = matches!(show, Show::Fight(_));
            let mut session = Session::new(0, Box::new(visitor), fights);
            session.predict = false;
            self.on = Some((name.into(), session, range, 0.0));
        }
        let Some((_, session, _, age)) = &mut self.on else { return };
        *age += dt;
        match show {
            Show::Fight(_) => session.autoplay(),
            Show::Scene(_, act) => {
                let (seq, at) = (session.next_seq(0), session.position(0));
                session.send(0, ClientMsg::Input(act.input(seq, *age, at)));
            }
        }
        session.poll(dt as f64);
        let events = session.advance(dt as f64);
        if let Some(view) = &session.view {
            self.arena.update(dt as f64, view, &session.frame, &events, &[], &[]);
        }
        self.viewport.set_update_mode(UpdateMode::ONCE);
    }

    pub fn picture(&self) -> Option<Gd<Texture2D>> {
        self.on.as_ref()?;
        Some(self.viewport.get_texture()?.upcast())
    }
}

/// Still pictures of maps, made one after the other when somebody wants to see them.
pub struct Album {
    screen: Screen,
    pictures: BTreeMap<String, Gd<Texture2D>>,
    /// In the making, for this many frames.
    current: Option<(String, u32)>,
}

impl Album {
    pub fn new(parent: &Gd<Control>) -> Self {
        Self { screen: Screen::new(parent, (480, 270)), pictures: BTreeMap::new(), current: None }
    }

    /// Call every frame while the pictures are wanted.
    pub fn work(&mut self, maps: &[MapDef]) {
        if let Some((name, frames)) = &mut self.current {
            *frames += 1;
            if *frames < 3 {
                return;
            }
            let image = self.screen.viewport.get_texture().and_then(|t| t.get_image());
            if let Some(picture) = image.and_then(|i| ImageTexture::create_from_image(&i)) {
                self.pictures.insert(std::mem::take(name), picture.upcast());
            }
            self.current = None;
        }
        let next = maps.iter().find(|m| !self.pictures.contains_key(&m.name));
        let Some(map) = next else { return };
        let nobody = Act { walk: 0.0, ..Default::default() };
        self.screen.on = None;
        let mut empty = map.clone();
        // Out of the picture.
        empty.spawns = vec![tumblefire_core::math::vec2(0.0, -empty.half_size.y * 2.0)];
        self.screen.play(&map.name, Show::Scene(&empty, nobody), PlayerLook::default(), 0.02);
        self.screen.play(&map.name, Show::Scene(&empty, nobody), PlayerLook::default(), 0.02);
        self.current = Some((map.name.clone(), 0));
    }

    pub fn get(&self, map: &str) -> Option<&Gd<Texture2D>> {
        self.pictures.get(map)
    }
}
