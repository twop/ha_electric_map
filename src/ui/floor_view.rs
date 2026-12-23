//! The floor plan canvas: rendering, pan/zoom, selection, drawing tools.

use std::collections::HashMap;

use dioxus::prelude::*;

use crate::geometry::*;
use crate::model::{Item, ItemKind, LineStyle, Project, Pt, Shape};
use crate::snap::{Guide, SnapOpts, Snapped, Targets, snap, snap_body};
use crate::state::{App, Sel, Tool};
use crate::ui::symbols::{SYMBOL_R, item_symbol, panel_symbol};

const CANVAS_ID: &str = "plan-canvas";
/// Pointer travel (px) before a press becomes a drag.
const DRAG_THRESHOLD: f64 = 4.0;
/// Endpoint snapping radius (px).
const SNAP_PX: f64 = 8.0;
/// Hit tolerance for lines (px).
const HIT_PX: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
enum DragKind {
    Pan {
        ox: f64,
        oy: f64,
    },
    Item {
        id: String,
        orig: Pt,
    },
    Panel {
        id: String,
        orig: Pt,
    },
    Shape {
        floor: usize,
        idx: usize,
        orig: Shape,
    },
    Handle {
        floor: usize,
        idx: usize,
        handle: usize,
    },
    /// Resize handle of an appliance box (rect handle numbering).
    ItemHandle {
        id: String,
        handle: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Drag {
    start: (f64, f64),
    start_world: Pt,
    kind: DragKind,
    moved: bool,
    /// The pressed shape was already selected (a second click edits it).
    was_selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Pinch {
    dist: f64,
    zoom: f64,
}

/// Canvas-relative pixel position of a client point.
fn canvas_offset(cx: f64, cy: f64) -> (f64, f64) {
    let rect = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(CANVAS_ID))
        .map(|e| e.get_bounding_client_rect());
    match rect {
        Some(r) => (cx - r.left(), cy - r.top()),
        None => (cx, cy),
    }
}

fn capture_pointer(id: i32) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(CANVAS_ID))
    {
        let _ = el.set_pointer_capture(id);
    }
}

/// What is under world point `p`. Items and panels win over drawing shapes.
fn hit_test(p: &Project, floor: usize, pt: Pt, zoom: f64) -> Option<Sel> {
    let f = p.floors.get(floor)?;
    let sym_tol = (SYMBOL_R + 2.0) / zoom;
    if let Some(item) = p
        .items
        .iter()
        .rev()
        .filter(|i| i.floor == f.id && item_box(i).is_none())
        .find(|i| item_hit(i, pt, sym_tol))
    {
        return Some(Sel::Item(item.id.clone()));
    }
    for panel in &p.panels {
        if let (Some(fid), Some(at)) = (&panel.floor, panel.at)
            && *fid == f.id
            && dist(at, pt) <= sym_tol * 1.3
        {
            return Some(Sel::Panel(panel.id.clone()));
        }
    }
    if let Some(item) = p
        .items
        .iter()
        .rev()
        .filter(|i| i.floor == f.id && item_box(i).is_some())
        .find(|i| item_hit(i, pt, sym_tol))
    {
        return Some(Sel::Item(item.id.clone()));
    }
    let tol = HIT_PX / zoom;
    f.shapes
        .iter()
        .enumerate()
        .map(|(i, s)| (i, shape_distance(s, pt)))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| Sel::Shape(floor, i))
}

/// Snap targets on a floor: shape endpoints and edges, items and panels.
/// `skip_shape` / `skip_item` exclude the thing being dragged.
fn snap_targets(
    p: &Project,
    floor: usize,
    skip_shape: Option<usize>,
    skip_item: Option<&str>,
    extra: &[Pt],
) -> Targets {
    let mut t = Targets::default();
    let Some(f) = p.floors.get(floor) else {
        return t;
    };
    for (i, s) in f.shapes.iter().enumerate() {
        if Some(i) == skip_shape {
            continue;
        }
        t.points.extend(snap_points(s));
        t.align.extend(snap_points(s));
        match s {
            Shape::Line { from, to, .. } => t.segments.push((*from, *to)),
            Shape::Polyline { points, closed, .. } => {
                t.segments.extend(points.windows(2).map(|w| (w[0], w[1])));
                if *closed && points.len() > 2 {
                    t.segments.push((points[points.len() - 1], points[0]));
                }
            }
            Shape::Rect { at, size, .. } => {
                let c = rect_corners(*at, *size);
                t.segments.extend((0..4).map(|k| (c[k], c[(k + 1) % 4])));
            }
            // Doors sit on walls: only their hinge/latch points are snap targets.
            Shape::Arc { .. } | Shape::Circle { .. } | Shape::Door { .. } | Shape::Text { .. } => {}
        }
    }
    for i in p
        .items
        .iter()
        .filter(|i| i.floor == f.id && Some(i.id.as_str()) != skip_item)
    {
        t.points.push(i.at);
        // Appliance boxes snap like rectangles: corners and edges.
        if let Some(c) = item_corners(i) {
            t.points.extend(c);
            t.segments.extend((0..4).map(|k| (c[k], c[(k + 1) % 4])));
        }
    }
    t.points.extend(
        p.panels
            .iter()
            .filter(|x| {
                x.floor.as_deref() == Some(f.id.as_str()) && Some(x.id.as_str()) != skip_item
            })
            .filter_map(|x| x.at),
    );
    t.points.extend_from_slice(extra);
    t.align.extend_from_slice(extra);
    t
}

#[allow(clippy::too_many_arguments)]
fn snap_at(
    p: &Project,
    floor: usize,
    pt: Pt,
    anchor: Option<Pt>,
    zoom: f64,
    opts: SnapOpts,
    skip_shape: Option<usize>,
    skip_item: Option<&str>,
    extra: &[Pt],
) -> Snapped {
    let t = snap_targets(p, floor, skip_shape, skip_item, extra);
    snap(&t, pt, anchor, SNAP_PX / zoom, p.units.snap_step(), opts)
}

