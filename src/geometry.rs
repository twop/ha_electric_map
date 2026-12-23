//! Pure geometry helpers: bounding boxes, hit testing, snapping, arc paths.

use crate::model::{DoorSwing, Item, ItemKind, Project, Pt, Shape};

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return dist(p, a);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}

/// Point on a circle at `deg` degrees (clockwise from +X, Y down).
pub fn polar(c: Pt, r: f64, deg: f64) -> Pt {
    let a = deg.to_radians();
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

/// Angle in degrees of `p` around `c`, in `[0, 360)`.
pub fn angle_of(c: Pt, p: Pt) -> f64 {
    (p[1] - c[1])
        .atan2(p[0] - c[0])
        .to_degrees()
        .rem_euclid(360.0)
}

/// Clockwise sweep from `start` to `end`, in `(0, 360]`.
pub fn sweep(start: f64, end: f64) -> f64 {
    let s = (end - start).rem_euclid(360.0);
    if s == 0.0 { 360.0 } else { s }
}

/// SVG path for a clockwise arc.
pub fn arc_path(c: Pt, r: f64, start: f64, end: f64) -> String {
    let sw = sweep(start, end);
    if sw >= 359.999 {
        let a = polar(c, r, start);
        let b = polar(c, r, start + 180.0);
        return format!(
            "M {} {} A {r} {r} 0 1 1 {} {} A {r} {r} 0 1 1 {} {}",
            a[0], a[1], b[0], b[1], a[0], a[1]
        );
    }
    let a = polar(c, r, start);
    let b = polar(c, r, end);
    let large = if sw > 180.0 { 1 } else { 0 };
    format!(
        "M {} {} A {r} {r} 0 {large} 1 {} {}",
        a[0], a[1], b[0], b[1]
    )
}

/// Is angle `deg` within the clockwise arc from `start` to `end`?
fn on_sweep(deg: f64, start: f64, end: f64) -> bool {
    (deg - start).rem_euclid(360.0) <= sweep(start, end)
}

/// Approximate text box (center anchored): half width, half height.
pub fn text_half_extent(text: &str, size: f64) -> (f64, f64) {
    (text.chars().count().max(1) as f64 * size * 0.3, size * 0.6)
}

/// How far a door is drawn ajar (degrees), enough to show which way it opens.
pub const DOOR_AJAR_DEG: f64 = 20.0;

/// Tip of the door leaf when opened `deg` degrees from the closed position towards `swing`.
pub fn door_leaf_at(hinge: Pt, latch: Pt, swing: DoorSwing, deg: f64) -> Pt {
    let a = angle_of(hinge, latch);
    let a = match swing {
        DoorSwing::Right => a + deg,
        DoorSwing::Left => a - deg,
    };
    polar(hinge, dist(hinge, latch), a)
}

/// Tip of the door leaf as drawn (slightly ajar).
pub fn door_leaf_tip(hinge: Pt, latch: Pt, swing: DoorSwing) -> Pt {
    door_leaf_at(hinge, latch, swing, DOOR_AJAR_DEG)
}

/// Which side of the opening `p` is on (the side the door would open to).
pub fn door_swing_for(hinge: Pt, latch: Pt, p: Pt) -> DoorSwing {
    let (d, q) = (sub(latch, hinge), sub(p, hinge));
    if d[0] * q[1] - d[1] * q[0] >= 0.0 {
        DoorSwing::Right
    } else {
        DoorSwing::Left
    }
}

/// Distance from `p` to a shape's outline (0 if inside a text box).
pub fn shape_distance(shape: &Shape, p: Pt) -> f64 {
    match shape {
        Shape::Line { from, to, .. } => dist_to_segment(p, *from, *to),
        Shape::Polyline { points, closed, .. } => {
            let mut d = f64::INFINITY;
            for w in points.windows(2) {
                d = d.min(dist_to_segment(p, w[0], w[1]));
            }
            if *closed && points.len() > 2 {
                d = d.min(dist_to_segment(p, points[points.len() - 1], points[0]));
            }
            if points.len() == 1 {
                d = dist(p, points[0]);
            }
            d
        }
        Shape::Rect { at, size, .. } => {
            let c = rect_corners(*at, *size);
            (0..4)
                .map(|i| dist_to_segment(p, c[i], c[(i + 1) % 4]))
                .fold(f64::INFINITY, f64::min)
        }
        Shape::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => {
            let a = angle_of(*center, p);
            if on_sweep(a, *start, *end) {
                (dist(p, *center) - radius).abs()
            } else {
                dist(p, polar(*center, *radius, *start)).min(dist(p, polar(*center, *radius, *end)))
            }
        }
        Shape::Circle { center, radius, .. } => (dist(p, *center) - radius).abs(),
        // A door is a dotted line across its opening plus its leaf, slightly ajar.
        Shape::Door {
            hinge,
            latch,
            swing,
        } => dist_to_segment(p, *hinge, *latch).min(dist_to_segment(
            p,
            *hinge,
            door_leaf_tip(*hinge, *latch, *swing),
        )),
        Shape::Text { at, text, size } => {
            let (hw, hh) = text_half_extent(text, *size);
            let dx = ((p[0] - at[0]).abs() - hw).max(0.0);
            let dy = ((p[1] - at[1]).abs() - hh).max(0.0);
            (dx * dx + dy * dy).sqrt()
        }
    }
}

pub fn rect_corners(at: Pt, size: Pt) -> [Pt; 4] {
    [
        at,
        [at[0] + size[0], at[1]],
        [at[0] + size[0], at[1] + size[1]],
        [at[0], at[1] + size[1]],
    ]
}

/// Rect handles: 4 corners (TL, TR, BR, BL) then 4 edge midpoints (top, right, bottom, left).
fn rect_handles(at: Pt, size: Pt) -> Vec<Pt> {
    let c = rect_corners(at, size);
    let mid = |a: Pt, b: Pt| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let mut h = c.to_vec();
    h.extend((0..4).map(|i| mid(c[i], c[(i + 1) % 4])));
    h
}

/// Circle handles: center, then the radius handles at 0°, 90°, 180°, 270° (E, S, W, N).
fn circle_handles(center: Pt, radius: f64) -> Vec<Pt> {
    let mut h = vec![center];
    h.extend([0.0, 90.0, 180.0, 270.0].map(|a| polar(center, radius, a)));
    h
}

/// Editable control points of a shape (dragging one reshapes the shape).
pub fn shape_handles(shape: &Shape) -> Vec<Pt> {
    match shape {
        Shape::Line { from, to, .. } => vec![*from, *to],
        Shape::Polyline { points, .. } => points.clone(),
        Shape::Rect { at, size, .. } => rect_handles(*at, *size),
        Shape::Circle { center, radius, .. } => circle_handles(*center, *radius),
        Shape::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => {
            vec![
                *center,
                polar(*center, *radius, *start),
                polar(*center, *radius, *end),
            ]
        }
        Shape::Door {
            hinge,
            latch,
            swing,
        } => vec![*hinge, *latch, door_leaf_tip(*hinge, *latch, *swing)],
        Shape::Text { at, .. } => vec![*at],
    }
}

/// Moves control point `idx` of a shape to `p`.
pub fn set_handle(shape: &mut Shape, idx: usize, p: Pt) {
    match shape {
        Shape::Line { from, to, .. } => {
            if idx == 0 {
                *from = p
            } else {
                *to = p
            }
        }
        Shape::Polyline { points, .. } => {
            if let Some(pt) = points.get_mut(idx) {
                *pt = p;
            }
        }
        Shape::Rect { at, size, .. } => {
            let c = rect_corners(*at, *size);
            // The dragged corner/edge moves, the opposite one stays put.
            let (mut lo, mut hi) = (c[0], c[2]);
            match idx {
                0 => lo = p,
                1 => (hi[0], lo[1]) = (p[0], p[1]),
                2 => hi = p,
                3 => (lo[0], hi[1]) = (p[0], p[1]),
                4 => lo[1] = p[1],
                5 => hi[0] = p[0],
                6 => hi[1] = p[1],
                _ => lo[0] = p[0],
            }
            *at = [lo[0].min(hi[0]), lo[1].min(hi[1])];
            *size = [(hi[0] - lo[0]).abs(), (hi[1] - lo[1]).abs()];
        }
        Shape::Circle { center, radius, .. } => {
            if idx == 0 {
                *center = p;
            } else {
                *radius = dist(*center, p);
            }
        }
        Shape::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => match idx {
            0 => *center = p,
            1 => {
                *radius = dist(*center, p);
                *start = round_to(angle_of(*center, p), 1.0);
            }
            _ => *end = round_to(angle_of(*center, p), 1.0),
        },
        Shape::Door {
            hinge,
            latch,
            swing,
        } => match idx {
            0 => *hinge = p,
            1 => *latch = p,
            // Dragging the leaf across the opening flips the swing.
            _ => *swing = door_swing_for(*hinge, *latch, p),
        },
        Shape::Text { at, .. } => *at = p,
    }
}

pub fn translate_shape(shape: &mut Shape, d: Pt) {
    let mv = |p: &mut Pt| {
        p[0] += d[0];
        p[1] += d[1];
    };
    match shape {
        Shape::Line { from, to, .. } => {
            mv(from);
            mv(to);
        }
        Shape::Polyline { points, .. } => points.iter_mut().for_each(mv),
        Shape::Rect { at, .. } => mv(at),
        Shape::Arc { center, .. } | Shape::Circle { center, .. } => mv(center),
        Shape::Door { hinge, latch, .. } => {
            mv(hinge);
            mv(latch);
        }
        Shape::Text { at, .. } => mv(at),
    }
}

/// CSS cursor for dragging handle `idx` of a shape.
pub fn handle_cursor(shape: &Shape, idx: usize) -> &'static str {
    match (shape, idx) {
        (Shape::Rect { .. }, 0 | 2) => "nwse-resize",
        (Shape::Rect { .. }, 1 | 3) => "nesw-resize",
        (Shape::Rect { .. }, 4 | 6) | (Shape::Circle { .. }, 2 | 4) => "ns-resize",
        (Shape::Rect { .. }, 5 | 7) | (Shape::Circle { .. }, 1 | 3) => "ew-resize",
        _ => "move",
    }
}

