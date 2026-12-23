//! Snapping for drawing and dragging, with guides to visualize why a point snapped.
//!
//! Priority: exact points (endpoints, items) → horizontal/vertical alignment with
//! points (incl. the previous point, giving straight walls) → points on lines
//! (or where an alignment guide crosses a line) → grid.

use crate::geometry::{dist, ortho, round_to};
use crate::model::Pt;

/// Why a point snapped; drawn on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    /// Snapped exactly onto an existing point.
    Point(Pt),
    /// Aligned horizontally or vertically with `from`.
    Align { from: Pt, to: Pt },
    /// Snapped onto this segment.
    Segment(Pt, Pt),
}

#[derive(Clone, Copy, Default, Debug)]
pub struct SnapOpts {
    /// Shift: lock to horizontal/vertical through the anchor.
    pub ortho: bool,
    /// Alt: no snapping at all.
    pub free: bool,
}

/// What can be snapped to.
#[derive(Default, Debug)]
pub struct Targets {
    /// Exact snap points (drawing corners, items, panels).
    pub points: Vec<Pt>,
    /// Points that also act as horizontal/vertical alignment guides (drawing corners).
    /// Items are deliberately not here: aligning to every outlet is noise.
    pub align: Vec<Pt>,
    pub segments: Vec<(Pt, Pt)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
    pub pt: Pt,
    pub guides: Vec<Guide>,
}

/// Nearest point on segment `a-b` to `p`.
fn project(p: Pt, a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return a;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    [a[0] + t * dx, a[1] + t * dy]
}

/// Where the vertical line `x = c` crosses segment `a-b` (if it does).
fn cross_vertical(c: f64, a: Pt, b: Pt) -> Option<f64> {
    if (a[0] - b[0]).abs() < 1e-9 || c < a[0].min(b[0]) || c > a[0].max(b[0]) {
        return None;
    }
    Some(a[1] + (c - a[0]) / (b[0] - a[0]) * (b[1] - a[1]))
}

fn cross_horizontal(c: f64, a: Pt, b: Pt) -> Option<f64> {
    cross_vertical(c, [a[1], a[0]], [b[1], b[0]])
}

