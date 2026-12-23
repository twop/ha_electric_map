//! Project data model. This is the single source of truth for the JSON file format;
//! `schema/project.schema.json` is generated from these types (see `schema_is_up_to_date` test).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

/// A 2D point `[x, y]` in project units. X grows to the right, Y grows downwards.
pub type Pt = [f64; 2];

/// A whole house: floors with drawings, breaker panels and electrical items.
#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Optional path/URL of the JSON schema, for editor autocompletion.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// File format version.
    pub version: u32,
    pub name: String,
    /// Unit of every coordinate and size in the file.
    #[serde(default)]
    pub units: Units,
    /// Floors, in display order (e.g. basement first).
    #[serde(default)]
    pub floors: Vec<Floor>,
    #[serde(default)]
    pub panels: Vec<Panel>,
    /// Outlets, switches, lights, appliances…
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Units {
    /// Inches (displayed as feet and inches).
    #[default]
    #[serde(rename = "in")]
    Inches,
    /// Millimeters (displayed as mm / m).
    #[serde(rename = "mm")]
    Millimeters,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Floor {
    /// Unique id, referenced by items and panels.
    pub id: String,
    pub name: String,
    /// The floor plan drawing, true to size.
    #[serde(default)]
    pub shapes: Vec<Shape>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    /// Thick line, for walls.
    Wall,
    /// Thin line, for fixtures, cabinets, outlines.
    #[default]
    Thin,
    /// Dashed thin line, for hidden/overhead things.
    Dashed,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn default_text_size() -> f64 {
    6.0
}

/// A drawing primitive of the floor plan. Angles are in degrees, clockwise from +X.
#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Shape {
    Line {
        from: Pt,
        to: Pt,
        #[serde(default, skip_serializing_if = "is_default")]
        style: LineStyle,
    },
    Polyline {
        points: Vec<Pt>,
        #[serde(default, skip_serializing_if = "is_default")]
        closed: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        style: LineStyle,
    },
    Rect {
        /// Top-left corner.
        at: Pt,
        /// `[width, height]`.
        size: Pt,
        #[serde(default, skip_serializing_if = "is_default")]
        style: LineStyle,
    },
    Circle {
        center: Pt,
        radius: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        style: LineStyle,
    },
    /// Circular arc, e.g. a door swing.
    Arc {
        center: Pt,
        radius: f64,
        /// Start angle (degrees).
        start: f64,
        /// End angle (degrees); the arc is drawn clockwise from `start` to `end`.
        end: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        style: LineStyle,
    },
    /// Swing door in the wall opening from `hinge` to `latch` (width = their distance).
    /// Drawn as a gap in the wall, the door leaf and its quarter-circle swing.
    Door {
        hinge: Pt,
        latch: Pt,
        #[serde(default)]
        swing: DoorSwing,
    },
    /// Annotation text, anchored at its center.
    Text {
        at: Pt,
        text: String,
        /// Font size in project units.
        #[serde(default = "default_text_size")]
        size: f64,
    },
}

/// Which side of the hinge→latch line a door opens to (as seen from the hinge, Y down).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum DoorSwing {
    Left,
    #[default]
    Right,
}