fn render_guide(g: &Guide, zoom: f64) -> Element {
    let dash = format!("{} {}", 4.0 / zoom, 3.0 / zoom);
    let r = 4.0 / zoom;
    match g {
        Guide::Point(p) => rsx! {
            rect { class: "snap-point", x: p[0] - r, y: p[1] - r, width: 2.0 * r, height: 2.0 * r }
        },
        Guide::Align { from, to } => {
            // Extend a little past both ends so short guides stay visible.
            let len = dist(*from, *to).max(1e-9);
            let ext = 12.0 / zoom;
            let d = [(to[0] - from[0]) / len, (to[1] - from[1]) / len];
            let (a, b) = (
                [from[0] - d[0] * ext, from[1] - d[1] * ext],
                [to[0] + d[0] * ext, to[1] + d[1] * ext],
            );
            rsx! {
                line { class: "guide", x1: a[0], y1: a[1], x2: b[0], y2: b[1], stroke_dasharray: dash }
                path { class: "guide-mark", d: "M {from[0] - r} {from[1] - r} L {from[0] + r} {from[1] + r} M {from[0] - r} {from[1] + r} L {from[0] + r} {from[1] - r}" }
            }
        }
        Guide::Segment(a, b) => rsx! {
            line { class: "guide-segment", x1: a[0], y1: a[1], x2: b[0], y2: b[1] }
        },
    }
}

fn style_class(s: LineStyle) -> &'static str {
    match s {
        LineStyle::Wall => "wall",
        LineStyle::Thin => "thin",
        LineStyle::Dashed => "dashed",
    }
}

fn render_shape(shape: &Shape, class: &str, zoom: f64) -> Element {
    let dash = format!("{} {}", 5.0 / zoom, 4.0 / zoom);
    match shape {
        Shape::Line { from, to, style } => rsx! {
            line { class: "{class} {style_class(*style)}", x1: from[0], y1: from[1], x2: to[0], y2: to[1],
                stroke_dasharray: if *style == LineStyle::Dashed { dash.clone() } }
        },
        Shape::Polyline {
            points,
            closed,
            style,
        } => {
            let pts: Vec<String> = points
                .iter()
                .map(|p| format!("{},{}", p[0], p[1]))
                .collect();
            let pts = pts.join(" ");
            let dash = (*style == LineStyle::Dashed).then_some(dash);
            if *closed {
                rsx! { polygon { class: "{class} {style_class(*style)}", points: pts, stroke_dasharray: dash } }
            } else {
                rsx! { polyline { class: "{class} {style_class(*style)}", points: pts, stroke_dasharray: dash } }
            }
        }
        Shape::Rect { at, size, style } => rsx! {
            rect { class: "{class} {style_class(*style)}", x: at[0], y: at[1], width: size[0], height: size[1],
                stroke_dasharray: if *style == LineStyle::Dashed { dash.clone() } }
        },
        Shape::Arc {
            center,
            radius,
            start,
            end,
            style,
        } => rsx! {
            path { class: "{class} {style_class(*style)}", d: arc_path(*center, *radius, *start, *end),
                stroke_dasharray: if *style == LineStyle::Dashed { dash.clone() } }
        },
        Shape::Door {
            hinge,
            latch,
            swing,
        } => {
            // The wall under the opening is hidden (an empty gap); the leaf is drawn slightly
            // ajar towards `swing`, and a dotted line closes its tip back to the latch.
            let tip = door_leaf_tip(*hinge, *latch, *swing);
            let dots = format!("{} {}", 1.5 / zoom, 3.0 / zoom);
            rsx! {
                line { class: "door-gap", x1: hinge[0], y1: hinge[1], x2: latch[0], y2: latch[1] }
                line { class: "{class} door leaf", x1: hinge[0], y1: hinge[1], x2: tip[0], y2: tip[1] }
                line { class: "{class} door closing", x1: tip[0], y1: tip[1], x2: latch[0], y2: latch[1], stroke_dasharray: dots }
            }
        }
        Shape::Circle {
            center,
            radius,
            style,
        } => rsx! {
            circle { class: "{class} {style_class(*style)}", cx: center[0], cy: center[1], r: *radius,
                stroke_dasharray: if *style == LineStyle::Dashed { dash.clone() } }
        },
        Shape::Text { at, text, size } => rsx! {
            text { class: "{class} label", x: at[0], y: at[1], font_size: *size, "{text}" }
        },
    }
}

fn render_item(item: &Item, class: &str, zoom: f64) -> Element {
    let k = 1.0 / zoom;
    if let Some(sz) = item_box(item) {
        let label = if item.label.is_empty() {
            item.id.as_str()
        } else {
            item.label.as_str()
        };
        let fs = (sz[1] * 0.35).min(sz[0] / (label.chars().count().max(1) as f64 * 0.62));
        return rsx! {
            g { class: "item appliance {class}", transform: "translate({item.at[0]} {item.at[1]}) rotate({item.rotation})",
                rect { x: -sz[0] / 2.0, y: -sz[1] / 2.0, width: sz[0], height: sz[1] }
                if fs * zoom >= 6.0 {
                    text { class: "label", x: 0, y: 0, font_size: fs, "{label}" }
                }
            }
        };
    }
    rsx! {
        g { class: "item sym k-{item.kind.name()} {class}", transform: "translate({item.at[0]} {item.at[1]}) rotate({item.rotation}) scale({k})",
            circle { class: "halo", cx: 0, cy: 0, r: SYMBOL_R + 4.0 }
            {item_symbol(item.kind)}
        }
        // Name next to the symbol, upright and at a constant screen size.
        if !item.label.is_empty() {
            text {
                class: "item-label {class}",
                x: item.at[0] + (SYMBOL_R + 4.0) * k,
                y: item.at[1],
                font_size: 10.0 * k,
                "{item.label}"
            }
        }
    }
}

