//! Pictures of maps and of the things to put on them, taken with the arena of the game in a
//! viewport of their own.

use super::model;
use crate::arena::Arena;
use crate::arena::edit::{self, Camera};
use crate::ui::kit::{V2, v2};
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{Image, ImageTexture, SubViewport, image};
use godot::prelude::*;
use std::collections::{HashMap, VecDeque};
use tumblefire_core::protocol::MapDef;

pub const THUMBNAIL: V2 = v2(480.0, 270.0);
const ICON: V2 = v2(144.0, 120.0);
/// Pictures taken at the same time.
const ROOMS: usize = 3;

struct Job {
    key: String,
    map: MapDef,
    icon: bool,
    /// The map in the library that it is for.
    file: Option<String>,
}

struct Room {
    viewport: Gd<SubViewport>,
    arena: Arena,
    /// And the frames since.
    job: Option<(Job, u32)>,
}

pub struct Studio {
    /// For icons, and one for thumbnails.
    rooms: Vec<(bool, Room)>,
    queue: VecDeque<Job>,
    pub pictures: HashMap<String, Gd<ImageTexture>>,
}

/// A finished picture to be put into a file: the id of the map, and JPEG data.
pub type Print = (String, Vec<u8>);

impl Studio {
    pub fn new(parent: &Gd<Node>) -> Self {
        let room = |icon: bool| {
            let mut viewport = SubViewport::new_alloc();
            let size = if icon { ICON } else { THUMBNAIL };
            viewport.set_size(Vector2i::new(size.x as i32, size.y as i32));
            viewport.set_transparent_background(icon);
            viewport.set_update_mode(UpdateMode::DISABLED);
            viewport.set_disable_input(true);
            parent.clone().add_child(&viewport);
            let mut arena = Arena::new(viewport.clone().upcast());
            if icon {
                arena.hide_backdrop();
            }
            (icon, Room { viewport, arena, job: None })
        };
        let rooms = (0..ROOMS).map(|_| room(true)).chain([room(false)]).collect();
        Self { rooms, queue: VecDeque::new(), pictures: HashMap::new() }
    }

    fn wanted(&self, key: &str) -> bool {
        let busy = |r: &(bool, Room)| r.1.job.as_ref().is_some_and(|j| j.0.key == key);
        !self.queue.iter().any(|j| j.key == key) && !self.rooms.iter().any(busy)
    }
    /// A picture of a map, taken when there is time if there is none yet.
    pub fn map(&mut self, key: &str, map: impl FnOnce() -> Option<MapDef>) {
        if !self.pictures.contains_key(key)
            && self.wanted(key)
            && let Some(map) = map()
        {
            self.queue.push_back(Job { key: key.into(), map, icon: false, file: None });
        }
    }
    /// A new picture for a map in the library.
    pub fn portrait(&mut self, key: &str, id: &str, map: &MapDef) {
        self.queue.retain(|j| j.key != key);
        let file = Some(id.to_string());
        self.queue.push_front(Job { key: key.into(), map: map.clone(), icon: false, file });
    }
    pub fn icon(&mut self, key: &str, part: impl FnOnce() -> MapDef) {
        if !self.pictures.contains_key(key) && self.wanted(key) {
            self.queue.push_back(Job { key: key.into(), map: part(), icon: true, file: None });
        }
    }
    pub fn add(&mut self, key: &str, jpeg: &[u8]) {
        let mut image = Image::new_gd();
        let fine = image.load_jpg_from_buffer(&PackedByteArray::from(jpeg));
        if fine == godot::global::Error::OK
            && let Some(texture) = ImageTexture::create_from_image(&image)
        {
            self.pictures.insert(key.into(), texture);
        }
    }

    pub fn update(&mut self) -> Vec<Print> {
        let mut prints = vec![];
        for (icon, room) in &mut self.rooms {
            if let Some((job, age)) = &mut room.job {
                *age += 1;
                if *age < 3 {
                    continue;
                }
                let image = room.viewport.get_texture().and_then(|t| t.get_image());
                if let Some(mut image) = image {
                    if let Some(id) = job.file.take() {
                        image.convert(image::Format::RGB8);
                        let jpeg = image.save_jpg_to_buffer_ex().quality(0.85).done();
                        prints.push((id, jpeg.to_vec()));
                    }
                    if let Some(texture) = ImageTexture::create_from_image(&image) {
                        self.pictures.insert(job.key.clone(), texture);
                    }
                }
                room.job = None;
            }
            let Some(i) = self.queue.iter().position(|j| j.icon == *icon) else { continue };
            let job = self.queue.remove(i).expect("just found");
            room.shoot(&job);
            room.job = Some((job, 0));
        }
        prints
    }
}

impl Room {
    fn shoot(&mut self, job: &Job) {
        let camera = if job.icon { close_up(&job.map) } else { Camera::whole(&job.map, THUMBNAIL) };
        let view = edit::view_of(job.map.clone());
        let frame = edit::still(&view.map.def);
        self.arena.show_map(0.05, &view, &frame, &[], true, camera);
        self.viewport.set_update_mode(UpdateMode::ONCE);
    }
}

fn close_up(part: &MapDef) -> Camera {
    let items = model::all(part);
    let (lo, hi) = model::bounds_of(part, &items).unwrap_or_default();
    let size = hi - lo;
    // Shadows and outlines need some space.
    let zoom = (ICON.x - 26.0) / size.x.max(1.2);
    let zoom = zoom.min((ICON.y - 26.0) / size.y.max(1.0));
    Camera { center: lo.lerp(hi, 0.5), at: ICON / 2.0, zoom }
}