/// Points used for endpoint snapping.
pub fn snap_points(shape: &Shape) -> Vec<Pt> {
    match shape {
        Shape::Text { .. } => vec![],
        Shape::Door { hinge, latch, .. } => vec![*hinge, *latch],
        _ => shape_handles(shape),
    }
}

/// Bounding box `[min, max]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: Pt,
    pub max: Pt,
}

impl BBox {
    pub fn empty() -> Self {
        BBox {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        }
    }
    pub fn add(&mut self, p: Pt) {
        self.min = [self.min[0].min(p[0]), self.min[1].min(p[1])];
        self.max = [self.max[0].max(p[0]), self.max[1].max(p[1])];
    }
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0]
    }
}

pub fn shape_bbox(shape: &Shape, bb: &mut BBox) {
    match shape {
        Shape::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => {
            bb.add(polar(*center, *radius, *start));
            bb.add(polar(*center, *radius, *end));
            for q in [0.0, 90.0, 180.0, 270.0] {
                if on_sweep(q, *start, *end) {
                    bb.add(polar(*center, *radius, q));
                }
            }
        }
        Shape::Circle { center, radius, .. } => {
            bb.add([center[0] - radius, center[1] - radius]);
            bb.add([center[0] + radius, center[1] + radius]);
        }
        Shape::Door {
            hinge,
            latch,
            swing,
        } => {
            bb.add(*hinge);
            bb.add(*latch);
            bb.add(door_leaf_tip(*hinge, *latch, *swing));
        }
        Shape::Text { at, text, size } => {
            let (hw, hh) = text_half_extent(text, *size);
            bb.add([at[0] - hw, at[1] - hh]);
            bb.add([at[0] + hw, at[1] + hh]);
        }
        _ => shape_handles(shape).into_iter().for_each(|p| bb.add(p)),
    }
}