/// Snaps `pt`. `anchor` is the previous point of the shape being drawn (if any),
/// `tol` the snap distance in world units and `step` the grid step.
pub fn snap(
    t: &Targets,
    pt: Pt,
    anchor: Option<Pt>,
    tol: f64,
    step: f64,
    opts: SnapOpts,
) -> Snapped {
    let lock = anchor.filter(|_| opts.ortho);
    let mut pt = match lock {
        Some(a) => ortho(a, pt),
        None => pt,
    };
    if opts.free {
        return Snapped { pt, guides: vec![] };
    }
    // Which axes may still move: with a lock, only the one along the locked line.
    let (horizontal_lock, vertical_lock) = match lock {
        Some(a) => (pt[1] == a[1], pt[0] == a[0] && pt[1] != a[1]),
        None => (false, false),
    };

    // 1. Exact points.
    if lock.is_none()
        && let Some(p) = t
            .points
            .iter()
            .copied()
            .filter(|p| dist(*p, pt) <= tol)
            .min_by(|a, b| dist(*a, pt).total_cmp(&dist(*b, pt)))
    {
        return Snapped {
            pt: p,
            guides: vec![Guide::Point(p)],
        };
    }

    // 2. Alignment with points (the anchor counts, so near-straight walls straighten).
    let refs: Vec<Pt> = t.align.iter().copied().chain(anchor).collect();
    let nearest_ref = |axis: usize| {
        refs.iter()
            .copied()
            .filter(|r| (r[axis] - pt[axis]).abs() <= tol)
            .min_by(|a, b| {
                (a[axis] - pt[axis])
                    .abs()
                    .total_cmp(&(b[axis] - pt[axis]).abs())
                    // Prefer the closest reference among equally aligned ones.
                    .then(dist(*a, pt).total_cmp(&dist(*b, pt)))
            })
    };
    let align_x = if vertical_lock { None } else { nearest_ref(0) };
    let align_y = if horizontal_lock {
        None
    } else {
        nearest_ref(1)
    };
    let mut guides = Vec::new();
    if let Some(r) = align_x {
        pt[0] = r[0];
    }
    if let Some(r) = align_y {
        pt[1] = r[1];
    }

    // 3. Lines: slide along the alignment guide onto a line, or project onto it.
    let mut on_segment = None;
    match (
        align_x.is_some() || vertical_lock,
        align_y.is_some() || horizontal_lock,
    ) {
        (true, true) => {
            // Already fixed; just show the line it landed on, if any.
            if let Some(&(a, b)) = t
                .segments
                .iter()
                .find(|(a, b)| dist(project(pt, *a, *b), pt) < 1e-6)
            {
                guides.push(Guide::Segment(a, b));
            }
        }
        (true, false) => {
            on_segment = t
                .segments
                .iter()
                .filter_map(|&(a, b)| cross_vertical(pt[0], a, b).map(|y| (y, a, b)))
                .filter(|(y, _, _)| (y - pt[1]).abs() <= tol)
                .min_by(|a, b| (a.0 - pt[1]).abs().total_cmp(&(b.0 - pt[1]).abs()))
                .map(|(y, a, b)| ([pt[0], y], a, b));
        }
        (false, true) => {
            on_segment = t
                .segments
                .iter()
                .filter_map(|&(a, b)| cross_horizontal(pt[1], a, b).map(|x| (x, a, b)))
                .filter(|(x, _, _)| (x - pt[0]).abs() <= tol)
                .min_by(|a, b| (a.0 - pt[0]).abs().total_cmp(&(b.0 - pt[0]).abs()))
                .map(|(x, a, b)| ([x, pt[1]], a, b));
        }
        (false, false) => {
            on_segment = t
                .segments
                .iter()
                .map(|&(a, b)| (project(pt, a, b), a, b))
                .filter(|(q, _, _)| dist(*q, pt) <= tol)
                .min_by(|a, b| dist(a.0, pt).total_cmp(&dist(b.0, pt)));
        }
    }
    if let Some((q, a, b)) = on_segment {
        pt = q;
        guides.push(Guide::Segment(a, b));
    }

    // 4. Grid for whatever is still free.
    let x_fixed = align_x.is_some() || vertical_lock || on_segment.is_some();
    let y_fixed = align_y.is_some() || horizontal_lock || on_segment.is_some();
    if !x_fixed {
        pt[0] = round_to(pt[0], step);
    }
    if !y_fixed {
        pt[1] = round_to(pt[1], step);
    }

    if let Some(r) = align_x {
        guides.push(Guide::Align { from: r, to: pt });
    }
    if let Some(r) = align_y {
        guides.push(Guide::Align { from: r, to: pt });
    }
    if let Some(a) = lock
        && align_x.is_none()
        && align_y.is_none()
    {
        guides.push(Guide::Align { from: a, to: pt });
    }
    Snapped { pt, guides }
}

