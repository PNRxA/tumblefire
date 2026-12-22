//! The map being edited: selection, undo and redo.

use super::model::{self, Selection};
use std::rc::Rc;
use tumblefire_core::protocol::MapDef;

/// Steps that can be undone. A map takes some 10 kB.
const DEPTH: usize = 1000;

#[derive(Clone)]
struct State {
    map: Rc<MapDef>,
    sel: Selection,
}

/// What a change was about. Several in a row about the same thing are undone in one go, such as
/// while a number is being dragged.
pub type Topic = &'static str;

pub struct Doc {
    map: Rc<MapDef>,
    pub sel: Selection,
    undo: Vec<State>,
    redo: Vec<State>,
    topic: Option<Topic>,
    /// Before the change that is under way, while the mouse is held.
    before: Option<State>,
    /// Goes up with every change, also of the kind that is not finished yet.
    rev: u64,
}

impl Doc {
    pub fn new(map: MapDef) -> Self {
        Self {
            map: Rc::new(map),
            sel: Selection::new(),
            undo: vec![],
            redo: vec![],
            topic: None,
            before: None,
            rev: 1,
        }
    }

    pub fn map(&self) -> &MapDef {
        &self.map
    }
    pub fn rev(&self) -> u64 {
        self.rev
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    #[cfg(test)]
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    fn state(&self) -> State {
        State { map: self.map.clone(), sel: self.sel.clone() }
    }
    fn set(&mut self, map: MapDef) {
        self.map = Rc::new(map);
        self.rev += 1;
        self.tidy();
    }
    /// Nothing that is gone stays selected.
    fn tidy(&mut self) {
        let map = &self.map;
        self.sel.retain(|&i| model::exists(map, i));
    }
    fn push(&mut self, before: State) {
        self.undo.push(before);
        if self.undo.len() > DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Replaces the map as one step, unless nothing is different. With a topic, the step becomes
    /// part of the previous one if that was about the same.
    pub fn change(&mut self, topic: Option<Topic>, map: MapDef) -> bool {
        self.finish();
        if map == *self.map {
            return false;
        }
        if topic.is_none() || topic != self.topic {
            self.push(self.state());
        }
        self.topic = topic;
        self.redo.clear();
        self.set(map);
        true
    }
    /// The next change is a step of its own, whatever it is about.
    pub fn pause(&mut self) {
        self.topic = None;
    }

    /// Selects something; not a step by itself.
    pub fn select(&mut self, sel: Selection) {
        if sel != self.sel {
            self.sel = sel;
            self.topic = None;
        }
        self.tidy();
    }

    /// A change that goes on until [`Doc::finish`]: shows how things would be.
    pub fn preview(&mut self, map: MapDef) {
        if self.before.is_none() {
            self.before = Some(self.state());
        }
        if map != *self.map {
            self.set(map);
        }
    }
    /// Makes one step out of what was previewed.
    pub fn finish(&mut self) {
        if let Some(before) = self.before.take()
            && before.map != self.map
        {
            self.push(before);
            self.topic = None;
        }
    }
    /// Forgets what was previewed.
    pub fn cancel(&mut self) {
        if let Some(before) = self.before.take() {
            self.go_to(before);
        }
    }

    fn go_to(&mut self, state: State) {
        self.map = state.map;
        self.sel = state.sel;
        self.rev += 1;
        self.topic = None;
        self.tidy();
    }
    pub fn undo(&mut self) -> bool {
        self.finish();
        let Some(state) = self.undo.pop() else { return false };
        self.redo.push(self.state());
        self.go_to(state);
        true
    }
    pub fn redo(&mut self) -> bool {
        self.finish();
        let Some(state) = self.redo.pop() else { return false };
        self.undo.push(self.state());
        self.go_to(state);
        true
    }
}