pub fn floor_bbox(project: &Project, floor: usize) -> BBox {
    let mut bb = BBox::empty();
    let Some(f) = project.floors.get(floor) else {
        return bb;
    };
    f.shapes.iter().for_each(|s| shape_bbox(s, &mut bb));
    for item in project.items.iter().filter(|i| i.floor == f.id) {
        bb.add(item.at);
        if let Some(sz) = item_box(item) {
            bb.add([item.at[0] - sz[0] / 2.0, item.at[1] - sz[1] / 2.0]);
            bb.add([item.at[0] + sz[0] / 2.0, item.at[1] + sz[1] / 2.0]);
        }
    }
    for p in &project.panels {
        if let (Some(fid), Some(at)) = (&p.floor, p.at)
            && *fid == f.id
        {
            bb.add(at);
        }
    }
    bb
}

/// Size of the true-scale box drawn for an item (appliances only).
pub fn item_box(item: &Item) -> Option<Pt> {
    (item.kind == ItemKind::Appliance).then(|| item.size.unwrap_or([24.0, 24.0]))
}

/// Does `p` hit `item`? `tol` is the symbol radius in world units.
pub fn item_hit(item: &Item, p: Pt, tol: f64) -> bool {
    if let Some(sz) = item_box(item) {
        let (dx, dy) = rotate(sub(p, item.at), -item.rotation);
        return dx.abs() <= sz[0] / 2.0 + tol * 0.3 && dy.abs() <= sz[1] / 2.0 + tol * 0.3;
    }
    dist(p, item.at) <= tol
}