/// A "nice" scale bar length (in project units) about `target_px` wide.
fn scale_bar(p: &Project, zoom: f64) -> (f64, String) {
    let steps: &[f64] = match p.units {
        crate::model::Units::Inches => {
            &[1.0, 3.0, 6.0, 12.0, 24.0, 60.0, 120.0, 240.0, 600.0, 1200.0]
        }
        crate::model::Units::Millimeters => &[
            10.0, 50.0, 100.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
        ],
    };
    let len = steps
        .iter()
        .copied()
        .find(|s| s * zoom >= 80.0)
        .unwrap_or(*steps.last().unwrap());
    (len, p.units.format(len))
}

#[component]
pub fn FloorView(floor: usize) -> Element {
    let mut app = use_context::<App>();
    let mut drag = use_signal(|| None::<Drag>);
    let mut pointers = use_signal(HashMap::<i32, (f64, f64)>::new);
    let mut pinch = use_signal(|| None::<Pinch>);
    let mut fitted = use_signal(|| false);
    // What the pointer is over, for hover feedback.
    let mut hover = use_signal(|| None::<Sel>);
    let mut over_handle = use_signal(|| None::<&'static str>);
    // Snap guides to draw (alignment lines, snapped points, lines snapped onto).
    let mut guides = use_signal(Vec::<Guide>::new);
    // Unsnapped pointer position (e.g. to pick the side a door opens to).
    let mut raw_pt = use_signal(|| None::<Pt>);

    let editing = app.editing();
    let tool = app.tool.read().clone();
    let v = *app.view.read();
    let focus = app.focus_breaker();
    let sel = app.sel.read().clone();

    // ---- event handlers ----

    let mut finish_polyline = move |closed: bool| {
        let mut pts = app.draft.read().clone();
        pts.dedup();
        app.draft.write().clear();
        if pts.len() >= 2 {
            let style = LineStyle::Wall;
            app.edit(|p| {
                if let Some(f) = p.floors.get_mut(floor) {
                    f.shapes.push(Shape::Polyline {
                        points: pts,
                        closed,
                        style,
                    });
                }
            });
            let idx = app.project.read().floors[floor].shapes.len() - 1;
            app.sel.set(Sel::Shape(floor, idx));
        }
    };

    // A press-and-release without dragging.
    let mut on_click = move |pt: Pt, opts: SnapOpts| {
        let tool = app.tool.read().clone();
        let zoom = app.view.read().zoom;
        let hit = hit_test(&app.project.read(), floor, pt, zoom);

        if !app.editing() {
            app.sel.set(
                hit.filter(|h| !matches!(h, Sel::Shape(..)))
                    .unwrap_or(Sel::None),
            );
            return;
        }
        if let Some(sw) = app.link.read().clone() {
            if let Some(Sel::Item(id)) = hit {
                let target_is_switch = app
                    .project
                    .read()
                    .item(&id)
                    .is_some_and(|i| i.kind.is_switch());
                if target_is_switch {
                    app.notify("Switches can only control lights, bulbs, outlets and other items");
                } else {
                    app.edit(|p| {
                        if let Some(s) = p.item_mut(&sw) {
                            if let Some(k) = s.controls.iter().position(|c| *c == id) {
                                s.controls.remove(k);
                            } else {
                                s.controls.push(id.clone());
                            }
                        }
                    });
                }
            }
            return;
        }
        if let Some(b) = app.assign.read().clone() {
            if let Some(Sel::Item(id)) = hit {
                if app
                    .project
                    .read()
                    .item(&id)
                    .is_some_and(|i| i.kind.powered_by_switch())
                {
                    app.notify(
                        "Bulbs and secondary switches are powered through their switch: assign that switch instead",
                    );
                    return;
                }
                app.edit(|p| {
                    if let Some(i) = p.item_mut(&id) {
                        i.breaker = if i.breaker.as_deref() == Some(b.as_str()) {
                            None
                        } else {
                            Some(b.clone())
                        };
                    }
                });
            }
            return;
        }

        let draft = app.draft.read().clone();
        let anchor = draft.last().copied();
        let snapped = snap_at(
            &app.project.read(),
            floor,
            pt,
            anchor,
            zoom,
            opts,
            None,
            None,
            &draft,
        )
        .pt;
        let floor_id = app.project.read().floors[floor].id.clone();
        let per_inch = app.project.read().units.per_inch();

        let mut add_shape = move |shape: Shape| {
            app.edit(|p| p.floors[floor].shapes.push(shape));
            let idx = app.project.read().floors[floor].shapes.len() - 1;
            app.draft.write().clear();
            app.sel.set(Sel::Shape(floor, idx));
        };

        match tool {
            Tool::Select => app.sel.set(hit.unwrap_or(Sel::None)),
            Tool::Line => match anchor {
                None => app.draft.write().push(snapped),
                Some(a) if a != snapped => add_shape(Shape::Line {
                    from: a,
                    to: snapped,
                    style: LineStyle::Wall,
                }),
                _ => {}
            },
            Tool::Rect => match anchor {
                None => app.draft.write().push(snapped),
                Some(a) if a[0] != snapped[0] && a[1] != snapped[1] => add_shape(Shape::Rect {
                    at: [a[0].min(snapped[0]), a[1].min(snapped[1])],
                    size: [(a[0] - snapped[0]).abs(), (a[1] - snapped[1]).abs()],
                    style: LineStyle::Thin,
                }),
                _ => {}
            },
            Tool::Polyline => {
                if draft.len() >= 3 && dist(draft[0], snapped) * zoom <= SNAP_PX {
                    finish_polyline(true);
                } else if anchor != Some(snapped) {
                    app.draft.write().push(snapped);
                }
            }
            // Door: hinge, latch, then the side it opens to.
            Tool::Door => match draft.len() {
                0 => app.draft.write().push(snapped),
                1 if snapped != draft[0] => app.draft.write().push(snapped),
                2 => {
                    let swing = door_swing_for(draft[0], draft[1], pt);
                    add_shape(Shape::Door {
                        hinge: draft[0],
                        latch: draft[1],
                        swing,
                    })
                }
                _ => {}
            },
            // Arc: center, then start (sets the radius), then end (clockwise).
            Tool::Arc => match draft.len() {
                0 => app.draft.write().push(snapped),
                1 if snapped != draft[0] => app.draft.write().push(snapped),
                2 => {
                    let c = draft[0];
                    add_shape(Shape::Arc {
                        center: c,
                        radius: round_to(dist(c, draft[1]), 0.01),
                        start: round_to(angle_of(c, draft[1]), 1.0),
                        end: round_to(angle_of(c, snapped), 1.0),
                        style: LineStyle::Thin,
                    })
                }
                _ => {}
            },
            Tool::Circle => match anchor {
                None => app.draft.write().push(snapped),
                Some(c) if c != snapped => add_shape(Shape::Circle {
                    center: c,
                    radius: round_to(dist(c, snapped), 0.01),
                    style: LineStyle::Thin,
                }),
                _ => {}
            },
            Tool::Text => {
                add_shape(Shape::Text {
                    at: snapped,
                    text: "Text".into(),
                    size: 8.0 * per_inch,
                });
                app.focus_text.set(true);
            }
            Tool::Item(kind) => {
                let id = app.project.read().next_id(kind.name());
                let size =
                    (kind == ItemKind::Appliance).then_some([30.0 * per_inch, 30.0 * per_inch]);
                let item = Item {
                    id: id.clone(),
                    kind,
                    floor: floor_id,
                    at: snapped,
                    rotation: 0.0,
                    label: String::new(),
                    breaker: None,
                    size,
                    notes: String::new(),
                    fields: Default::default(),
                    controls: vec![],
                };
                app.edit(|p| p.items.push(item));
                app.sel.set(Sel::Item(id));
            }
            Tool::PlacePanel(id) => {
                app.edit(|p| {
                    if let Some(panel) = p.panel_mut(&id) {
                        panel.floor = Some(floor_id);
                        panel.at = Some(snapped);
                    }
                });
                app.tool.set(Tool::Select);
                app.sel.set(Sel::Panel(id));
            }
        }
    };

    let onpointerdown = move |e: PointerEvent| {
        let c = e.client_coordinates();
        let (sx, sy) = canvas_offset(c.x, c.y);
        pointers.write().insert(e.pointer_id(), (sx, sy));
        capture_pointer(e.pointer_id());
        if pointers.read().len() == 2 {
            let pts: Vec<_> = pointers.read().values().copied().collect();
            let d = ((pts[0].0 - pts[1].0).powi(2) + (pts[0].1 - pts[1].1).powi(2)).sqrt();
            pinch.set(Some(Pinch {
                dist: d.max(1.0),
                zoom: app.view.read().zoom,
            }));
            drag.set(None);
            return;
        }
        let v = *app.view.read();
        let world = v.to_world(sx, sy);
        let mut kind = DragKind::Pan { ox: v.ox, oy: v.oy };
        let prev_sel = app.sel.read().clone();

        let middle = e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Auxiliary);
        if app.editing()
            && *app.tool.read() == Tool::Select
            && app.assign.read().is_none()
            && app.link.read().is_none()
            && !middle
        {
            let p = app.project.read();
            let sel = app.sel.read().clone();
            // Handles of the selected shape / appliance take priority.
            let near = |hs: Vec<Pt>| hs.iter().position(|h| dist(*h, world) * v.zoom <= SNAP_PX);
            let handle = match &sel {
                Sel::Shape(f, i) if *f == floor => p.floors[floor]
                    .shapes
                    .get(*i)
                    .and_then(|s| near(shape_handles(s)))
                    .map(|h| DragKind::Handle {
                        floor,
                        idx: *i,
                        handle: h,
                    }),
                Sel::Item(id) => p
                    .item(id)
                    .filter(|i| i.floor == p.floors[floor].id)
                    .and_then(|i| near(item_handles(i)))
                    .map(|h| DragKind::ItemHandle {
                        id: id.clone(),
                        handle: h,
                    }),
                _ => None,
            };
            if let Some(k) = handle {
                kind = k;
            } else {
                match hit_test(&p, floor, world, v.zoom) {
                    Some(Sel::Item(id)) => {
                        let orig = p.item(&id).map(|i| i.at).unwrap_or(world);
                        kind = DragKind::Item {
                            id: id.clone(),
                            orig,
                        };
                        drop(p);
                        app.sel.set(Sel::Item(id));
                    }
                    Some(Sel::Panel(id)) => {
                        let orig = p.panel(&id).and_then(|x| x.at).unwrap_or(world);
                        kind = DragKind::Panel {
                            id: id.clone(),
                            orig,
                        };
                        drop(p);
                        app.sel.set(Sel::Panel(id));
                    }
                    Some(Sel::Shape(f, idx)) => {
                        kind = DragKind::Shape {
                            floor: f,
                            idx,
                            orig: p.floors[f].shapes[idx].clone(),
                        };
                        drop(p);
                        app.sel.set(Sel::Shape(f, idx));
                    }
                    _ => {}
                }
            }
        }
        let was_selected = match &kind {
            DragKind::Shape { floor, idx, .. } | DragKind::Handle { floor, idx, .. } => {
                prev_sel == Sel::Shape(*floor, *idx)
            }
            _ => false,
        };
        drag.set(Some(Drag {
            start: (sx, sy),
            start_world: world,
            kind,
            moved: false,
            was_selected,
        }));
    };

    let onpointermove = move |e: PointerEvent| {
        let c = e.client_coordinates();
        let (sx, sy) = canvas_offset(c.x, c.y);
        let id = e.pointer_id();
        if pointers.read().contains_key(&id) {
            pointers.write().insert(id, (sx, sy));
        }
        // Two-finger pinch zoom.
        if let Some(pz) = pinch.read().clone() {
            let pts: Vec<_> = pointers.read().values().copied().collect();
            if pts.len() == 2 {
                let d = ((pts[0].0 - pts[1].0).powi(2) + (pts[0].1 - pts[1].1).powi(2)).sqrt();
                let (mx, my) = ((pts[0].0 + pts[1].0) / 2.0, (pts[0].1 + pts[1].1) / 2.0);
                let target = pz.zoom * d / pz.dist;
                let current = app.view.read().zoom;
                app.view.write().zoom_at(target / current, mx, my);
            }
            return;
        }
        let v = *app.view.read();
        let world = v.to_world(sx, sy);
        let opts = SnapOpts {
            ortho: e.modifiers().shift(),
            free: e.modifiers().alt(),
        };

        if app.editing() {
            raw_pt.set(Some(world));
            let draft = app.draft.read().clone();
            let s = snap_at(
                &app.project.read(),
                floor,
                world,
                draft.last().copied(),
                v.zoom,
                opts,
                None,
                None,
                &draft,
            );
            app.cursor.set(Some(s.pt));
            // Guides only matter while placing something.
            let placing = *app.tool.read() != Tool::Select && app.assign.read().is_none();
            let g = if placing { s.guides } else { vec![] };
            if *guides.peek() != g {
                guides.set(g);
            }
        }

        if drag.read().as_ref().is_none_or(|d| !d.moved) {
            let editing = app.editing();
            let pickable = !editing || *app.tool.read() == Tool::Select;
            let (h, on_handle) = if pickable {
                let p = app.project.read();
                // Resize cursor of the selected shape's handle under the pointer.
                let on_handle = match &*app.sel.read() {
                    Sel::Item(id) if editing => p
                        .item(id)
                        .filter(|i| i.floor == p.floors[floor].id)
                        .and_then(|i| {
                            let r = item_rect(i)?;
                            item_handles(i)
                                .iter()
                                .position(|h| dist(*h, world) * v.zoom <= SNAP_PX)
                                .map(|k| handle_cursor(&r, k))
                        }),
                    Sel::Shape(f, i) if *f == floor && editing => {
                        p.floors[floor].shapes.get(*i).and_then(|s| {
                            shape_handles(s)
                                .iter()
                                .position(|h| dist(*h, world) * v.zoom <= SNAP_PX)
                                .map(|k| handle_cursor(s, k))
                        })
                    }
                    _ => None,
                };
                let mut h = hit_test(&p, floor, world, v.zoom);
                // Drawings are only interactive while editing (and not while assigning).
                if !editing || app.assign.read().is_some() || app.link.read().is_some() {
                    h = h.filter(|h| !matches!(h, Sel::Shape(..)));
                }
                (h, on_handle)
            } else {
                (None, None)
            };
            if *hover.peek() != h {
                hover.set(h);
            }
            if *over_handle.peek() != on_handle {
                over_handle.set(on_handle);
            }
        }

        let Some(mut d) = drag.read().clone() else {
            return;
        };
        if !d.moved {
            if ((sx - d.start.0).powi(2) + (sy - d.start.1).powi(2)).sqrt() < DRAG_THRESHOLD {
                return;
            }
            d.moved = true;
            if !matches!(d.kind, DragKind::Pan { .. }) {
                app.checkpoint();
            }
            drag.set(Some(d.clone()));
        }
        let delta = [world[0] - d.start_world[0], world[1] - d.start_world[1]];
        match &d.kind {
            DragKind::Pan { ox, oy } => {
                let mut view = app.view.write();
                view.ox = ox - (sx - d.start.0) / view.zoom;
                view.oy = oy - (sy - d.start.1) / view.zoom;
            }
            DragKind::Item { id, orig } => {
                let p = app.project.read();
                // Appliances snap by any corner (like a rect), symbols by their center.
                let keys = p
                    .item(id)
                    .map(|i| Item {
                        at: *orig,
                        ..i.clone()
                    })
                    .and_then(|i| item_corners(&i))
                    .map(|c| [*orig].into_iter().chain(c).collect::<Vec<_>>());
                let (pt, g) = match keys {
                    Some(keys) => {
                        let t = snap_targets(&p, floor, None, Some(id), &[]);
                        let (d, g) = snap_body(
                            &t,
                            &keys,
                            delta,
                            SNAP_PX / v.zoom,
                            p.units.snap_step(),
                            opts,
                        );
                        ([orig[0] + d[0], orig[1] + d[1]], g)
                    }
                    None => {
                        let target = [orig[0] + delta[0], orig[1] + delta[1]];
                        let s = snap_at(
                            &p,
                            floor,
                            target,
                            Some(*orig),
                            v.zoom,
                            opts,
                            None,
                            Some(id),
                            &[],
                        );
                        (s.pt, s.guides)
                    }
                };
                drop(p);
                guides.set(g);
                app.mutate(|p| {
                    if let Some(i) = p.item_mut(id) {
                        i.at = pt;
                    }
                });
            }
            DragKind::Panel { id, orig } => {
                let target = [orig[0] + delta[0], orig[1] + delta[1]];
                let s = snap_at(
                    &app.project.read(),
                    floor,
                    target,
                    Some(*orig),
                    v.zoom,
                    opts,
                    None,
                    Some(id),
                    &[],
                );
                let pt = s.pt;
                guides.set(s.guides);
                app.mutate(|p| {
                    if let Some(x) = p.panel_mut(id) {
                        x.at = Some(pt);
                    }
                });
            }
            DragKind::Shape {
                floor: f,
                idx,
                orig,
            } => {
                // Snap whichever corner/endpoint lands on something; the rest follows.
                let p = app.project.read();
                let t = snap_targets(&p, *f, Some(*idx), None, &[]);
                let keys = match orig {
                    Shape::Text { at, .. } => vec![*at],
                    _ => snap_points(orig),
                };
                let (d, g) = snap_body(
                    &t,
                    &keys,
                    delta,
                    SNAP_PX / v.zoom,
                    p.units.snap_step(),
                    opts,
                );
                drop(p);
                guides.set(g);
                let mut s = orig.clone();
                translate_shape(&mut s, d);
                let (f, idx) = (*f, *idx);
                app.mutate(|p| p.floors[f].shapes[idx] = s);
            }
            DragKind::Handle {
                floor: f,
                idx,
                handle,
            } => {
                let (f, idx, handle) = (*f, *idx, *handle);
                let p = app.project.read();
                let shape = p.floors[f].shapes[idx].clone();
                let hs = shape_handles(&shape);
                // Ortho relative to the neighbouring handle (or the center).
                let anchor = match &shape {
                    Shape::Arc { center, .. } | Shape::Circle { center, .. } => Some(*center),
                    Shape::Rect { .. } => None,
                    _ if hs.len() > 1 => Some(hs[if handle == 0 { 1 } else { handle - 1 }]),
                    _ => None,
                };
                // Snap to everything except this shape, plus its other handles.
                let mut extra = hs.clone();
                extra.remove(handle);
                let sn = snap_at(&p, f, world, anchor, v.zoom, opts, Some(idx), None, &extra);
                let pt = sn.pt;
                drop(p);
                guides.set(sn.guides);
                app.mutate(|p| set_handle(&mut p.floors[f].shapes[idx], handle, pt));
            }
            DragKind::ItemHandle { id, handle } => {
                let p = app.project.read();
                let Some(item) = p.item(id) else { return };
                let mut extra = item_handles(item);
                extra.remove(*handle);
                let sn = snap_at(&p, floor, world, None, v.zoom, opts, None, Some(id), &extra);
                drop(p);
                guides.set(sn.guides);
                let handle = *handle;
                app.mutate(|p| {
                    if let Some(i) = p.item_mut(id) {
                        set_item_handle(i, handle, sn.pt);
                    }
                });
            }
        }
    };

    let onpointerup = move |e: PointerEvent| {
        pointers.write().remove(&e.pointer_id());
        if pinch.read().is_some() {
            if pointers.read().is_empty() {
                pinch.set(None);
            }
            return;
        }
        let Some(d) = drag.read().clone() else { return };
        drag.set(None);
        if d.moved {
            guides.set(vec![]);
        }
        if !d.moved {
            let opts = SnapOpts {
                ortho: e.modifiers().shift(),
                free: e.modifiers().alt(),
            };
            on_click(d.start_world, opts);
            // Clicking a selected label again (or double-clicking it) edits its text.
            if let (true, Sel::Shape(f, i)) = (d.was_selected, app.sel.read().clone()) {
                let is_text = matches!(
                    app.project
                        .read()
                        .floors
                        .get(f)
                        .and_then(|fl| fl.shapes.get(i)),
                    Some(Shape::Text { .. })
                );
                if is_text {
                    crate::ui::widgets::focus_input(crate::ui::inspector::TEXT_INPUT_ID);
                }
            }
        }
    };

    let onpointercancel = move |e: PointerEvent| {
        pointers.write().remove(&e.pointer_id());
        pinch.set(None);
        drag.set(None);
    };

    let onwheel = move |e: WheelEvent| {
        e.prevent_default();
        let c = e.client_coordinates();
        let (sx, sy) = canvas_offset(c.x, c.y);
        let dy = match e.delta() {
            dioxus::html::geometry::WheelDelta::Pixels(v) => v.y,
            dioxus::html::geometry::WheelDelta::Lines(v) => v.y * 16.0,
            dioxus::html::geometry::WheelDelta::Pages(v) => v.y * 400.0,
        };
        let factor = (-dy * 0.0025).exp();
        app.view.write().zoom_at(factor, sx, sy);
    };

    let onresize = move |e: ResizeEvent| {
        if let Ok(size) = e.get_content_box_size() {
            {
                let mut view = app.view.write();
                view.w = size.width;
                view.h = size.height;
            }
            if !*fitted.read() && size.width > 0.0 {
                fitted.set(true);
                app.fit();
            }
        }
    };

    // ---- rendering ----

    let p = app.project.read();
    let Some(f) = p.floors.get(floor) else {
        return rsx! { div { class: "empty", "No floor" } };
    };
    let zoom = v.zoom;
    let (vw, vh) = (v.w.max(1.0) / zoom, v.h.max(1.0) / zoom);

    // Grid (editor only), skipped when too dense.
    let mut grid_lines = Vec::new();
    if editing {
        let major = p.units.grid_step();
        if major * zoom >= 12.0 {
            let x0 = (v.ox / major).floor() as i64;
            let x1 = ((v.ox + vw) / major).ceil() as i64;
            for i in x0..=x1 {
                let x = i as f64 * major;
                grid_lines.push((x, v.oy, x, v.oy + vh));
            }
            let y0 = (v.oy / major).floor() as i64;
            let y1 = ((v.oy + vh) / major).ceil() as i64;
            for i in y0..=y1 {
                let y = i as f64 * major;
                grid_lines.push((v.ox, y, v.ox + vw, y));
            }
        }
    }

    let items: Vec<&Item> = p.items.iter().filter(|i| i.floor == f.id).collect();
    let hovered = hover.read().clone();
    // Switch links to show: for the switch being linked/selected, or for the
    // selected light (its switches). Lines are drawn between items on this floor.
    let link_switch = app.link.read().clone().or_else(|| match &sel {
        Sel::Item(id) if p.item(id).is_some_and(|i| i.kind.is_switch()) => Some(id.clone()),
        _ => None,
    });
    let mut linked: Vec<String> = Vec::new();
    let mut link_lines: Vec<(Pt, Pt)> = Vec::new();
    let on_floor = |id: &str| p.item(id).filter(|i| i.floor == f.id).map(|i| i.at);
    if let Some(sw) = link_switch.as_deref().and_then(|id| p.item(id)) {
        for c in &sw.controls {
            linked.push(c.clone());
            if let (Some(a), Some(b)) = (on_floor(&sw.id), on_floor(c)) {
                link_lines.push((a, b));
            }
        }
        // Other switches for the same lights (e.g. the 3-way partner).
        for other in p
            .items
            .iter()
            .filter(|i| i.kind.is_switch() && i.id != sw.id)
        {
            if other.controls.iter().any(|c| sw.controls.contains(c)) {
                linked.push(other.id.clone());
            }
        }
    } else if let Sel::Item(id) = &sel {
        for w in p.switches_of(id) {
            linked.push(w.id.clone());
            if let (Some(a), Some(b)) = (on_floor(&w.id), on_floor(id)) {
                link_lines.push((a, b));
            }
        }
    }

    let item_class = |i: &Item| -> String {
        let mut c = String::new();
        if sel == Sel::Item(i.id.clone()) {
            c.push_str(" selected");
        } else if hovered == Some(Sel::Item(i.id.clone())) {
            c.push_str(" hover");
        }
        if linked.contains(&i.id) {
            c.push_str(" linked");
        }
        // Unassigned: no breaker (bulbs / secondary switches: no powering switch).
        let unassigned = if i.kind.powered_by_switch() {
            p.power_source(i).is_none()
        } else {
            i.breaker.is_none()
        };
        match &focus {
            Some(b) if p.effective_breaker(i) == Some(b.as_str()) => c.push_str(" hl"),
            Some(_) => c.push_str(" dim"),
            None if editing && unassigned => c.push_str(" unassigned"),
            None => {}
        }
        c
    };

    // Selected shape handles.
    let handles: Vec<Pt> = match &sel {
        Sel::Shape(fi, si) if *fi == floor && editing => {
            f.shapes.get(*si).map(shape_handles).unwrap_or_default()
        }
        Sel::Item(id) if editing => p
            .item(id)
            .filter(|i| i.floor == f.id)
            .map(item_handles)
            .unwrap_or_default(),
        _ => vec![],
    };

    // Drawing preview.
    let cursor = *app.cursor.read();
    let raw_cursor = *raw_pt.read();
    let draft = app.draft.read().clone();
    let mut preview: Option<Shape> = None;
    let mut measure: Option<String> = None;
    if editing
        && tool.is_drawing()
        && let (Some(c), Some(last)) = (cursor, draft.last().copied())
    {
        preview = Some(match tool {
            Tool::Line => Shape::Line {
                from: last,
                to: c,
                style: LineStyle::Wall,
            },
            Tool::Rect => Shape::Rect {
                at: [last[0].min(c[0]), last[1].min(c[1])],
                size: [(last[0] - c[0]).abs(), (last[1] - c[1]).abs()],
                style: LineStyle::Thin,
            },
            Tool::Polyline => {
                let mut pts = draft.clone();
                pts.push(c);
                Shape::Polyline {
                    points: pts,
                    closed: false,
                    style: LineStyle::Wall,
                }
            }
            Tool::Door if draft.len() == 1 => Shape::Line {
                from: last,
                to: c,
                style: LineStyle::Thin,
            },
            Tool::Door => Shape::Door {
                hinge: draft[0],
                latch: draft[1],
                swing: door_swing_for(draft[0], draft[1], raw_cursor.unwrap_or(c)),
            },
            Tool::Arc if draft.len() == 1 => Shape::Line {
                from: last,
                to: c,
                style: LineStyle::Dashed,
            },
            Tool::Arc => Shape::Arc {
                center: draft[0],
                radius: dist(draft[0], draft[1]),
                start: angle_of(draft[0], draft[1]),
                end: angle_of(draft[0], c),
                style: LineStyle::Thin,
            },
            _ => Shape::Circle {
                center: last,
                radius: dist(last, c),
                style: LineStyle::Thin,
            },
        });
        measure = Some(match tool {
            Tool::Rect => format!(
                "{} × {}",
                p.units.format((c[0] - last[0]).abs()),
                p.units.format((c[1] - last[1]).abs())
            ),
            Tool::Door if draft.len() == 2 => {
                format!("door {}", p.units.format(dist(draft[0], draft[1])))
            }
            Tool::Arc if draft.len() == 2 => format!(
                "{:.0}°",
                sweep(angle_of(draft[0], draft[1]), angle_of(draft[0], c))
            ),
            Tool::Circle => format!(
                "r {} · ⌀ {}",
                p.units.format(dist(last, c)),
                p.units.format(2.0 * dist(last, c))
            ),
            _ => p.units.format(dist(last, c)),
        });
    }

    let (bar_len, bar_label) = scale_bar(&p, zoom);
    let cursor_label = cursor
        .filter(|_| editing)
        .map(|c| format!("{}, {}", p.units.format(c[0]), p.units.format(c[1])));
    let panning = drag
        .read()
        .as_ref()
        .is_some_and(|d| d.moved && matches!(d.kind, DragKind::Pan { .. }));
    let dragging = drag.read().as_ref().is_some_and(|d| d.moved);
    // Resize cursor while hovering or dragging a handle.
    let handle_drag_cursor = drag.read().as_ref().and_then(|d| match &d.kind {
        DragKind::Handle {
            floor: f,
            idx,
            handle,
        } => p
            .floors
            .get(*f)
            .and_then(|fl| fl.shapes.get(*idx))
            .map(|s| handle_cursor(s, *handle)),
        DragKind::ItemHandle { id, handle } => p
            .item(id)
            .and_then(item_rect)
            .map(|r| handle_cursor(&r, *handle)),
        _ => None,
    });
    // Cursors are CSS classes (inline styles don't get cleared reliably).
    let resize_class = handle_drag_cursor
        .or(*over_handle.read())
        .map(|c| format!("cursor-{c}"));
    let cursor_class = if let Some(c) = &resize_class {
        c.as_str()
    } else if panning {
        "panning"
    } else if dragging {
        "moving"
    } else if hovered.is_some() {
        if editing && app.assign.read().is_none() && app.link.read().is_none() {
            "movable"
        } else {
            "pickable"
        }
    } else if editing && tool != Tool::Select {
        "crosshair"
    } else {
        ""
    };

    // Hover tooltip: name, description (notes) and breaker.
    let tip: Option<(f64, f64, String, Vec<String>)> = match (&hovered, dragging) {
        (Some(Sel::Item(id)), false) => p.item(id).map(|i| {
            let mut lines = Vec::new();
            if !i.notes.is_empty() {
                lines.push(i.notes.clone());
            }
            if let (false, Some(b)) = (i.kind.powered_by_switch(), &i.breaker) {
                lines.push(format!(
                    "Breaker {}",
                    crate::ui::inspector::breaker_title(&p, b)
                ));
            } else if let Some(b) = p.power_source(i).and_then(|w| w.breaker.clone()) {
                lines.push(format!(
                    "Breaker {} (via switch)",
                    crate::ui::inspector::breaker_title(&p, &b)
                ));
            }
            let name = if i.label.is_empty() {
                i.kind.title().to_string()
            } else {
                i.label.clone()
            };
            (
                (i.at[0] - v.ox) * zoom + 14.0,
                (i.at[1] - v.oy) * zoom + 14.0,
                name,
                lines,
            )
        }),
        (Some(Sel::Panel(id)), false) => p.panel(id).and_then(|x| {
            x.at.map(|at| {
                (
                    (at[0] - v.ox) * zoom + 16.0,
                    (at[1] - v.oy) * zoom + 16.0,
                    x.name.clone(),
                    vec![],
                )
            })
        }),
        _ => None,
    };

    rsx! {
        div { class: "canvas-wrap",
            svg {
                id: CANVAS_ID,
                class: "plan {cursor_class}",
                view_box: "{v.ox} {v.oy} {vw} {vh}",
                preserve_aspect_ratio: "xMinYMin meet",
                onresize,
                onpointerdown,
                onpointermove,
                onpointerup,
                onpointercancel,
                onpointerleave: move |_| {
                    app.cursor.set(None);
                    hover.set(None);
                    over_handle.set(None);
                    guides.set(vec![]);
                },
                onwheel,
                ondoubleclick: move |_| {
                    if *app.tool.read() == Tool::Polyline {
                        finish_polyline(false);
                    }
                },
                g { class: "grid",
                    for (x1 , y1 , x2 , y2) in grid_lines {
                        line { x1, y1, x2, y2 }
                    }
                }
                g { class: "shapes",
                    // Doors last, so their wall gap covers walls drawn after them in the list.
                    for (i , s) in f
                        .shapes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| !matches!(s, Shape::Door { .. }))
                        .chain(f.shapes.iter().enumerate().filter(|(_, s)| matches!(s, Shape::Door { .. })))
                    {
                        {
                            render_shape(
                                s,
                                if sel == Sel::Shape(floor, i) {
                                    "shape selected"
                                } else if hovered == Some(Sel::Shape(floor, i)) {
                                    "shape hover"
                                } else {
                                    "shape"
                                },
                                zoom,
                            )
                        }
                    }
                }
                g { class: "links",
                    for (a , b) in link_lines.iter() {
                        line {
                            class: "control-line",
                            x1: a[0], y1: a[1], x2: b[0], y2: b[1],
                            stroke_dasharray: "{3.0 / zoom} {3.0 / zoom}",
                        }
                    }
                }
                g { class: "items",
                    for i in items.iter().filter(|i| item_box(i).is_some()) {
                        {render_item(i, &item_class(i), zoom)}
                    }
                    for panel in p.panels.iter().filter(|x| x.floor.as_deref() == Some(f.id.as_str())) {
                        if let Some(at) = panel.at {
                            g {
                                class: if sel == Sel::Panel(panel.id.clone()) {
                                    "panel sym selected"
                                } else if hovered == Some(Sel::Panel(panel.id.clone())) {
                                    "panel sym hover"
                                } else {
                                    "panel sym"
                                },
                                transform: "translate({at[0]} {at[1]}) scale({1.0 / zoom})",
                                circle { class: "halo", cx: 0, cy: 0, r: 13 }
                                {panel_symbol()}
                                text { class: "sym-text panel-id", x: 13, y: 0, font_size: 10, "{panel.id}" }
                            }
                        }
                    }
                    for i in items.iter().filter(|i| item_box(i).is_none()) {
                        {render_item(i, &item_class(i), zoom)}
                    }
                }
                if let Some(s) = &preview {
                    g { class: "preview", {render_shape(s, "shape selected", zoom)} }
                }
                g { class: "guides",
                    for g in guides.read().iter() {
                        {render_guide(g, zoom)}
                    }
                }
                g { class: "handles",
                    for h in handles.iter().chain(draft.iter()) {
                        rect { x: h[0] - 3.5 / zoom, y: h[1] - 3.5 / zoom, width: 7.0 / zoom, height: 7.0 / zoom }
                    }
                    if let (Some(c), true) = (cursor, editing && *app.tool.read() != Tool::Select) {
                        circle { class: "cursor", cx: c[0], cy: c[1], r: 3.0 / zoom }
                    }
                }
            }
            if let Some(tip) = tip {
                div { class: "map-tip", style: "left: {tip.0}px; top: {tip.1}px",
                    strong { "{tip.2}" }
                    for line in tip.3.iter() {
                        div { "{line}" }
                    }
                }
            }
            div { class: "overlay bottom-left",
                if let Some(m) = measure {
                    div { class: "measure", "{m}" }
                }
                if let Some(c) = cursor_label {
                    div { class: "coords", "{c}" }
                }
                div { class: "scalebar",
                    div { class: "bar", style: "width: {bar_len * zoom}px" }
                    span { "{bar_label}" }
                }
            }
            div { class: "overlay bottom-right zoom-buttons",
                button { title: "Zoom in", onclick: move |_| { let v = *app.view.read(); app.view.write().zoom_at(1.25, v.w / 2.0, v.h / 2.0) }, "+" }
                button { title: "Zoom out", onclick: move |_| { let v = *app.view.read(); app.view.write().zoom_at(0.8, v.w / 2.0, v.h / 2.0) }, "−" }
                button { title: "Fit", onclick: move |_| app.fit(), "⤢" }
            }
        }
    }
}