impl DoorSwing {
    pub fn flipped(self) -> Self {
        match self {
            DoorSwing::Left => DoorSwing::Right,
            DoorSwing::Right => DoorSwing::Left,
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PanelLayout {
    /// North American: odd slots on the left, even on the right; multi-pole breakers stack vertically (n, n+2).
    #[default]
    TwoColumn,
    /// DIN rail rows: slots numbered left to right, `modules_per_row` per row; multi-pole breakers are side by side.
    Rows,
}

fn default_modules_per_row() -> u32 {
    12
}
fn is_default_modules(v: &u32) -> bool {
    *v == default_modules_per_row()
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// Unique id, e.g. "A".
    pub id: String,
    pub name: String,
    /// Total number of slots (or DIN modules).
    pub slots: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout: PanelLayout,
    /// Only used by the `rows` layout.
    #[serde(
        default = "default_modules_per_row",
        skip_serializing_if = "is_default_modules"
    )]
    pub modules_per_row: u32,
    /// `two-column` only: which column holds the odd slots (1, 3, 5…).
    #[serde(default, skip_serializing_if = "is_default")]
    pub odd_side: Side,
    /// `two-column` only: whether slot 1 is in the top or the bottom row.
    #[serde(default, skip_serializing_if = "is_default")]
    pub first_slot: VEnd,
    /// Floor the panel is drawn on (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    /// Position on that floor (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Pt>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default)]
    pub breakers: Vec<Breaker>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// Top or bottom.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum VEnd {
    #[default]
    Top,
    Bottom,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Breaker {
    /// Unique id across all panels, referenced by items (e.g. "A1").
    pub id: String,
    /// Occupied slot numbers (1-based). One per pole.
    pub slots: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amps: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Free-form annotations (e.g. "type": "GFCI").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    #[default]
    Outlet,
    Switch,
    Light,
    /// Large appliance drawn as a box of `size`.
    Appliance,
    Junction,
    Other,
    /// Decorative light bulb (drawn subdued), usually controlled by switches.
    Bulb,
    /// 3-way / 4-way switch controlling the same lights as another switch.
    #[serde(rename = "secondary-switch")]
    SecondarySwitch,
}

impl ItemKind {
    pub const ALL: [ItemKind; 8] = [
        ItemKind::Outlet,
        ItemKind::Switch,
        ItemKind::Light,
        ItemKind::Appliance,
        ItemKind::SecondarySwitch,
        ItemKind::Bulb,
        ItemKind::Junction,
        ItemKind::Other,
    ];

    /// Switches can control other items (`Item::controls`).
    pub fn is_switch(self) -> bool {
        matches!(self, ItemKind::Switch | ItemKind::SecondarySwitch)
    }

    /// Bulbs and secondary switches have no breaker of their own: bulbs are powered
    /// through their switch, secondary switches through their partner switch.
    pub fn powered_by_switch(self) -> bool {
        matches!(self, ItemKind::Bulb | ItemKind::SecondarySwitch)
    }

    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Outlet => "outlet",
            ItemKind::Switch => "switch",
            ItemKind::Light => "light",
            ItemKind::Appliance => "appliance",
            ItemKind::Junction => "junction",
            ItemKind::Other => "other",
            ItemKind::Bulb => "bulb",
            ItemKind::SecondarySwitch => "secondary-switch",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ItemKind::Outlet => "Outlet",
            ItemKind::Switch => "Switch",
            ItemKind::Light => "Light",
            ItemKind::Appliance => "Appliance",
            ItemKind::Junction => "Junction box",
            ItemKind::Other => "Other",
            ItemKind::Bulb => "Light bulb",
            ItemKind::SecondarySwitch => "Secondary switch",
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Unique id.
    pub id: String,
    pub kind: ItemKind,
    /// Id of the floor this item is on.
    pub floor: String,
    /// Position (center for appliances).
    pub at: Pt,
    /// Rotation in degrees, clockwise.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Id of the breaker feeding this item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaker: Option<String>,
    /// `[width, depth]` of an appliance box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Pt>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Free-form annotations (e.g. "height": "42\"").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// Switches only: ids of the items (lights, bulbs, outlets…) this switch controls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<String>,
}

impl Project {
    pub fn new(name: &str, units: Units) -> Self {
        Project {
            schema: None,
            version: FORMAT_VERSION,
            name: name.to_string(),
            units,
            floors: vec![Floor {
                id: "floor-1".into(),
                name: "Floor 1".into(),
                shapes: vec![],
            }],
            panels: vec![],
            items: vec![],
        }
    }

    pub fn floor_index(&self, id: &str) -> Option<usize> {
        self.floors.iter().position(|f| f.id == id)
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn panel(&self, id: &str) -> Option<&Panel> {
        self.panels.iter().find(|p| p.id == id)
    }

    pub fn panel_mut(&mut self, id: &str) -> Option<&mut Panel> {
        self.panels.iter_mut().find(|p| p.id == id)
    }

    /// Finds a breaker and the panel containing it.
    pub fn breaker(&self, id: &str) -> Option<(&Panel, &Breaker)> {
        self.panels
            .iter()
            .find_map(|p| p.breakers.iter().find(|b| b.id == id).map(|b| (p, b)))
    }

    pub fn breaker_mut(&mut self, id: &str) -> Option<&mut Breaker> {
        self.panels
            .iter_mut()
            .flat_map(|p| p.breakers.iter_mut())
            .find(|b| b.id == id)
    }

    /// For bulbs and secondary switches: the switch they get their power from. For a
    /// bulb that's a switch controlling it; for a secondary switch, another switch
    /// controlling any of the same lights (its 3/4-way partner).
    pub fn power_source<'a>(&'a self, item: &'a Item) -> Option<&'a Item> {
        match item.kind {
            ItemKind::Bulb => self.switches_of(&item.id).find(|w| w.breaker.is_some()),
            ItemKind::SecondarySwitch => self.items.iter().find(|w| {
                w.kind.is_switch()
                    && w.id != item.id
                    && w.breaker.is_some()
                    && w.controls.iter().any(|c| item.controls.contains(c))
            }),
            _ => None,
        }
    }

    /// The breaker feeding an item: its own, or for bulbs / secondary switches
    /// the one of the switch powering them.
    pub fn effective_breaker<'a>(&'a self, item: &'a Item) -> Option<&'a str> {
        if item.kind.powered_by_switch() {
            self.power_source(item).and_then(|w| w.breaker.as_deref())
        } else {
            item.breaker.as_deref()
        }
    }

    /// Items on a circuit, including bulbs powered through a switch on it.
    pub fn items_on_breaker<'a>(&'a self, breaker: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.items
            .iter()
            .filter(move |i| self.effective_breaker(i) == Some(breaker))
    }

    fn id_taken(&self, id: &str) -> bool {
        self.items.iter().any(|i| i.id == id)
            || self.floors.iter().any(|f| f.id == id)
            || self
                .panels
                .iter()
                .any(|p| p.id == id || p.breakers.iter().any(|b| b.id == id))
    }

    /// Returns `base` if unused, otherwise `base-2`, `base-3`, …
    pub fn unique_id(&self, base: &str) -> String {
        if !self.id_taken(base) {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| !self.id_taken(id))
            .unwrap()
    }

    /// Next free `prefix-N` id, with N counting from 1.
    pub fn next_id(&self, prefix: &str) -> String {
        (1..)
            .map(|n| format!("{prefix}-{n}"))
            .find(|id| !self.id_taken(id))
            .unwrap()
    }

    /// Renames a breaker and every item reference to it.
    pub fn rename_breaker(&mut self, old: &str, new: &str) {
        if let Some(b) = self.breaker_mut(old) {
            b.id = new.to_string();
        }
        for item in &mut self.items {
            if item.breaker.as_deref() == Some(old) {
                item.breaker = Some(new.to_string());
            }
        }
    }

    pub fn delete_breaker(&mut self, id: &str) {
        for p in &mut self.panels {
            p.breakers.retain(|b| b.id != id);
        }
        for item in &mut self.items {
            if item.breaker.as_deref() == Some(id) {
                item.breaker = None;
            }
        }
    }

    pub fn delete_panel(&mut self, id: &str) {
        let breakers: Vec<String> = self
            .panel(id)
            .map(|p| p.breakers.iter().map(|b| b.id.clone()).collect())
            .unwrap_or_default();
        for b in breakers {
            self.delete_breaker(&b);
        }
        self.panels.retain(|p| p.id != id);
    }

    /// Deletes a floor with its items; panels on it are kept but un-placed.
    pub fn delete_floor(&mut self, id: &str) {
        self.floors.retain(|f| f.id != id);
        self.items.retain(|i| i.floor != id);
        for p in &mut self.panels {
            if p.floor.as_deref() == Some(id) {
                p.floor = None;
                p.at = None;
            }
        }
    }

    /// Changes the unit system, converting every coordinate and size.
    pub fn convert_units(&mut self, to: Units) {
        let k = to.per_inch() / self.units.per_inch();
        self.units = to;
        let s = |p: &mut Pt| {
            p[0] *= k;
            p[1] *= k;
        };
        for f in &mut self.floors {
            for shape in &mut f.shapes {
                match shape {
                    Shape::Line { from, to, .. } => {
                        s(from);
                        s(to);
                    }
                    Shape::Polyline { points, .. } => points.iter_mut().for_each(s),
                    Shape::Rect { at, size, .. } => {
                        s(at);
                        s(size);
                    }
                    Shape::Arc { center, radius, .. } | Shape::Circle { center, radius, .. } => {
                        s(center);
                        *radius *= k;
                    }
                    Shape::Door { hinge, latch, .. } => {
                        s(hinge);
                        s(latch);
                    }
                    Shape::Text { at, size, .. } => {
                        s(at);
                        *size *= k;
                    }
                }
            }
        }
        for i in &mut self.items {
            s(&mut i.at);
            if let Some(sz) = &mut i.size {
                s(sz);
            }
        }
        for p in &mut self.panels {
            if let Some(at) = &mut p.at {
                s(at);
            }
        }
    }

    pub fn rename_item(&mut self, old: &str, new: &str) {
        for i in &mut self.items {
            if i.id == old {
                i.id = new.to_string();
            }
            for c in &mut i.controls {
                if c == old {
                    *c = new.to_string();
                }
            }
        }
    }

    /// Deletes an item and any switch links to it.
    pub fn delete_item(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        for i in &mut self.items {
            i.controls.retain(|c| c != id);
        }
    }

    /// Switches controlling item `id`.
    pub fn switches_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.items
            .iter()
            .filter(move |i| i.controls.iter().any(|c| c == id))
    }

    pub fn rename_panel(&mut self, old: &str, new: &str) {
        if let Some(p) = self.panel_mut(old) {
            p.id = new.to_string();
        }
    }
}

/// Position of a slot inside a panel grid: `(row, column)`, both 0-based.
pub fn slot_cell(panel: &Panel, slot: u32) -> (u32, u32) {
    let i = slot.saturating_sub(1);
    match panel.layout {
        PanelLayout::TwoColumn => {
            let rows = panel.slots.div_ceil(2);
            let row = if panel.first_slot == VEnd::Bottom {
                rows - 1 - i / 2
            } else {
                i / 2
            };
            let col = if panel.odd_side == Side::Right {
                1 - i % 2
            } else {
                i % 2
            };
            (row, col)
        }
        PanelLayout::Rows => {
            let per = panel.modules_per_row.max(1);
            (i / per, i % per)
        }
    }
}

/// Grid size of a panel: `(rows, columns)`.
pub fn panel_grid(panel: &Panel) -> (u32, u32) {
    match panel.layout {
        PanelLayout::TwoColumn => (panel.slots.div_ceil(2), 2),
        PanelLayout::Rows => {
            let per = panel.modules_per_row.max(1);
            (panel.slots.div_ceil(per), per)
        }
    }
}

/// Slots taken by a breaker with `poles` poles whose first slot is `first`, or `None`
/// if it would not fit (off the panel, or wrapping to the next row in `rows` layout).
pub fn pole_slots(panel: &Panel, first: u32, poles: u32) -> Option<Vec<u32>> {
    let step = match panel.layout {
        PanelLayout::TwoColumn => 2,
        PanelLayout::Rows => 1,
    };
    let slots: Vec<u32> = (0..poles.max(1)).map(|k| first + k * step).collect();
    if first == 0 || *slots.last().unwrap() > panel.slots {
        return None;
    }
    if panel.layout == PanelLayout::Rows {
        let row = slot_cell(panel, first).0;
        if slots.iter().any(|&s| slot_cell(panel, s).0 != row) {
            return None;
        }
    }
    Some(slots)
}

/// Which breaker occupies `slot`, if any.
pub fn breaker_at(panel: &Panel, slot: u32) -> Option<&Breaker> {
    panel.breakers.iter().find(|b| b.slots.contains(&slot))
}

/// Can `slots` be used by breaker `except` (i.e. not occupied by any other breaker)?
pub fn slots_free(panel: &Panel, slots: &[u32], except: Option<&str>) -> bool {
    slots.iter().all(|s| match breaker_at(panel, *s) {
        None => true,
        Some(b) => Some(b.id.as_str()) == except,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(layout: PanelLayout, slots: u32) -> Panel {
        Panel {
            id: "A".into(),
            name: "A".into(),
            slots,
            layout,
            modules_per_row: 12,
            odd_side: Side::Left,
            first_slot: VEnd::Top,
            floor: None,
            at: None,
            notes: String::new(),
            breakers: vec![],
        }
    }

    #[test]
    fn two_column_orientation() {
        // Leviton-style card: odd slots on the right, slot 1 at the bottom.
        let mut p = panel(PanelLayout::TwoColumn, 30);
        p.odd_side = Side::Right;
        p.first_slot = VEnd::Bottom;
        assert_eq!(slot_cell(&p, 1), (14, 1));
        assert_eq!(slot_cell(&p, 2), (14, 0));
        assert_eq!(slot_cell(&p, 29), (0, 1));
        assert_eq!(slot_cell(&p, 30), (0, 0));
        // 2-pole breakers still stack vertically.
        assert_eq!(pole_slots(&p, 20, 2), Some(vec![20, 22]));
        assert_eq!(slot_cell(&p, 22).0 + 1, slot_cell(&p, 20).0);
    }

    #[test]
    fn two_column_slot_math() {
        let p = panel(PanelLayout::TwoColumn, 32);
        assert_eq!(panel_grid(&p), (16, 2));
        assert_eq!(slot_cell(&p, 1), (0, 0));
        assert_eq!(slot_cell(&p, 2), (0, 1));
        assert_eq!(slot_cell(&p, 3), (1, 0));
        assert_eq!(slot_cell(&p, 32), (15, 1));
        assert_eq!(pole_slots(&p, 2, 2), Some(vec![2, 4]));
        assert_eq!(pole_slots(&p, 31, 2), None);
        assert_eq!(pole_slots(&p, 29, 2), Some(vec![29, 31]));
    }

    #[test]
    fn rows_slot_math() {
        let p = panel(PanelLayout::Rows, 24);
        assert_eq!(panel_grid(&p), (2, 12));
        assert_eq!(slot_cell(&p, 13), (1, 0));
        assert_eq!(pole_slots(&p, 11, 2), Some(vec![11, 12]));
        assert_eq!(pole_slots(&p, 12, 2), None, "must not wrap rows");
        assert_eq!(pole_slots(&p, 22, 3), Some(vec![22, 23, 24]));
    }

    #[test]
    fn bulbs_are_on_their_switchs_circuit() {
        let p: Project = serde_json::from_str(include_str!("../examples/demo-house.json")).unwrap();
        let bulb = p.item("bulb-1").unwrap();
        assert_eq!(bulb.breaker, None);
        let sw_breaker = p
            .switches_of("bulb-1")
            .find_map(|w| w.breaker.clone())
            .unwrap();
        assert_eq!(p.effective_breaker(bulb), Some(sw_breaker.as_str()));
        assert!(p.items_on_breaker(&sw_breaker).any(|i| i.id == "bulb-1"));
        // The hall secondary switch shares the living room lights with "Living light".
        let secondary = p.item("switch-5").unwrap();
        assert_eq!(secondary.breaker, None);
        assert_eq!(
            p.power_source(secondary).map(|w| w.id.as_str()),
            Some("switch-3")
        );
        assert_eq!(p.effective_breaker(secondary), Some(sw_breaker.as_str()));
    }

    #[test]
    fn switch_links_follow_renames_and_deletes() {
        let mut p: Project =
            serde_json::from_str(include_str!("../examples/demo-house.json")).unwrap();
        assert!(
            p.switches_of("bulb-1").count() >= 2,
            "primary + secondary switch"
        );
        p.rename_item("bulb-1", "sconce-left");
        assert!(p.switches_of("bulb-1").next().is_none());
        assert_eq!(p.switches_of("sconce-left").count(), 2);
        p.delete_item("sconce-left");
        assert!(
            p.items
                .iter()
                .all(|i| !i.controls.iter().any(|c| c == "sconce-left"))
        );
    }

    #[test]
    fn renames_propagate() {
        let mut p: Project =
            serde_json::from_str(include_str!("../examples/demo-house.json")).unwrap();
        let (bid, iid) = {
            let i = p.items.iter().find(|i| i.breaker.is_some()).unwrap();
            (i.breaker.clone().unwrap(), i.id.clone())
        };
        p.rename_breaker(&bid, "ZZ");
        assert_eq!(p.item(&iid).unwrap().breaker.as_deref(), Some("ZZ"));
        p.delete_breaker("ZZ");
        assert_eq!(p.item(&iid).unwrap().breaker, None);
    }
}