/// Snaps a body (shape or appliance) moved by `delta`: each key point is tried and
/// the one that lands on something (point > line > alignment) with the smallest
/// correction wins; otherwise the first point goes to the grid. Returns the
/// corrected delta and guides.
pub fn snap_body(
    t: &Targets,
    keys: &[Pt],
    delta: Pt,
    tol: f64,
    step: f64,
    opts: SnapOpts,
) -> (Pt, Vec<Guide>) {
    let rank = |g: &[Guide]| {
        g.iter()
            .map(|g| match g {
                Guide::Point(_) => 0,
                Guide::Segment(..) => 1,
                Guide::Align { .. } => 2,
            })
            .min()
            .unwrap_or(3)
    };
    let mut best: Option<(usize, f64, Pt, Vec<Guide>)> = None;
    for (i, k) in keys.iter().enumerate() {
        let target = [k[0] + delta[0], k[1] + delta[1]];
        // The original position is not a target (it would pin the body in place).
        let s = snap(t, target, None, tol, step, opts);
        let d = [s.pt[0] - k[0], s.pt[1] - k[1]];
        let r = if i == 0 && s.guides.is_empty() {
            3
        } else {
            rank(&s.guides)
        };
        let fix = dist(s.pt, target);
        let better = match &best {
            None => true,
            Some((br, bf, ..)) => r < *br || (r == *br && r < 3 && fix < *bf),
        };
        if better && (r < 3 || i == 0) {
            best = Some((r, fix, d, s.guides));
        }
    }
    let (_, _, d, g) = best.unwrap_or((3, 0.0, delta, vec![]));
    let d = match (opts.ortho, d) {
        // Shift: move along one axis only.
        (true, d) if delta[0].abs() >= delta[1].abs() => [d[0], 0.0],
        (true, d) => [0.0, d[1]],
        _ => d,
    };
    (d, g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets() -> Targets {
        Targets {
            points: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0]],
            align: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0]],
            segments: vec![([0.0, 0.0], [100.0, 0.0]), ([100.0, 0.0], [100.0, 80.0])],
        }
    }
    const OPTS: SnapOpts = SnapOpts {
        ortho: false,
        free: false,
    };

    #[test]
    fn exact_point() {
        let s = snap(&targets(), [98.0, 79.0], None, 4.0, 1.0, OPTS);
        assert_eq!(s.pt, [100.0, 80.0]);
        assert_eq!(s.guides, vec![Guide::Point([100.0, 80.0])]);
    }

    #[test]
    fn straightens_against_anchor() {
        // Drawing from (0, 50): a slightly tilted cursor becomes horizontal.
        let s = snap(
            &Targets::default(),
            [60.3, 52.0],
            Some([0.0, 50.0]),
            4.0,
            1.0,
            OPTS,
        );
        assert_eq!(s.pt, [60.0, 50.0]);
        assert_eq!(
            s.guides,
            vec![Guide::Align {
                from: [0.0, 50.0],
                to: [60.0, 50.0]
            }]
        );
    }

    #[test]
    fn alignment_meets_line() {
        // Vertical from (50, 60) towards the top wall lands exactly on it.
        let s = snap(&targets(), [51.0, 2.5], Some([50.0, 60.0]), 4.0, 1.0, OPTS);
        assert_eq!(s.pt, [50.0, 0.0]);
        assert!(s.guides.contains(&Guide::Segment([0.0, 0.0], [100.0, 0.0])));
    }

    #[test]
    fn onto_line_and_grid() {
        // Near the right wall: aligned with its endpoints' x, y on the grid.
        let s = snap(&targets(), [97.5, 40.4], None, 4.0, 1.0, OPTS);
        assert_eq!(s.pt, [100.0, 40.0]);
        // A diagonal line is snapped onto by projection.
        let diag = Targets {
            points: vec![],
            align: vec![],
            segments: vec![([0.0, 0.0], [100.0, 100.0])],
        };
        let s = snap(&diag, [50.0, 52.0], None, 4.0, 1.0, OPTS);
        assert_eq!(s.pt, [51.0, 51.0]);
        let s = snap(&targets(), [40.4, 30.6], None, 4.0, 1.0, OPTS);
        assert_eq!(s.pt, [40.0, 31.0]);
        assert!(s.guides.is_empty());
    }

    #[test]
    fn items_snap_exactly_but_do_not_align() {
        let t = Targets {
            points: vec![[50.0, 58.0]], // e.g. an outlet near a wall
            align: vec![],
            segments: vec![([0.0, 60.0], [100.0, 60.0])],
        };
        // Near the wall, away from the outlet: lands on the wall, not at y = 58.
        assert_eq!(
            snap(&t, [20.0, 58.5], None, 4.0, 1.0, OPTS).pt,
            [20.0, 60.0]
        );
        // Right at the outlet: exact point snap still works.
        assert_eq!(
            snap(&t, [51.0, 58.0], None, 4.0, 1.0, OPTS).pt,
            [50.0, 58.0]
        );
    }

    #[test]
    fn shift_lock_and_free() {
        let lock = SnapOpts {
            ortho: true,
            free: false,
        };
        let s = snap(&targets(), [40.0, 47.0], Some([0.0, 50.0]), 4.0, 1.0, lock);
        assert_eq!(s.pt, [40.0, 50.0]);
        let free = SnapOpts {
            ortho: false,
            free: true,
        };
        assert_eq!(
            snap(&targets(), [98.0, 79.0], None, 4.0, 1.0, free).pt,
            [98.0, 79.0]
        );
    }

    #[test]
    fn body_snaps_by_any_corner() {
        // A 10x10 box whose right edge is dragged next to a wall at x = 100.
        let wall = Targets {
            points: vec![],
            align: vec![],
            segments: vec![([100.0, -50.0], [100.0, 50.0])],
        };
        let keys = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let (d, g) = snap_body(&wall, &keys, [88.5, 0.3], 4.0, 1.0, OPTS);
        assert_eq!(d[0], 90.0);
        assert!(matches!(g[0], Guide::Segment(..)));
        // Nothing nearby: first corner goes to the grid.
        let (d, g) = snap_body(&Targets::default(), &keys, [3.4, 7.6], 4.0, 1.0, OPTS);
        assert_eq!((d, g.len()), ([3.0, 8.0], 0));
    }
}
