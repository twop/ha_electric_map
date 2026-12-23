//! Shared app state, provided as context. All fields are `Copy` signals.

use dioxus::prelude::*;

use crate::geometry::{BBox, floor_bbox, shape_bbox, translate_shape};
use crate::model::{Item, ItemKind, Project, Pt, Shape};

const HISTORY_LIMIT: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Edit,
    View,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Screen {
    Start,
    Loading,
    Main,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Floor(usize),
    Panels,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Sel {
    None,
    /// `(floor index, shape index)`
    Shape(usize, usize),
    Item(String),
    Panel(String),
    Breaker(String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Tool {
    Select,
    Line,
    Polyline,
    Rect,
    Circle,
    Arc,
    Door,
    Text,
    Item(ItemKind),
    PlacePanel(String),
}

impl Tool {
    pub fn is_drawing(&self) -> bool {
        matches!(
            self,
            Tool::Line | Tool::Polyline | Tool::Rect | Tool::Circle | Tool::Arc | Tool::Door
        )
    }
}

/// Floor view transform: world point `p` is drawn at screen `(p - origin) * zoom`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub ox: f64,
    pub oy: f64,
    /// Screen pixels per project unit.
    pub zoom: f64,
    /// Canvas size in pixels.
    pub w: f64,
    pub h: f64,
}

impl View {
    pub fn to_world(self, sx: f64, sy: f64) -> Pt {
        [self.ox + sx / self.zoom, self.oy + sy / self.zoom]
    }

    /// Zooms by `factor` keeping screen point `(sx, sy)` fixed.
    pub fn zoom_at(&mut self, factor: f64, sx: f64, sy: f64) {
        let before = self.to_world(sx, sy);
        self.zoom = (self.zoom * factor).clamp(0.005, 200.0);
        self.ox = before[0] - sx / self.zoom;
        self.oy = before[1] - sy / self.zoom;
    }

    pub fn fit(&mut self, bb: BBox, fallback: f64) {
        let bb = if bb.is_empty() {
            BBox {
                min: [0.0, 0.0],
                max: [fallback, fallback],
            }
        } else {
            bb
        };
        let bw = (bb.max[0] - bb.min[0]).max(1.0);
        let bh = (bb.max[1] - bb.min[1]).max(1.0);
        let (w, h) = (self.w.max(50.0), self.h.max(50.0));
        self.zoom = (w / (bw * 1.1)).min(h / (bh * 1.1));
        self.ox = (bb.min[0] + bb.max[0]) / 2.0 - w / 2.0 / self.zoom;
        self.oy = (bb.min[1] + bb.max[1]) / 2.0 - h / 2.0 / self.zoom;
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Toast {
    pub message: String,
    pub error: bool,
    /// Distinguishes repeated identical messages (for auto-dismiss).
    pub id: u64,
}

/// Saving to Home Assistant (see `crate::ha`).
#[derive(Clone, PartialEq, Debug)]
pub enum SaveState {
    Idle,
    Saving,
    Failed(String),
    /// The file changed elsewhere since it was loaded; waits for Reload or Overwrite.
    Conflict,
}

#[derive(Clone, Copy, PartialEq)]
pub struct App {
    pub project: Signal<Project>,
    pub screen: Signal<Screen>,
    undo: Signal<Vec<Project>>,
    redo: Signal<Vec<Project>>,
    pub mode: Signal<Mode>,
    /// Viewer opened via `?mode=view`: no way to switch to editing.
    pub view_only: bool,
    pub page: Signal<Page>,
    pub sel: Signal<Sel>,
    pub tool: Signal<Tool>,
    /// Breaker id while in "assign items" mode.
    pub assign: Signal<Option<String>>,
    /// Switch id while in "link lights" mode (clicking items toggles `controls`).
    pub link: Signal<Option<String>>,
    pub view: Signal<View>,
    /// Points placed so far by a drawing tool.
    pub draft: Signal<Vec<Pt>>,
    /// Snapped cursor position on the floor (editor).
    pub cursor: Signal<Option<Pt>>,
    pub toast: Signal<Option<Toast>>,
    /// Focus the text input of the next inspector (a label was just placed).
    pub focus_text: Signal<bool>,
    /// In-app clipboard (⌘C / ⌘V).
    pub clipboard: Signal<Option<ClipState>>,
    /// Running inside Home Assistant with the integration: saves go to HA.
    pub ha: bool,
    /// ETag of the version in HA that `saved` corresponds to.
    pub remote_etag: Signal<Option<String>>,
    /// The project as last saved to (or loaded from) HA.
    pub saved: Signal<Option<Project>>,
    pub save_state: Signal<SaveState>,
    pub autosave: Signal<bool>,
}

/// A copied item or drawing shape.
#[derive(Clone, PartialEq, Debug)]
pub enum Clip {
    Item(Item),
    Shape(Shape),
}

/// Copied things paste here, unless the mouse is over the plan.
#[derive(Clone, PartialEq, Debug)]
pub struct ClipState {
    pub clip: Clip,
    /// How many times it was pasted (each paste without a cursor moves one step further).
    pub pastes: u32,
}

impl App {
    pub fn new(view_only: bool, ha: bool) -> Self {
        App {
            project: Signal::new(Project::new("New house", Default::default())),
            screen: Signal::new(Screen::Start),
            undo: Signal::new(vec![]),
            redo: Signal::new(vec![]),
            mode: Signal::new(if view_only { Mode::View } else { Mode::Edit }),
            view_only,
            page: Signal::new(Page::Floor(0)),
            sel: Signal::new(Sel::None),
            tool: Signal::new(Tool::Select),
            assign: Signal::new(None),
            link: Signal::new(None),
            view: Signal::new(View {
                ox: 0.0,
                oy: 0.0,
                zoom: 1.0,
                w: 0.0,
                h: 0.0,
            }),
            draft: Signal::new(vec![]),
            cursor: Signal::new(None),
            toast: Signal::new(None),
            focus_text: Signal::new(false),
            clipboard: Signal::new(None),
            ha,
            remote_etag: Signal::new(None),
            saved: Signal::new(None),
            save_state: Signal::new(SaveState::Idle),
            autosave: Signal::new(crate::io::autosave_enabled()),
        }
    }

    pub fn editing(&self) -> bool {
        *self.mode.read() == Mode::Edit
    }

    /// Replaces the whole project (open / new / load) and resets editor state.
    pub fn load(mut self, p: Project) {
        let problems = crate::validate::validate(&p);
        self.project.set(p);
        self.undo.write().clear();
        self.redo.write().clear();
        self.sel.set(Sel::None);
        self.tool.set(Tool::Select);
        self.assign.set(None);
        self.link.set(None);
        self.draft.write().clear();
        self.screen.set(Screen::Main);
        self.show_floor(0);
        // The button that triggered this (start screen) is about to disappear.
        crate::ui::widgets::focus_root();
        if !problems.is_empty() {
            self.error(format!(
                "Loaded with {} problem(s) — see Project panel",
                problems.len()
            ));
        }
    }

    /// Unsaved changes compared to the version in Home Assistant.
    pub fn dirty(&self) -> bool {
        self.saved.read().as_ref() != Some(&*self.project.read())
    }

    /// Takes a newer version saved elsewhere, keeping the current floor and selection if possible.
    pub fn replace_remote(mut self, p: Project) {
        self.project.set(p);
        self.undo.write().clear();
        self.redo.write().clear();
        self.draft.write().clear();
        self.fix_selection();
    }

    /// Records the current project for undo. Call once before a series of `mutate`s.
    pub fn checkpoint(mut self) {
        let snapshot = self.project.read().clone();
        let mut undo = self.undo.write();
        undo.push(snapshot);
        if undo.len() > HISTORY_LIMIT {
            undo.remove(0);
        }
        self.redo.write().clear();
    }

    /// Mutates the project without recording history (e.g. while dragging).
    pub fn mutate(mut self, f: impl FnOnce(&mut Project)) {
        f(&mut self.project.write());
    }

    /// An undoable edit.
    pub fn edit(self, f: impl FnOnce(&mut Project)) {
        self.checkpoint();
        self.mutate(f);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.read().is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.read().is_empty()
    }

    pub fn undo(mut self) {
        let prev = self.undo.write().pop();
        if let Some(prev) = prev {
            let cur = std::mem::replace(&mut *self.project.write(), prev);
            self.redo.write().push(cur);
            self.fix_selection();
        }
    }

    pub fn redo(mut self) {
        let next = self.redo.write().pop();
        if let Some(next) = next {
            let cur = std::mem::replace(&mut *self.project.write(), next);
            self.undo.write().push(cur);
            self.fix_selection();
        }
    }

    /// Drops a selection that no longer points at anything.
    pub fn fix_selection(mut self) {
        let p = self.project.read();
        let ok = match &*self.sel.read() {
            Sel::None => true,
            Sel::Shape(f, i) => p.floors.get(*f).is_some_and(|fl| *i < fl.shapes.len()),
            Sel::Item(id) => p.item(id).is_some(),
            Sel::Panel(id) => p.panel(id).is_some(),
            Sel::Breaker(id) => p.breaker(id).is_some(),
        };
        let floors = p.floors.len();
        drop(p);
        if !ok {
            self.sel.set(Sel::None);
        }
        let page = *self.page.read();
        if let Page::Floor(f) = page
            && f >= floors
            && floors > 0
        {
            self.page.set(Page::Floor(floors - 1));
        }
    }

    pub fn current_floor(&self) -> Option<usize> {
        match *self.page.read() {
            Page::Floor(f) if f < self.project.read().floors.len() => Some(f),
            _ => None,
        }
    }

    /// Switches to a floor and fits it into view.
    pub fn show_floor(mut self, f: usize) {
        self.page.set(Page::Floor(f));
        self.draft.write().clear();
        self.fit();
    }

    pub fn fit(mut self) {
        let Some(f) = self.current_floor() else {
            return;
        };
        let p = self.project.read();
        let bb = floor_bbox(&p, f);
        let fallback = 40.0 * 12.0 * p.units.per_inch();
        drop(p);
        self.view.write().fit(bb, fallback);
    }

    /// Breaker whose circuit should be highlighted.
    pub fn focus_breaker(&self) -> Option<String> {
        if let Some(b) = self.assign.read().clone() {
            return Some(b);
        }
        match &*self.sel.read() {
            Sel::Breaker(b) => Some(b.clone()),
            Sel::Item(i) => {
                let p = self.project.read();
                p.item(i)
                    .and_then(|i| p.effective_breaker(i).map(str::to_string))
            }
            _ => None,
        }
    }

    /// Selects an item and shows its floor.
    pub fn reveal_item(mut self, id: &str) {
        let floor = self
            .project
            .read()
            .item(id)
            .and_then(|i| self.project.read().floor_index(&i.floor));
        if let Some(f) = floor
            && *self.page.read() != Page::Floor(f)
        {
            self.show_floor(f);
        }
        self.sel.set(Sel::Item(id.to_string()));
    }

    pub fn delete_selection(mut self) {
        let sel = self.sel.read().clone();
        match sel {
            Sel::None => return,
            Sel::Shape(f, i) => self.edit(|p| {
                if let Some(fl) = p.floors.get_mut(f)
                    && i < fl.shapes.len()
                {
                    fl.shapes.remove(i);
                }
            }),
            Sel::Item(id) => self.edit(|p| p.delete_item(&id)),
            Sel::Panel(id) => self.edit(|p| p.delete_panel(&id)),
            Sel::Breaker(id) => self.edit(|p| p.delete_breaker(&id)),
        }
        self.sel.set(Sel::None);
        self.assign.set(None);
        self.link.set(None);
    }

    /// Copies the selected item or shape. Returns false if there is nothing copyable.
    pub fn copy(mut self) -> bool {
        let p = self.project.read();
        let clip = match &*self.sel.read() {
            Sel::Item(id) => p.item(id).cloned().map(Clip::Item),
            Sel::Shape(f, i) => p
                .floors
                .get(*f)
                .and_then(|fl| fl.shapes.get(*i))
                .cloned()
                .map(Clip::Shape),
            _ => None,
        };
        drop(p);
        match clip {
            Some(clip) => {
                self.clipboard.set(Some(ClipState { clip, pastes: 0 }));
                true
            }
            None => false,
        }
    }

    /// Pastes the clipboard onto the current floor. With `at_mouse`, the copy is
    /// centered on the mouse when it is over the plan; otherwise (and for duplicate)
    /// it goes next to the original, one step further on each paste.
    pub fn paste(mut self, at_mouse: bool) {
        let Some(floor) = self.current_floor() else {
            self.notify("Open a floor to paste");
            return;
        };
        let Some(mut state) = self.clipboard.peek().clone() else {
            self.notify("Nothing copied yet: select something and press ⌘C");
            return;
        };
        state.pastes += 1;
        let n = state.pastes as f64;
        let cursor = if at_mouse { *self.cursor.peek() } else { None };
        let (floor_id, step) = {
            let p = self.project.read();
            (p.floors[floor].id.clone(), 12.0 * p.units.per_inch())
        };
        let place = |origin: Pt| cursor.unwrap_or([origin[0] + n * step, origin[1] + n * step]);
        match &state.clip {
            Clip::Item(item) => {
                let mut new = item.clone();
                new.id = self.project.read().next_id(item.kind.name());
                new.floor = floor_id;
                new.at = place(item.at);
                // Switch links are not duplicated (a copy would silently control the same lights).
                new.controls.clear();
                let id = new.id.clone();
                self.edit(|p| p.items.push(new));
                self.sel.set(Sel::Item(id));
            }
            Clip::Shape(shape) => {
                let mut bb = BBox::empty();
                shape_bbox(shape, &mut bb);
                let center = [(bb.min[0] + bb.max[0]) / 2.0, (bb.min[1] + bb.max[1]) / 2.0];
                let target = place(center);
                let mut new = shape.clone();
                translate_shape(&mut new, [target[0] - center[0], target[1] - center[1]]);
                self.edit(|p| p.floors[floor].shapes.push(new));
                let idx = self.project.read().floors[floor].shapes.len() - 1;
                self.sel.set(Sel::Shape(floor, idx));
            }
        }
        self.clipboard.set(Some(state));
    }

    /// Shows an informational message that disappears after a few seconds.
    pub fn notify(self, msg: impl Into<String>) {
        self.show_toast(msg.into(), false);
    }

    /// Shows an error that stays until dismissed. Also logged to the console.
    pub fn error(self, msg: impl Into<String>) {
        let msg = msg.into();
        web_sys::console::error_1(&msg.clone().into());
        self.show_toast(msg, true);
    }

    fn show_toast(mut self, message: String, error: bool) {
        let id = self.toast.peek().as_ref().map_or(0, |t| t.id) + 1;
        self.toast.set(Some(Toast { message, error, id }));
        if !error {
            let mut toast = self.toast;
            spawn(async move {
                gloo_timers::future::TimeoutFuture::new(4000).await;
                if toast.peek().as_ref().is_some_and(|t| t.id == id) {
                    toast.set(None);
                }
            });
        }
    }
}