/// An appliance's body as a Rect in its own unrotated frame (centered on `item.at`).
/// Appliances reuse all rect logic (handles, resizing) through this.
pub fn item_rect(item: &Item) -> Option<Shape> {
    item_box(item).map(|sz| Shape::Rect {
        at: [item.at[0] - sz[0] / 2.0, item.at[1] - sz[1] / 2.0],
        size: sz,
        style: Default::default(),
    })
}

/// Rotates `p` by `deg` (clockwise, Y down) around `c`.
pub fn rotate_about(c: Pt, p: Pt, deg: f64) -> Pt {
    let (x, y) = rotate(sub(p, c), deg);
    [c[0] + x, c[1] + y]
}

/// World positions of an appliance's resize handles (rect handles, rotated).
pub fn item_handles(item: &Item) -> Vec<Pt> {
    item_rect(item)
        .map(|r| {
            shape_handles(&r)
                .into_iter()
                .map(|h| rotate_about(item.at, h, item.rotation))
                .collect()
        })
        .unwrap_or_default()
}

/// World corners of an appliance box.
pub fn item_corners(item: &Item) -> Option<[Pt; 4]> {
    let Some(Shape::Rect { at, size, .. }) = item_rect(item) else {
        return None;
    };
    Some(rect_corners(at, size).map(|c| rotate_about(item.at, c, item.rotation)))
}

/// Drags resize handle `idx` of an appliance to world point `p` (rect semantics:
/// the opposite corner/edge stays put).
pub fn set_item_handle(item: &mut Item, idx: usize, p: Pt) {
    let Some(mut r) = item_rect(item) else { return };
    set_handle(&mut r, idx, rotate_about(item.at, p, -item.rotation));
    if let Shape::Rect { at, size, .. } = r {
        let local_center = [at[0] + size[0] / 2.0, at[1] + size[1] / 2.0];
        item.at = rotate_about(item.at, local_center, item.rotation);
        item.size = Some(size);
    }
}

pub fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn rotate(p: Pt, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (p[0] * c - p[1] * s, p[0] * s + p[1] * c)
}

pub fn round_to(v: f64, step: f64) -> f64 {
    if step <= 0.0 {
        v
    } else {
        (v / step).round() * step
    }
}

/// Locks `p` to the horizontal or vertical through `anchor`, whichever is closer.
pub fn ortho(anchor: Pt, p: Pt) -> Pt {
    if (p[0] - anchor[0]).abs() >= (p[1] - anchor[1]).abs() {
        [p[0], anchor[1]]
    } else {
        [anchor[0], p[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_hit_and_bbox() {
        let s = Shape::Arc {
            center: [0.0, 0.0],
            radius: 10.0,
            start: 270.0,
            end: 360.0,
            style: Default::default(),
        };
        assert!(shape_distance(&s, [7.07, -7.07]) < 0.01);
        assert!(shape_distance(&s, [-10.0, 0.0]) > 5.0, "outside the sweep");
        let mut bb = BBox::empty();
        shape_bbox(&s, &mut bb);
        assert!((bb.min[1] + 10.0).abs() < 1e-9 && (bb.max[0] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn appliance_resizes_like_a_rect() {
        let mut item = Item {
            id: "x".into(),
            kind: ItemKind::Appliance,
            floor: "f".into(),
            at: [10.0, 10.0],
            rotation: 0.0,
            label: String::new(),
            breaker: None,
            size: Some([20.0, 10.0]),
            notes: String::new(),
            fields: Default::default(),
            controls: vec![],
        };
        assert_eq!(item_handles(&item)[5], [20.0, 10.0]); // right edge midpoint
        set_item_handle(&mut item, 5, [30.0, 0.0]); // widen to the right; left edge stays at 0
        assert_eq!((item.at, item.size), ([15.0, 10.0], Some([30.0, 10.0])));

        // Rotated 90°: the "right" edge now points down.
        item.rotation = 90.0;
        let h = item_handles(&item)[5];
        assert!(
            (h[0] - 15.0).abs() < 1e-9 && (h[1] - 25.0).abs() < 1e-9,
            "{h:?}"
        );
        set_item_handle(&mut item, 5, [15.0, 35.0]);
        let s = item.size.unwrap();
        assert!(
            (s[0] - 40.0).abs() < 1e-9 && (item.at[1] - 15.0).abs() < 1e-9,
            "{item:?}"
        );
    }

    #[test]
    fn door_geometry() {
        let near = |a: Pt, b: Pt| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
        let (h, l) = ([0.0, 0.0], [30.0, 0.0]);
        // Facing east from the hinge, "right" opens south (Y down), "left" north.
        assert!(near(
            door_leaf_at(h, l, DoorSwing::Right, 90.0),
            [0.0, 30.0]
        ));
        assert!(near(
            door_leaf_at(h, l, DoorSwing::Left, 90.0),
            [0.0, -30.0]
        ));
        assert_eq!(door_swing_for(h, l, [10.0, 5.0]), DoorSwing::Right);
        assert_eq!(door_swing_for(h, l, [10.0, -5.0]), DoorSwing::Left);
        // Vertical opening going down: right hand points west.
        assert!(near(
            door_leaf_at(h, [0.0, 30.0], DoorSwing::Right, 90.0),
            [-30.0, 0.0]
        ));
        // Diagonal opening.
        assert_eq!(
            door_swing_for(h, [10.0, 10.0], [0.0, 10.0]),
            DoorSwing::Right
        );

        // Drawn slightly ajar towards the swing side.
        let tip = door_leaf_tip(h, l, DoorSwing::Right);
        assert!(tip[1] > 0.0 && tip[0] > 25.0, "{tip:?}");

        let mut d = Shape::Door {
            hinge: h,
            latch: l,
            swing: DoorSwing::Right,
        };
        assert!(shape_distance(&d, [15.0, 0.0]) < 1e-9, "on the opening");
        assert!(
            shape_distance(&d, [tip[0] / 2.0, tip[1] / 2.0]) < 1e-9,
            "on the leaf"
        );
        assert!(
            shape_distance(&d, [0.0, 15.0]) > 10.0,
            "no wide-open leaf / swing"
        );
        let mut bb = BBox::empty();
        shape_bbox(&d, &mut bb);
        assert!((bb.max[1] - tip[1]).abs() < 1e-9);

        set_handle(&mut d, 2, [5.0, -20.0]);
        assert_eq!(
            d,
            Shape::Door {
                hinge: h,
                latch: l,
                swing: DoorSwing::Left
            }
        );
    }

    #[test]
    fn rect_edge_and_circle_handles() {
        let mut s = Shape::Rect {
            at: [0.0, 0.0],
            size: [10.0, 10.0],
            style: Default::default(),
        };
        set_handle(&mut s, 5, [25.0, 99.0]); // right edge: only the width changes
        assert_eq!(
            s,
            Shape::Rect {
                at: [0.0, 0.0],
                size: [25.0, 10.0],
                style: Default::default()
            }
        );
        set_handle(&mut s, 4, [99.0, -5.0]); // top edge
        assert_eq!(
            s,
            Shape::Rect {
                at: [0.0, -5.0],
                size: [25.0, 15.0],
                style: Default::default()
            }
        );
        set_handle(&mut s, 7, [30.0, 0.0]); // left edge dragged past the right one flips
        assert_eq!(
            s,
            Shape::Rect {
                at: [25.0, -5.0],
                size: [5.0, 15.0],
                style: Default::default()
            }
        );

        let mut c = Shape::Circle {
            center: [0.0, 0.0],
            radius: 5.0,
            style: Default::default(),
        };
        assert!((shape_distance(&c, [0.0, 7.0]) - 2.0).abs() < 1e-9);
        set_handle(&mut c, 2, [0.0, 12.0]);
        assert_eq!(
            c,
            Shape::Circle {
                center: [0.0, 0.0],
                radius: 12.0,
                style: Default::default()
            }
        );
        assert_eq!(handle_cursor(&c, 1), "ew-resize");
    }

    #[test]
    fn rect_handle_keeps_opposite_corner() {
        let mut s = Shape::Rect {
            at: [0.0, 0.0],
            size: [10.0, 10.0],
            style: Default::default(),
        };
        set_handle(&mut s, 2, [20.0, 5.0]);
        assert_eq!(
            s,
            Shape::Rect {
                at: [0.0, 0.0],
                size: [20.0, 5.0],
                style: Default::default()
            }
        );
    }

    #[test]
    fn ortho_lock() {
        assert_eq!(ortho([0.0, 0.0], [10.0, 2.0]), [10.0, 0.0]);
        assert_eq!(ortho([0.0, 0.0], [1.0, -9.0]), [0.0, -9.0]);
    }
}
