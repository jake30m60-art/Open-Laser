// SPDX-License-Identifier: GPL-3.0-or-later

//! Smoothing of traced outlines. A drawing traced from a picture, or exported
//! as many short lines, steps along every edge: straight edges zigzag and
//! round ones are polygons. Each such contour is taken for what it was meant
//! to be, a few lines and arcs. The most plausible row of them within the
//! tolerance is found first; then all their ends move together until the row
//! lies best along the drawn points and runs on without a kink wherever the
//! drawing has none. Sharp corners stay sharp, a round hole becomes one
//! circle, and a contour this does not make clearly simpler stays as drawn.

#![allow(clippy::many_single_char_names, reason = "the formulas read best in their usual letters")]

use crate::{float, heal, topology};
use openlaser_core::fit::{corner, segment_distance};
use openlaser_core::geometry::{CONTINUITY_TOLERANCE, Contour, Curve, Drawing, Point};
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most drawn edges one line or arc stands for.
const SPAN: usize = 400;

/// A contour of fewer curves has no steps to smooth.
const FEWEST: usize = 8;

/// The share of its lines and arcs a contour may keep: a drawing without
/// steps keeps them all, and then stays exactly as drawn.
const KEPT: f64 = 0.85;

/// The usual distance of a drawn point from what was meant, as a share of
/// the largest allowed.
const SPREAD: f64 = 0.4;

/// What each value free to choose has to gain over the drawn points, in
/// squares of that usual distance. A line brings two, where it starts, and
/// an arc its rise as well; a joint without a kink takes one back.
const PRICE: f64 = 4.5;
const LINE_PRICE: f64 = 2. * PRICE;
const ARC_PRICE: f64 = 3. * PRICE;

/// A turn beyond this between two long edges is a corner, not a step.
const CORNER: f64 = 0.62;

/// Two neighbours that meet at less than this are first taken to run on,
/// and at more than this never.
const KINK: f64 = 0.5;
const SHARPEST: f64 = 1.5;

/// The share of the tolerance within which tiny edges are joined beforehand.
const THINNED: f64 = 0.1;

/// How many neighbours on each side a change to the row can move.
const REACH: usize = 3;

/// The most drawn points of a stretch weighed one by one.
const WEIGHED: usize = 48;

/// Arcs flatter than this are lines.
const FLATTEST: f64 = 50_000.;

/// The least and the most a drawing is smoothed by itself, in millimetres.
pub const GENTLEST: f64 = 0.02;
const STRONGEST: f64 = 0.3;

/// Steps count from this many on, and from this share of all turns on.
const MANY: usize = 20;
const SHARE: f64 = 0.03;

/// How strongly the drawing has to be smoothed, in millimetres: by what its
/// edges zigzag and by what its polygons cut off the curves they stand for.
/// Contours that `stay` say nothing about it.
#[must_use]
pub fn strength(drawing: &Drawing, stay: &[bool]) -> f64 {
    let (mut turns, mut zigzags, mut cuts) = (0, Vec::new(), Vec::new());
    for (at, contour) in drawing.contours.iter().enumerate() {
        if stay.get(at).is_some_and(|&stays| stays) {
            continue;
        }
        let lines = contour.curves.iter().filter(|c| matches!(c, Curve::Line { .. })).count();
        if lines < FEWEST || 2 * lines < contour.curves.len() {
            continue;
        }
        let mut run: Vec<Turn> = Vec::new();
        for pair in contour.curves.windows(2) {
            let (Curve::Line { start: a, end: b }, Curve::Line { end: c, .. }) = (pair[0], pair[1])
            else {
                run.clear();
                continue;
            };
            turns += 1;
            run.push(Turn::new(a, b, c));
            if let [.., x, y] = run[..]
                && x.angle * y.angle < 0.
                && x.angle.abs().max(y.angle.abs()) < 0.87
            {
                zigzags.push(x.height.min(y.height));
            }
            if let [.., x, y, z] = run[..]
                && [x, y, z]
                    .iter()
                    .all(|t| t.angle * y.angle > 0. && (0.01..0.7).contains(&t.angle.abs()))
                && y.cut <= 1.3 * STRONGEST
            {
                cuts.push(y.cut);
            }
        }
    }
    let usual = |mut found: Vec<f64>, share: f64| {
        if found.len() < MANY || float(found.len()) < SHARE * float(turns) {
            return 0.;
        }
        found.sort_by(f64::total_cmp);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a count"
        )]
        let at = (share * float(found.len())) as usize;
        found[at.min(found.len() - 1)]
    };
    (2. * usual(zigzags, 0.5)).max(1.3 * usual(cuts, 0.9)).clamp(GENTLEST, STRONGEST)
}

/// Where two drawn lines meet: how far they turn, how high the corner rises
/// over its neighbours, and how much a polygon turning so cuts off its curve.
#[derive(Clone, Copy)]
struct Turn {
    angle: f64,
    height: f64,
    cut: f64,
}

impl Turn {
    fn new(a: Point, b: Point, c: Point) -> Self {
        let (u, v) = (b - a, c - b);
        let angle = u.cross(v).atan2(u.dot(v));
        Self {
            angle,
            height: u.cross(v).abs() / a.distance(c).max(1e-9),
            cut: u.norm().max(v.norm()) * angle.abs() / 8.,
        }
    }
}

/// The contours of `drawing` smoothed, except those that `stay`, and how many
/// of them changed.
#[must_use]
pub fn smooth(drawing: &Drawing, tolerance: f64, stay: &[bool]) -> (Drawing, usize) {
    let mut contours = drawing.contours.clone();
    let mut changed = 0;
    let all = all_smoothed(&drawing.contours, tolerance, stay);
    for (contour, better) in contours.iter_mut().zip(all) {
        if let Some(better) = better {
            *contour = better;
            changed += 1;
        }
    }
    // Neighbours nearer to each other than the tolerance may touch now.
    if changed > 0 {
        let before = topology::tangled(&drawing.contours);
        for at in topology::tangled(&contours) {
            if !before.contains(&at) && contours[at] != drawing.contours[at] {
                contours[at] = drawing.contours[at].clone();
                changed -= 1;
            }
        }
    }
    (Drawing { contours }, changed)
}

/// Every contour smoothed but those that `stay`, on as many processors as
/// there are.
fn all_smoothed(contours: &[Contour], tolerance: f64, stay: &[bool]) -> Vec<Option<Contour>> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(contours.len());
    let next = AtomicUsize::new(0);
    let mut out = vec![None; contours.len()];
    std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(contour) = contours.get(at) else { break done };
                        if !stay.get(at).is_some_and(|&stays| stays) {
                            done.push((at, smoothed(contour, tolerance)));
                        }
                    }
                })
            })
            .collect();
        for (at, better) in running.into_iter().filter_map(|r| r.join().ok()).flatten() {
            out[at] = better;
        }
    });
    out
}

/// The contour as the lines and arcs it was meant to be, within `tolerance`
/// of the drawn points; `None` when it is not clearly simpler that way.
#[must_use]
pub fn smoothed(contour: &Contour, tolerance: f64) -> Option<Contour> {
    let lines = contour.curves.iter().filter(|c| matches!(c, Curve::Line { .. })).count();
    // Drawn mostly with arcs, it has no steps.
    if lines < FEWEST || 2 * lines < contour.curves.len() || !contour.is_continuous() {
        return None;
    }
    let closed = contour.is_closed();
    let points = thinned(&vertices(contour, tolerance), THINNED * tolerance);
    let whole = |curves: Vec<Curve>| Contour { layer: contour.layer.clone(), curves };
    let (mut points, row) = if closed {
        match ring(&points, tolerance)? {
            Ring::Circle(circle) => return Some(whole(vec![circle])),
            Ring::Row(points, row) => (points, row),
        }
    } else {
        let (row, _) = row(&points, &corners(&points, false, tolerance), tolerance);
        (points, row)
    };
    let mut chain = Chain::new(&points, &row, closed, tolerance);
    chain.settle(&[4., 40., STIFF]);
    chain.refine(&points);
    if closed {
        chain.halfway(&mut points);
        chain.refine(&points);
    }
    let crossed = crate::crosses_itself(contour);
    // Where it strays from the drawing or crosses itself, it goes back to
    // the drawn points; the rest stays smooth.
    for _ in 0..12 {
        chain.settle(&[STIFF, 10. * STIFF]);
        let candidate = whole(chain.curves());
        let stray = chain.stray(&candidate, crossed, &points);
        if stray.is_empty() {
            let fewer = float(candidate.curves.len()) <= KEPT * float(contour.curves.len());
            let sound = candidate.is_continuous() && candidate.is_closed() == closed;
            return (fewer && sound).then_some(candidate);
        }
        if !chain.restore(&stray, &points) {
            return None;
        }
    }
    None
}

/// The points without those that lie within `tolerance` of the edge between
/// their neighbours: a curve drawn in tiny lines needs few of them.
fn thinned(points: &[Point], tolerance: f64) -> Vec<Point> {
    let mut kept: Vec<Point> = points.first().copied().into_iter().collect();
    let mut from = 0;
    while from + 1 < points.len() {
        let reaches = |to: &usize| {
            points[from + 1..*to]
                .iter()
                .all(|&p| segment_distance(p, points[from], points[*to]) <= tolerance)
        };
        let last = (from + 40).min(points.len() - 1);
        let to = (from + 2..=last).take_while(reaches).last().unwrap_or(from + 1);
        kept.push(points[to]);
        from = to;
    }
    kept
}

/// The corners of the contour, its arcs as fine polygons. A closed one ends
/// where it starts.
fn vertices(contour: &Contour, tolerance: f64) -> Vec<Point> {
    let mut points: Vec<Point> = contour.start().into_iter().collect();
    let mut push = |p: Point| {
        if points.last().is_none_or(|last| last.distance(p) > CONTINUITY_TOLERANCE) {
            points.push(p);
        }
    };
    for curve in &contour.curves {
        if let Curve::Arc { radius, sweep, .. } = *curve {
            let step = 2. * (1. - (tolerance / 20. / radius).min(0.5)).acos();
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "at most a turn in steps of a thousandth"
            )]
            let pieces = (sweep.abs() / step.max(1e-3)).ceil().max(2.) as usize;
            for k in 1..pieces {
                push(curve.point(float(k) / float(pieces)));
            }
        }
        push(curve.end());
    }
    if contour.is_closed()
        && let Some(&first) = points.first()
        && let Some(last) = points.last_mut()
    {
        *last = first;
    }
    points
}

// Finding the row ----------------------------------------------------------------

/// What a stretch of drawn points was meant to be.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Line {
        on: Point,
        along: Point,
    },
    /// `turn` is 1 counterclockwise and -1 clockwise.
    Arc {
        center: Point,
        radius: f64,
        turn: f64,
    },
}

impl Shape {
    /// The line or circle it lies on.
    fn whole(&self) -> Curve {
        match *self {
            Self::Line { on, along } => Curve::Line { start: on, end: on + along },
            Self::Arc { center, radius, .. } => Curve::circle(center, radius),
        }
    }
}

/// A shape for the points `from..=to`.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    from: usize,
    to: usize,
    shape: Shape,
}

/// Sums over the points of a stretch about its first point, each weighing
/// half the edges beside it; `z` is the square of the distance.
#[derive(Clone, Copy, Default)]
struct Sums {
    w: f64,
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
    xz: f64,
    yz: f64,
    zz: f64,
}

impl Sums {
    fn add(&mut self, p: Point, w: f64) {
        let z = p.dot(p);
        self.w += w;
        self.x += w * p.x;
        self.y += w * p.y;
        self.xx += w * p.x * p.x;
        self.xy += w * p.x * p.y;
        self.yy += w * p.y * p.y;
        self.xz += w * p.x * z;
        self.yz += w * p.y * z;
        self.zz += w * z * z;
    }

    /// The best line: a point on it, its direction, and the mean square
    /// distance of the points from it.
    fn line(&self) -> (Point, Point, f64) {
        let on = Point::new(self.x / self.w, self.y / self.w);
        let xx = self.xx / self.w - on.x * on.x;
        let xy = self.xy / self.w - on.x * on.y;
        let yy = self.yy / self.w - on.y * on.y;
        let angle = 0.5 * (2. * xy).atan2(xx - yy);
        let spread = ((xx - yy).powi(2) + 4. * xy * xy).sqrt();
        (on, Point::direction(angle), ((xx + yy - spread) / 2.).max(0.))
    }

    /// The best circle after Taubin: its centre, its radius and the mean
    /// square distance of the points from it. None for points in line.
    fn circle(&self) -> Option<(Point, f64, f64)> {
        let (a, b) = (self.x / self.w, self.y / self.w);
        let (rxx, rxy, ryy) = (self.xx / self.w, self.xy / self.w, self.yy / self.w);
        let (rxz, ryz, rzz) = (self.xz / self.w, self.yz / self.w, self.zz / self.w);
        let c = a * a + b * b;
        let rz = rxx + ryy;
        // About the centre of the points.
        let (xx, xy, yy) = (rxx - a * a, rxy - a * b, ryy - b * b);
        let z = xx + yy;
        let xz = rxz - 2. * a * rxx - 2. * b * rxy + c * a - a * z;
        let yz = ryz - 2. * a * rxy - 2. * b * ryy + c * b - b * z;
        let zz = rzz + 4. * a * a * rxx + 4. * b * b * ryy + c * c + 8. * a * b * rxy
            - 4. * a * rxz
            - 4. * b * ryz
            + 2. * c * rz
            - 4. * c * c;
        let area = xx * yy - xy * xy;
        let variance = zz - z * z;
        let a3 = 4. * z;
        let a2 = -3. * z * z - zz;
        let a1 = variance * z + 4. * area * z - xz * xz - yz * yz;
        let a0 = xz * (xz * yy - yz * xy) + yz * (yz * xx - xz * xy) - variance * area;
        let (mut root, mut value) = (0., a0);
        for _ in 0..20 {
            let slope = a1 + root * (2. * a2 + 3. * a3 * root);
            let next = root - value / slope;
            if !next.is_finite() || (next - root).abs() <= 1e-15 * z {
                break;
            }
            let new = a0 + next * (a1 + next * (a2 + next * a3));
            if new.abs() >= value.abs() {
                break;
            }
            (root, value) = (next, new);
        }
        let det = root * root - root * z + area;
        if det.abs() <= 1e-14 * z * z {
            return None;
        }
        let cx = (xz * (yy - root) - yz * xy) / det / 2.;
        let cy = (yz * (xx - root) - xz * xy) / det / 2.;
        let radius = (cx * cx + cy * cy + z).sqrt();
        let square = variance + 4. * (cx * cx * xx + cy * cy * yy) + 8. * cx * cy * xy
            - 4. * (cx * xz + cy * yz);
        let mean = (square / (4. * radius * radius)).max(0.);
        (radius.is_finite() && radius < FLATTEST).then_some((
            Point::new(cx + a, cy + b),
            radius,
            mean,
        ))
    }
}

/// How many drawn points speak for a stretch: points closer together than
/// half the tolerance say no more than one.
fn voices(edges: usize, length: f64, tolerance: f64) -> f64 {
    float(edges).min(length / (0.5 * tolerance)).max(1.)
}

/// Whether the points run along the line without leaving it by more than
/// the tolerance.
fn straight(points: &[Point], on: Point, along: Point, length: f64, tolerance: f64) -> bool {
    let (first, last) = (points[0], points[points.len() - 1]);
    (last - first).dot(along).abs() >= 0.5 * length
        && points.iter().all(|&p| (p - on).cross(along).abs() <= tolerance)
}

/// The turn of the points around the circle, 1 or -1, when they and the
/// middles of their edges stay within the tolerance of it.
fn round(points: &[Point], center: Point, radius: f64, length: f64, tolerance: f64) -> Option<f64> {
    if radius < tolerance {
        return None;
    }
    let near = |p: Point| (p.distance(center) - radius).abs() <= tolerance;
    let mut sweep = 0.;
    for pair in points.windows(2) {
        let (p, q) = (pair[0] - center, pair[1] - center);
        sweep += p.cross(q).atan2(p.dot(q));
        if !near(pair[1]) || !near(pair[0].lerp(pair[1], 0.5)) {
            return None;
        }
    }
    let turned = f64::abs(sweep);
    (near(points[0]) && turned < 0.9 * TAU && turned * radius >= 0.5 * length)
        .then_some(sweep.signum())
}

/// The cheapest row of lines and arcs from the first point to the last, and
/// its price. No stretch runs over a corner.
fn row(points: &[Point], corners: &[bool], tolerance: f64) -> (Vec<Stretch>, f64) {
    let count = points.len() - 1;
    let variance = (SPREAD * tolerance).powi(2);
    let most = tolerance * tolerance;
    let mut price = vec![f64::INFINITY; count + 1];
    let mut via: Vec<Option<Stretch>> = vec![None; count + 1];
    price[0] = 0.;
    for from in 0..count {
        let origin = points[from];
        let mut sums = Sums::default();
        let mut misses = 0;
        for to in from + 1..=(from + SPAN).min(count) {
            let (a, b) = (points[to - 1] - origin, points[to] - origin);
            let half = a.distance(b) / 2.;
            sums.add(a, half);
            sums.add(b, half);
            let run = &points[from..=to];
            let voices = voices(to - from, sums.w, tolerance);
            let mut fits = false;
            let (on, along, mean) = sums.line();
            if mean <= most {
                let on = on + origin;
                if straight(run, on, along, sums.w, tolerance) {
                    fits = true;
                    let total = price[from] + LINE_PRICE + voices * mean / variance;
                    if total < price[to] {
                        price[to] = total;
                        via[to] = Some(Stretch { from, to, shape: Shape::Line { on, along } });
                    }
                }
            }
            if to - from >= 3
                && let Some((center, radius, mean)) = sums.circle()
                && mean <= most
            {
                let center = center + origin;
                let total = price[from] + ARC_PRICE + voices * mean / variance;
                // Whether it fits only matters where it would be taken.
                if total >= price[to] {
                    fits = true;
                } else if let Some(turn) = round(run, center, radius, sums.w, tolerance) {
                    fits = true;
                    price[to] = total;
                    let shape = Shape::Arc { center, radius, turn };
                    via[to] = Some(Stretch { from, to, shape });
                }
            }
            misses = if fits { 0 } else { misses + 1 };
            if misses > 8 || (to < count && corners[to]) {
                break;
            }
        }
    }
    let mut stretches = Vec::new();
    let mut at = count;
    while let Some(stretch) = via[at] {
        stretches.push(stretch);
        at = stretch.from;
    }
    stretches.reverse();
    (stretches, price[count])
}

/// Which points are corners: a clear turn between two edges long enough not
/// to be steps. The first and the last point of a ring are the same one.
fn corners(points: &[Point], closed: bool, tolerance: f64) -> Vec<bool> {
    let count = points.len() - 1;
    let long = 5. * tolerance;
    (0..=count)
        .map(|at| {
            let (before, after) = match at {
                0 if closed => (count - 1, 1),
                at if at == count && closed => (count - 1, 1),
                0 => return true,
                at if at == count => return true,
                at => (at - 1, at + 1),
            };
            let (a, b) = (points[at] - points[before], points[after] - points[at]);
            a.norm() >= long && b.norm() >= long && a.cross(b).atan2(a.dot(b)).abs() >= CORNER
        })
        .collect()
}

/// What a closed contour was meant to be.
enum Ring {
    Circle(Curve),
    /// The row of its lines and arcs, and its points from where it starts.
    Row(Vec<Point>, Vec<Stretch>),
}

/// Reads a closed contour.
fn ring(points: &[Point], tolerance: f64) -> Option<Ring> {
    let count = points.len() - 1;
    let turned = |points: &[Point], by: usize| -> Vec<Point> {
        (0..=count).map(|k| points[(k + by) % count]).collect()
    };
    let sharp = corners(points, true, tolerance);
    // Any point starts the row; a seam found far from it starts the final one.
    let start = sharp.iter().position(|&corner| corner).unwrap_or(0);
    let mut points = turned(points, start);
    let (mut found, mut price) = row(&points, &corners(&points, true, tolerance), tolerance);
    if !sharp[start] {
        let middle = found.iter().map(|s| s.from).min_by_key(|&at| at.abs_diff(count / 2))?;
        points = turned(&points, middle);
        (found, price) = row(&points, &corners(&points, true, tolerance), tolerance);
    }
    if !sharp.contains(&true)
        && let Some(circle) = whole_circle(&points, tolerance, price)
    {
        return Some(Ring::Circle(circle));
    }
    (found.len() > 1).then_some(Ring::Row(points, found))
}

/// The circle the closed points lie on, unless the row found for them is the
/// better reading.
fn whole_circle(points: &[Point], tolerance: f64, price: f64) -> Option<Curve> {
    let origin = points[0];
    let mut sums = Sums::default();
    for pair in points.windows(2) {
        let half = pair[0].distance(pair[1]) / 2.;
        sums.add(pair[0] - origin, half);
        sums.add(pair[1] - origin, half);
    }
    let (center, radius, mean) = sums.circle()?;
    let center = center + origin;
    let near = |p: Point| (p.distance(center) - radius).abs() <= tolerance;
    if radius <= 2. * tolerance
        || !points.windows(2).all(|pair| near(pair[1]) && near(pair[0].lerp(pair[1], 0.5)))
    {
        return None;
    }
    let sweep: f64 = points
        .windows(2)
        .map(|pair| {
            let (p, q) = (pair[0] - center, pair[1] - center);
            p.cross(q).atan2(p.dot(q))
        })
        .sum();
    let voices = voices(points.len() - 1, sums.w, tolerance);
    let own = ARC_PRICE + voices * mean / (SPREAD * tolerance).powi(2);
    ((sweep.abs() - TAU).abs() < 1e-6 && own <= price).then(|| Curve::Arc {
        center,
        radius,
        start_angle: (points[0] - center).angle(),
        sweep: TAU * sweep.signum(),
    })
}

// Settling the joints --------------------------------------------------------------

/// One line or arc of a chain.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "each mark stands for itself")]
struct Piece {
    /// The drawn points it stands for.
    from: usize,
    to: usize,
    arc: bool,
    /// How far an arc rises over its chord, to the left of the way.
    rise: f64,
    /// Whether the way runs on without a kink where it starts.
    runs_on: bool,
    /// Whether it starts at a corner of the drawing.
    corner: bool,
    /// Its points with their weights.
    points: Vec<(Point, f64)>,
    /// The middles of its longer edges, which it has to follow as well.
    middles: Vec<Point>,
    /// The length of the way along its points.
    length: f64,
    /// Whether every other reading of its start was tried in vain.
    calm: bool,
    /// How often this stretch was read anew because it went astray.
    anew: u8,
    /// Whether it is a drawn edge again.
    fixed: bool,
}

/// The row as one chain of pieces, each starting at its end of the same
/// number; an open chain has one end more.
#[derive(Clone, Debug)]
struct Chain {
    closed: bool,
    tolerance: f64,
    ends: Vec<Point>,
    /// Where each end was drawn, which holds it when nothing else does.
    drawn: Vec<Point>,
    pieces: Vec<Piece>,
}

/// Three values per joint: where it lies and the rise of what starts there.
const BLOCK: usize = 3;
/// How far apart two values that depend on each other are, at most.
const BAND: usize = 5 * BLOCK;
/// The step slopes are measured with, in millimetres.
const NUDGE: f64 = 1e-6;
/// How firmly joints without a kink are held to it.
const STIFF: f64 = 400.;

/// The distance of `q` from the line or arc over the chord from `a` to `b`
/// with the given rise, to the left positive.
fn offset(a: Point, b: Point, rise: f64, q: Point) -> f64 {
    let half = a.distance(b) / 2.;
    if half <= 1e-12 {
        return q.distance(a);
    }
    let along = (b - a) * (0.5 / half);
    let local = q - a.lerp(b, 0.5);
    let (x, y) = (local.dot(along), along.cross(local));
    let scale = half * half + rise * rise;
    let g = (rise * (x * x + y * y - half * half) + (half * half - rise * rise) * y) / scale;
    let curvature = 2. * rise / scale;
    2. * g / (1. + (1. + 2. * curvature * g).max(0.).sqrt())
}

/// The distance of `q` from the line or arc, and its slopes over the two
/// ends and the rise.
fn sloped(a: Point, b: Point, rise: f64, q: Point) -> (f64, [f64; 5]) {
    let half = a.distance(b) / 2.;
    if half <= 1e-9 {
        return (q.distance(a), [0.; 5]);
    }
    let along = (b - a) * (0.5 / half);
    let across = along.perpendicular();
    let local = q - a.lerp(b, 0.5);
    let (x, y) = (local.dot(along), local.dot(across));
    let scale = half * half + rise * rise;
    let g = (rise * (x * x + y * y - half * half) + (half * half - rise * rise) * y) / scale;
    let curvature = 2. * rise / scale;
    let far = (1. + 2. * curvature * g).max(1e-9).sqrt();
    let distance = 2. * g / (1. + far);
    // How the distance answers to a change of the half chord, of the place
    // of the point beside it, and of the rise.
    let slope = |dhalf: f64, dx: f64, dy: f64, drise: f64| {
        let dscale = 2. * (half * dhalf + rise * drise);
        let df = drise * (x * x + y * y - half * half)
            + 2. * rise * (x * dx + y * dy - half * dhalf)
            + 2. * (half * dhalf - rise * drise) * y
            + (half * half - rise * rise) * dy;
        let dg = (df - g * dscale) / scale;
        let dcurvature = (2. * drise - curvature * dscale) / scale;
        (dg - distance * distance / 2. * dcurvature) / far
    };
    let end = |delta: Point, side: f64| {
        let turn = side * across.dot(delta) / (2. * half);
        slope(
            side * along.dot(delta) / 2.,
            y * turn - along.dot(delta) / 2.,
            -x * turn - across.dot(delta) / 2.,
            0.,
        )
    };
    let (dx, dy) = (Point::new(1., 0.), Point::new(0., 1.));
    let slopes = [end(dx, -1.), end(dy, -1.), end(dx, 1.), end(dy, 1.), slope(0., 0., 0., 1.)];
    (distance, slopes)
}

/// An angle between -pi and pi.
fn wrapped(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// The half sweep of an arc over the chord, to the left positive.
fn half_sweep(a: Point, b: Point, rise: f64) -> f64 {
    2. * (2. * rise).atan2(a.distance(b))
}

/// How far the way from `a` over `b` to `c` turns at `b`, with the rises of
/// the two arcs.
fn kink(a: Point, b: Point, c: Point, before: f64, after: f64) -> f64 {
    let chords = (b - a).cross(c - b).atan2((b - a).dot(c - b));
    wrapped(chords + half_sweep(b, c, after) + half_sweep(a, b, before))
}

/// The points `from..=to` with their weights: each speaks for half the edges
/// beside it, and all together for as many as they are.
fn weighed(points: &[Point], from: usize, to: usize, tolerance: f64) -> (Vec<(Point, f64)>, f64) {
    let run = &points[from..=to];
    let length: f64 = run.windows(2).map(|p| p[0].distance(p[1])).sum();
    let variance = (SPREAD * tolerance).powi(2);
    let share = voices(to - from, length, tolerance) / (length * variance);
    let stride = run.len().div_ceil(WEIGHED).max(1);
    let mut out: Vec<(Point, f64)> = Vec::with_capacity(run.len() / stride + 2);
    let mut rest = 0.;
    for i in 0..run.len() {
        let before = if i > 0 { run[i].distance(run[i - 1]) } else { 0. };
        let after = run.get(i + 1).map_or(0., |next| run[i].distance(*next));
        rest += f64::midpoint(before, after) * share;
        if i % stride == 0 || i + 1 == run.len() {
            out.push((run[i], rest));
            rest = 0.;
        }
    }
    (out, length)
}

impl Piece {
    fn new(points: &[Point], from: usize, to: usize, arc: bool, tolerance: f64) -> Self {
        let mut piece = Self {
            from,
            to,
            arc,
            rise: 0.,
            runs_on: false,
            corner: false,
            points: Vec::new(),
            middles: Vec::new(),
            length: 0.,
            calm: false,
            anew: 0,
            fixed: false,
        };
        piece.stand_for(points, from, to, tolerance);
        piece
    }

    fn stand_for(&mut self, points: &[Point], from: usize, to: usize, tolerance: f64) {
        (self.from, self.to) = (from, to);
        (self.points, self.length) = weighed(points, from, to, tolerance);
        self.middles = points[from..=to]
            .windows(2)
            .filter(|edge| edge[0].distance(edge[1]) > 3. * tolerance)
            .map(|edge| edge[0].lerp(edge[1], 0.5))
            .collect();
    }

    /// An arc's rise as its points show it: they lie at two thirds of it on
    /// average.
    fn guess(&mut self, a: Point, b: Point) {
        let all: f64 = self.points.iter().map(|(_, w)| w).sum();
        let mean: f64 = self.points.iter().map(|&(q, w)| w * offset(a, b, 0., q)).sum();
        self.rise = if self.arc && all > 0. { 1.5 * mean / all } else { 0. };
    }
}

impl Chain {
    /// The row with its joints where the neighbours meet.
    fn new(points: &[Point], row: &[Stretch], closed: bool, tolerance: f64) -> Self {
        let sharp = corners(points, closed, tolerance);
        let mut drawn: Vec<Point> = row.iter().map(|s| points[s.from]).collect();
        if !closed && let Some(last) = row.last() {
            drawn.push(points[last.to]);
        }
        let pieces = row.iter().map(|s| {
            let arc = matches!(s.shape, Shape::Arc { .. });
            Piece { corner: sharp[s.from], ..Piece::new(points, s.from, s.to, arc, tolerance) }
        });
        let mut chain =
            Self { closed, tolerance, ends: drawn.clone(), pieces: pieces.collect(), drawn };
        for k in 0..row.len() {
            if let Some(i) = chain.before(k) {
                let (a, b, p) = (&row[i].shape, &row[k].shape, chain.drawn[k]);
                chain.ends[k] = corner(&a.whole(), &b.whole(), p)
                    .filter(|q| q.distance(p) <= 3. * tolerance)
                    .unwrap_or_else(|| foot(a, p).lerp(foot(b, p), 0.5));
            }
        }
        for (k, stretch) in row.iter().enumerate() {
            if let Shape::Arc { center, radius, turn } = stretch.shape {
                let (p, q) = (chain.ends[k] - center, chain.ends[chain.end(k)] - center);
                let sweep = (p.cross(q).atan2(p.dot(q)) * turn).rem_euclid(TAU);
                chain.pieces[k].rise = -turn * radius * (1. - (sweep / 2.).cos());
            }
        }
        for k in 0..row.len() {
            let bent = chain.before(k).is_some_and(|i| chain.pieces[i].arc || chain.pieces[k].arc);
            chain.pieces[k].runs_on = bent
                && !chain.pieces[k].corner
                && chain.kink(k).is_some_and(|kink| kink.abs() < KINK);
        }
        chain
    }

    /// The pieces that stray from their drawn points, or from each other's
    /// way: their curves cross although the drawing did not.
    fn stray(&self, contour: &Contour, crossed: bool, points: &[Point]) -> Vec<usize> {
        let count = self.pieces.len();
        let mut stray: Vec<bool> = (0..count)
            .map(|k| {
                let piece = &self.pieces[k];
                let run = &points[piece.from..=piece.to];
                let lost = |q: Point| self.away(k, q) > 1.3 * self.tolerance;
                let around = [self.before(k), Some(k), Some(self.end(k)).filter(|&n| n < count)];
                // At a corner it may reach a little further than the drawing.
                let off = |p: Point| {
                    !around.iter().flatten().any(|&n| {
                        points[self.pieces[n].from..=self.pieces[n].to]
                            .windows(2)
                            .any(|e| segment_distance(p, e[0], e[1]) <= 2. * self.tolerance)
                    })
                };
                !contour.curves[k].is_valid()
                    || run.iter().any(|&q| lost(q))
                    || run.windows(2).any(|e| lost(e[0].lerp(e[1], 0.5)))
                    || (0..8).any(|t| off(contour.curves[k].point(f64::from(t) / 8.)))
            })
            .collect();
        if !stray.contains(&true) && !crossed && crate::crosses_itself(contour) {
            let pairs = heal::crossing(&contour.curves);
            if pairs.is_empty() {
                stray.fill(true);
            }
            for (a, b) in pairs {
                (stray[a], stray[b]) = (true, true);
            }
        }
        (0..count).filter(|&k| stray[k]).collect()
    }

    /// Reads the given pieces anew: closer to the drawn points and with a
    /// joint at every turn, and where that went astray too, as the drawn
    /// edges. Returns whether there was anything left to read anew.
    fn restore(&mut self, stray: &[usize], points: &[Point]) -> bool {
        let mut any = false;
        for &k in stray.iter().rev() {
            let Piece { from, to, anew, fixed, .. } = self.pieces[k];
            if fixed {
                continue;
            }
            any = true;
            let run = &points[from..=to];
            let closer = self.tolerance / 3.;
            let found =
                if anew == 0 { row(run, &vec![false; run.len()], closer).0 } else { Vec::new() };
            let pieces: Vec<Piece> = if found.is_empty() {
                (from..to)
                    .map(|at| Piece {
                        fixed: true,
                        ..Piece::new(points, at, at + 1, false, self.tolerance)
                    })
                    .collect()
            } else {
                found
                    .iter()
                    .map(|s| {
                        let arc = matches!(s.shape, Shape::Arc { .. });
                        let mut piece =
                            Piece::new(points, from + s.from, from + s.to, arc, self.tolerance);
                        piece.anew = anew + 1;
                        piece.guess(run[s.from], run[s.to]);
                        piece
                    })
                    .collect()
            };
            let next = self.end(k);
            self.ends[next] = points[to];
            self.drawn[next] = points[to];
            if let Some(piece) = self.pieces.get_mut(next) {
                (piece.corner, piece.runs_on) = (true, false);
            }
            let starts: Vec<Point> = pieces.iter().map(|p| points[p.from]).collect();
            let corners = pieces.into_iter().map(|piece| Piece { corner: true, ..piece });
            self.pieces.splice(k..=k, corners);
            self.ends.splice(k..=k, starts.iter().copied());
            self.drawn.splice(k..=k, starts);
        }
        any
    }

    fn end(&self, k: usize) -> usize {
        if self.closed { (k + 1) % self.ends.len() } else { k + 1 }
    }

    /// The one before `k`, unless the way starts there.
    fn before(&self, k: usize) -> Option<usize> {
        if k > 0 { Some(k - 1) } else { self.closed.then(|| self.pieces.len() - 1) }
    }

    /// How far the way turns where `k` starts.
    fn kink(&self, k: usize) -> Option<f64> {
        let i = self.before(k)?;
        let (a, b, c) = (self.ends[i], self.ends[k], self.ends[self.end(k)]);
        Some(kink(a, b, c, self.pieces[i].rise, self.pieces[k].rise))
    }

    fn cost(&self, stiffness: f64) -> f64 {
        let mut cost = 0.;
        for (k, piece) in self.pieces.iter().enumerate() {
            let (a, b) = (self.ends[k], self.ends[self.end(k)]);
            for &(q, w) in &piece.points {
                cost += w * offset(a, b, piece.rise, q).powi(2);
            }
            if piece.runs_on
                && let Some(kink) = self.kink(k)
            {
                cost += (stiffness * kink).powi(2);
            }
        }
        for (k, (&p, &q)) in self.ends.iter().zip(&self.drawn).enumerate() {
            cost += (self.hold(k) * p.distance(q)).powi(2);
        }
        cost
    }

    /// What holds an end near its drawn place when the points along the way
    /// leave it free, such as where a line runs into an arc, or at the tip
    /// of a needle.
    fn hold(&self, k: usize) -> f64 {
        let after = self.pieces.get(k);
        let before = self.before(k).map(|i| &self.pieces[i]);
        if before.is_some_and(|p| p.fixed) || after.is_some_and(|p| p.fixed) {
            100. / self.tolerance
        } else if after.is_some_and(|p| p.runs_on) {
            0.5 / self.tolerance
        } else {
            1. / self.tolerance
        }
    }

    /// The distance of `q` from the piece `k` between its ends.
    fn distance(&self, k: usize, q: Point) -> f64 {
        let (a, b, rise) = (self.ends[k], self.ends[self.end(k)], self.pieces[k].rise);
        let half = a.distance(b) / 2.;
        let along = (b - a) * (0.5 / half.max(1e-12));
        let local = q - a.lerp(b, 0.5);
        let beside =
            local.dot(along).abs() <= half || (rise.abs() > half && along.cross(local) * rise > 0.);
        if beside { offset(a, b, rise, q).abs() } else { q.distance(a).min(q.distance(b)) }
    }

    /// The distance of a point of piece `k` from the chain there.
    fn away(&self, k: usize, q: Point) -> f64 {
        let own = self.distance(k, q);
        if own <= self.tolerance {
            return own;
        }
        let before = self.before(k).map_or(f64::MAX, |i| self.distance(i, q));
        let next = self.end(k);
        let after = if next < self.pieces.len() { self.distance(next, q) } else { f64::MAX };
        own.min(before).min(after)
    }

    /// The price of the chain: how far the points are off, what its values
    /// cost, and points out of the tolerance on top.
    fn price(&self) -> f64 {
        let mut price = self.cost(STIFF);
        let usual = SPREAD * self.tolerance;
        for (k, piece) in self.pieces.iter().enumerate() {
            price += if piece.arc { ARC_PRICE } else { LINE_PRICE };
            if piece.runs_on {
                price -= PRICE;
            }
            let (a, b) = (self.ends[k], self.ends[self.end(k)]);
            for &q in piece.points.iter().map(|(q, _)| q).chain(&piece.middles) {
                let out = self.away(k, q) - self.tolerance;
                if out > 0. {
                    price += 40. * (out / usual).powi(2);
                }
            }
            if piece.arc {
                // Drawings are straight or clearly round, seldom hardly bent.
                if piece.rise.abs() < self.tolerance {
                    price += PRICE;
                }
                // An arc over the other side of its circle is no reading.
                let half = a.distance(b) / 2.;
                let sweep = 2. * half_sweep(a, b, piece.rise).abs();
                let radius = (half * half + piece.rise * piece.rise) / (2. * piece.rise.abs());
                let length = if radius.is_finite() { radius * sweep } else { 2. * half };
                if sweep > 0.9 * TAU
                    || (length - piece.length).abs() > 0.3 * piece.length + 4. * self.tolerance
                {
                    price += 1000.;
                }
            }
        }
        price
    }

    /// Where the values of joint `k` stand in the equations. A ring is laid
    /// double, so its last joints stand beside its first.
    fn place(&self, k: usize) -> usize {
        let count = self.ends.len();
        let at = if !self.closed {
            k
        } else if k < count.div_ceil(2) {
            2 * k
        } else {
            2 * (count - k) - 1
        };
        at * BLOCK
    }

    /// One step towards the best place of all ends at once.
    fn step(&self, stiffness: f64, damping: f64) -> Option<Vec<f64>> {
        let size = self.ends.len() * BLOCK;
        let mut system = System { matrix: vec![[0.; BAND + 1]; size], right: vec![0.; size] };
        for k in 0..self.pieces.len() {
            self.note_points(&mut system, k);
            if self.pieces[k].runs_on {
                self.note_kink(&mut system, k, stiffness);
            }
        }
        for (k, (&p, &q)) in self.ends.iter().zip(&self.drawn).enumerate() {
            let (at, hold) = (self.place(k), self.hold(k));
            system.note(&[(at, hold)], hold * (p.x - q.x));
            system.note(&[(at + 1, hold)], hold * (p.y - q.y));
        }
        for (i, row) in system.matrix.iter_mut().enumerate() {
            row[0] += damping * row[0] + 1e-9;
            // The ends of an open way stay where they are.
            let joint = i / BLOCK;
            if !self.closed && (joint == 0 || joint + 1 == self.ends.len()) && i % BLOCK < 2 {
                row[0] += 1e12;
            }
        }
        system.solve()
    }

    /// What the points of piece `k` ask of its two ends and its rise.
    fn note_points(&self, system: &mut System, k: usize) {
        let piece = &self.pieces[k];
        let (a, b, rise) = (self.ends[k], self.ends[self.end(k)], piece.rise);
        let (pa, pb) = (self.place(k), self.place(self.end(k)));
        for &(q, w) in &piece.points {
            let w = w.sqrt();
            let (value, slopes) = sloped(a, b, rise, q);
            let turn = if piece.arc { w * slopes[4] } else { 0. };
            let slopes = [
                (pa, w * slopes[0]),
                (pa + 1, w * slopes[1]),
                (pb, w * slopes[2]),
                (pb + 1, w * slopes[3]),
                (pa + 2, turn),
            ];
            system.note(&slopes, w * value);
        }
    }

    /// What running on without a kink where `k` starts asks of both sides.
    fn note_kink(&self, system: &mut System, k: usize, stiffness: f64) {
        let Some(i) = self.before(k) else { return };
        let joints = [i, k, self.end(k)];
        let ends = joints.map(|joint| self.ends[joint]);
        let rises = [self.pieces[i].rise, self.pieces[k].rise];
        let at = |e: [Point; 3], r: [f64; 2]| kink(e[0], e[1], e[2], r[0], r[1]);
        let slope = |high: f64, low: f64| stiffness * wrapped(high - low) / (2. * NUDGE);
        // In a ring of two, both neighbours are the same one.
        let mut slopes: Vec<(usize, f64)> = Vec::with_capacity(8);
        let mut add = |place: usize, value: f64| match slopes.iter_mut().find(|s| s.0 == place) {
            Some(known) => known.1 += value,
            None => slopes.push((place, value)),
        };
        for (joint, &end) in joints.iter().enumerate() {
            for (axis, delta) in
                [Point::new(NUDGE, 0.), Point::new(0., NUDGE)].into_iter().enumerate()
            {
                let (mut high, mut low) = (ends, ends);
                high[joint] = high[joint] + delta;
                low[joint] = low[joint] - delta;
                add(self.place(end) + axis, slope(at(high, rises), at(low, rises)));
            }
        }
        for (which, arc) in [i, k].into_iter().enumerate() {
            if self.pieces[arc].arc {
                let (mut high, mut low) = (rises, rises);
                high[which] += NUDGE;
                low[which] -= NUDGE;
                add(self.place(arc) + 2, slope(at(ends, high), at(ends, low)));
            }
        }
        system.note(&slopes, stiffness * at(ends, rises));
    }

    /// Moves every end and rise until nothing gets better.
    fn settle(&mut self, stages: &[f64]) {
        for &stiffness in stages {
            let mut cost = self.cost(stiffness);
            let mut damping = 1e-3;
            for _ in 0..20 {
                let Some(step) = self.step(stiffness, damping) else { return };
                let before: (Vec<Point>, Vec<f64>) =
                    (self.ends.clone(), self.pieces.iter().map(|p| p.rise).collect());
                for k in 0..self.ends.len() {
                    let at = self.place(k);
                    self.ends[k] = self.ends[k] + Point::new(step[at], step[at + 1]);
                    if let Some(piece) = self.pieces.get_mut(k)
                        && piece.arc
                    {
                        piece.rise += step[at + 2];
                    }
                }
                let new = self.cost(stiffness);
                if new.is_finite() && new < cost {
                    let done = cost - new <= 1e-4 * cost.max(1e-6);
                    cost = new;
                    damping = (damping / 5.).max(1e-9);
                    if done {
                        break;
                    }
                } else {
                    self.ends = before.0;
                    for (piece, rise) in self.pieces.iter_mut().zip(before.1) {
                        piece.rise = rise;
                    }
                    damping *= 8.;
                    if damping > 1e4 {
                        break;
                    }
                }
            }
        }
    }

    /// The pieces from `first` on as an open chain of their own.
    fn window(&self, first: usize, count: usize) -> Self {
        Self {
            closed: false,
            tolerance: self.tolerance,
            ends: (first..=first + count).map(|k| self.ends[k % self.ends.len()]).collect(),
            drawn: (first..=first + count).map(|k| self.drawn[k % self.drawn.len()]).collect(),
            pieces: self.pieces[first..first + count].to_vec(),
        }
    }

    /// Puts back what became of the window of `count` pieces from `first` on.
    fn replace(&mut self, first: usize, count: usize, window: Self) {
        let Self { mut ends, mut drawn, pieces, .. } = window;
        // The last end is the start of what follows, or of the ring itself.
        if self.closed || first + count < self.ends.len() {
            ends.pop();
            drawn.pop();
            self.ends.splice(first..first + count, ends);
            self.drawn.splice(first..first + count, drawn);
        }
        self.pieces.splice(first..first + count, pieces);
    }

    /// Starts a ring `by` pieces later.
    fn turn(&mut self, by: usize) {
        self.ends.rotate_left(by);
        self.drawn.rotate_left(by);
        self.pieces.rotate_left(by);
    }

    /// Starts a ring and the numbers of its points half way round, so that the
    /// joint where it began becomes one like all others.
    fn halfway(&mut self, points: &mut Vec<Point>) {
        let by = self.pieces.len() / 2;
        let start = self.pieces[by].from;
        let count = points.len() - 1;
        points.pop();
        points.rotate_left(start);
        points.push(points[0]);
        for piece in &mut self.pieces {
            piece.from = (piece.from + count - start) % count;
            piece.to = (piece.to + count - start - 1) % count + 1;
            piece.calm &= piece.from != (count - start) % count;
        }
        self.turn(by);
    }

    /// Tries at every joint whether another reading of the drawing is more
    /// plausible: with or without a kink, rounded, straight, or as one piece.
    fn refine(&mut self, points: &[Point]) {
        for _ in 0..4 {
            let mut changed = false;
            let mut tried = 0;
            while tried < self.pieces.len() {
                let whole = self.closed && self.pieces.len() <= 2 * REACH + 1;
                // A ring turns under the window, an open way moves through it.
                let (first, count, at) = if whole {
                    (0, self.pieces.len(), tried)
                } else if self.closed {
                    (0, 2 * REACH + 1, REACH)
                } else {
                    let first = tried.saturating_sub(REACH);
                    let last = (tried + REACH + 1).min(self.pieces.len());
                    (first, last - first, tried - first)
                };
                if self.pieces[first + at].calm {
                    tried += 1;
                    if self.closed && !whole {
                        self.turn(1);
                    }
                    continue;
                }
                let mut window = if whole { self.clone() } else { self.window(first, count) };
                window.settle(&[STIFF]);
                let price = window.price();
                let best = window
                    .readings(at, points)
                    .into_iter()
                    .map(|mut other| {
                        other.settle(&[20., STIFF]);
                        (other.price(), other)
                    })
                    .filter(|(other, _)| *other < price - 0.5)
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                self.pieces[first + at].calm = best.is_none();
                if let Some((_, mut better)) = best {
                    changed = true;
                    for piece in &mut better.pieces {
                        piece.calm = false;
                    }
                    if whole {
                        *self = better;
                    } else {
                        self.replace(first, count, better);
                    }
                }
                tried += 1;
                if self.closed && !whole {
                    self.turn(1);
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Other readings of the piece `k` and of the joint where it starts.
    fn readings(&self, k: usize, points: &[Point]) -> Vec<Self> {
        let mut out = Vec::new();
        let next = self.end(k);
        let free = |chain: &Self, k: usize| k < chain.pieces.len() && !chain.pieces[k].corner;
        let piece = &self.pieces[k];
        // One line instead of a flat arc, one arc instead of a cut corner.
        let mut other = self.clone();
        other.pieces[k].arc = !piece.arc;
        for joint in [k, next] {
            if joint < other.pieces.len() {
                other.pieces[joint].runs_on = !piece.arc
                    && free(self, joint)
                    && self.before(joint).is_some()
                    && self.kink(joint).is_some_and(|kink| kink.abs() < SHARPEST);
            }
        }
        let (a, b) = (other.ends[k], other.ends[next]);
        other.pieces[k].guess(a, b);
        if piece.arc && half_sweep(a, b, piece.rise).abs() < 0.6 {
            // A straight edge whose rounded end was taken along.
            for by in [2, 4] {
                for joint in [k, next] {
                    if joint > 0
                        && free(&other, joint)
                        && other.pieces[joint - 1].to == other.pieces[joint].from
                        && other.pieces[joint].from > other.pieces[joint - 1].from + by
                        && other.pieces[joint].from + by < other.pieces[joint].to
                    {
                        out.push(other.rounded(joint, by, points));
                    }
                }
            }
        }
        out.push(other);
        let Some(i) = self.before(k).filter(|&i| i != k && free(self, k)) else { return out };
        let bent = self.pieces[i].arc || piece.arc;
        let may_run_on = bent && self.kink(k).is_some_and(|kink| kink.abs() < SHARPEST);
        if piece.runs_on || may_run_on {
            let mut other = self.clone();
            other.pieces[k].runs_on = !piece.runs_on;
            out.push(other);
        }
        // Both as one piece, but not over the seam of a ring.
        if i + 1 == k && self.pieces[i].to == piece.from && self.pieces.len() > 2 {
            for arc in [false, true] {
                let mut other = self.clone();
                let one = Piece::new(points, self.pieces[i].from, piece.to, arc, self.tolerance);
                let kept = &self.pieces[i];
                other.pieces[i] = Piece { runs_on: kept.runs_on, corner: kept.corner, ..one };
                other.pieces.remove(k);
                other.ends.remove(k);
                other.drawn.remove(k);
                let (a, b) = (other.ends[i], other.ends[other.end(i)]);
                other.pieces[i].guess(a, b);
                out.push(other);
            }
            // The joint at another drawn point, or an arc around it.
            let (low, high) = (self.pieces[i].from, piece.to);
            let at = piece.from;
            for by in [1, 2, 4] {
                for moved in [at.saturating_sub(by), at + by] {
                    if moved > low && moved < high {
                        let mut other = self.clone();
                        other.assign(i, low, moved, points);
                        other.assign(k, moved, high, points);
                        other.drawn[k] = points[moved];
                        if !piece.runs_on && may_run_on {
                            let mut on = other.clone();
                            on.pieces[k].runs_on = true;
                            out.push(on);
                        }
                        out.push(other);
                    }
                }
                if at > low + by && at + by < high && !piece.runs_on {
                    out.push(self.rounded(k, by, points));
                }
            }
        }
        out
    }

    /// Lets piece `k` stand for other points.
    fn assign(&mut self, k: usize, from: usize, to: usize, points: &[Point]) {
        self.pieces[k].stand_for(points, from, to, self.tolerance);
    }

    /// The joint where `k` starts as an arc over the points `by` before and
    /// after it, running into both sides.
    fn rounded(&self, k: usize, by: usize, points: &[Point]) -> Self {
        let mut other = self.clone();
        let at = self.pieces[k].from;
        let (from, to) = (at - by, at + by);
        other.assign(k - 1, self.pieces[k - 1].from, from, points);
        other.assign(k, to, self.pieces[k].to, points);
        other.pieces[k].runs_on = true;
        let mut arc = Piece::new(points, from, to, true, self.tolerance);
        arc.runs_on = true;
        arc.guess(points[from], points[to]);
        other.pieces.insert(k, arc);
        other.ends[k] = points[to];
        other.ends.insert(k, points[from]);
        other.drawn[k] = points[to];
        other.drawn.insert(k, points[from]);
        other
    }

    /// The chain as curves; an arc that hardly rises is a line.
    fn curves(&self) -> Vec<Curve> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(k, piece)| {
                let (a, b, rise) = (self.ends[k], self.ends[self.end(k)], piece.rise);
                let half = a.distance(b) / 2.;
                let radius = (half * half + rise * rise) / (2. * rise.abs());
                if !piece.arc || rise.abs() < 0.02 * self.tolerance || radius > FLATTEST {
                    return Curve::Line { start: a, end: b };
                }
                let across = (b - a).perpendicular() * (0.5 / half);
                let center = a.lerp(b, 0.5) + across * (rise - rise.signum() * radius);
                Curve::Arc {
                    center,
                    radius,
                    start_angle: (a - center).angle(),
                    sweep: -2. * half_sweep(a, b, rise),
                }
            })
            .collect()
    }
}

/// A symmetric system whose values depend on near neighbours only:
/// `matrix[i][d]` is the entry of row `i`, `d` left of the diagonal.
struct System {
    matrix: Vec<[f64; BAND + 1]>,
    right: Vec<f64>,
}

impl System {
    /// One wish: that `value` becomes zero, with its slope over each place.
    fn note(&mut self, slopes: &[(usize, f64)], value: f64) {
        for &(i, a) in slopes {
            self.right[i] -= a * value;
            for &(j, b) in slopes {
                if j <= i {
                    self.matrix[i][i - j] += a * b;
                }
            }
        }
    }

    fn solve(self) -> Option<Vec<f64>> {
        let Self { mut matrix, mut right } = self;
        let size = right.len();
        for i in 0..size {
            for j in i.saturating_sub(BAND)..=i {
                let mut sum = matrix[i][i - j];
                for k in i.saturating_sub(BAND).max(j.saturating_sub(BAND))..j {
                    sum -= matrix[i][i - k] * matrix[j][j - k];
                }
                if i == j {
                    if sum <= 0. || !sum.is_finite() {
                        return None;
                    }
                    matrix[i][0] = sum.sqrt();
                } else {
                    matrix[i][i - j] = sum / matrix[j][0];
                }
            }
        }
        for i in 0..size {
            for k in i.saturating_sub(BAND)..i {
                right[i] -= matrix[i][i - k] * right[k];
            }
            right[i] /= matrix[i][0];
        }
        for i in (0..size).rev() {
            for k in i + 1..=(i + BAND).min(size - 1) {
                right[i] -= matrix[k][k - i] * right[k];
            }
            right[i] /= matrix[i][0];
        }
        Some(right)
    }
}

/// The point of a shape nearest to `p`.
fn foot(shape: &Shape, p: Point) -> Point {
    match *shape {
        Shape::Line { on, along } => on + along * (p - on).dot(along),
        Shape::Arc { center, radius, .. } => {
            let out = p - center;
            center + out * (radius / out.norm().max(1e-12))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn through(points: &[Point]) -> Contour {
        let curves = points.windows(2).map(|p| Curve::Line { start: p[0], end: p[1] }).collect();
        Contour { layer: "0".into(), curves }
    }

    /// The way through the corners in steps of about a millimetre, every
    /// other point `high` to the left, as tracing a picture leaves it.
    fn stepped(corners: &[Point], high: f64) -> Vec<Point> {
        let mut points = Vec::new();
        for side in corners.windows(2) {
            let steps = (side[0].distance(side[1]).round()).max(2.);
            let across = (side[1] - side[0]).perpendicular() * (high / side[0].distance(side[1]));
            let mut step = 0.;
            while step < steps {
                let odd = step % 2. > 0.5;
                let on = side[0].lerp(side[1], step / steps);
                points.push(if odd { on + across } else { on });
                step += 1.;
            }
        }
        points.extend(corners.last());
        points
    }

    fn plate(turned: f64) -> Vec<Point> {
        [(0., 0.), (40., 0.), (40., 20.), (0., 20.), (0., 0.)]
            .map(|(x, y)| at(x, y).rotated(turned))
            .to_vec()
    }

    #[test]
    fn stepped_edges_become_lines_with_sharp_corners() {
        let corners = plate(0.23);
        let drawn = through(&stepped(&corners, 0.1));
        let smooth = smoothed(&drawn, 0.2).unwrap();
        assert_eq!(smooth.curves.len(), 4, "{:?}", smooth.curves);
        assert!(smooth.is_closed());
        assert!(smooth.curves.iter().all(|c| matches!(c, Curve::Line { .. })));
        for corner in &corners {
            let nearest =
                smooth.curves.iter().map(|c| c.start().distance(*corner)).fold(9., f64::min);
            assert!(nearest < 0.12, "a corner moved {nearest} mm");
        }
    }

    #[test]
    fn a_stepped_ring_becomes_one_circle() {
        let ring: Vec<Point> = (0..=180)
            .map(|i| {
                let radius = if i % 2 == 1 { 30.1 } else { 30. };
                at(5., -3.) + Point::direction(TAU * f64::from(i % 180) / 180.) * radius
            })
            .collect();
        let smooth = smoothed(&through(&ring), 0.2).unwrap();
        let [Curve::Arc { center, radius, sweep, .. }] = smooth.curves[..] else {
            panic!("{:?}", smooth.curves)
        };
        assert!(center.distance(at(5., -3.)) < 0.02 && (radius - 30.05).abs() < 0.03);
        assert!((sweep.abs() - TAU).abs() < 1e-9);
    }

    #[test]
    fn round_ends_run_on_from_straight_edges_without_a_kink() {
        // A slot of 40 by 10, its round ends drawn as polygons.
        let mut corners = vec![at(0., 0.), at(30., 0.)];
        corners.extend(
            (1..=24).map(|i| at(30., 5.) + Point::direction(PI * (f64::from(i) / 24. - 0.5)) * 5.),
        );
        corners.push(at(0., 10.));
        corners.extend(
            (1..=24).map(|i| at(0., 5.) + Point::direction(PI * (f64::from(i) / 24. + 0.5)) * 5.),
        );
        *corners.last_mut().unwrap() = corners[0];
        let drawn = through(
            &stepped(&corners[..2], 0.08)
                .into_iter()
                .chain(corners[2..].iter().copied())
                .collect::<Vec<_>>(),
        );
        let smooth = smoothed(&drawn, 0.16).unwrap();
        assert!(smooth.is_closed() && smooth.curves.len() <= 6, "{:?}", smooth.curves);
        assert!(
            smooth
                .curves
                .iter()
                .any(|c| matches!(c, Curve::Arc { radius, .. } if (radius - 5.).abs() < 0.2))
        );
        for (i, curve) in smooth.curves.iter().enumerate() {
            let next = &smooth.curves[(i + 1) % smooth.curves.len()];
            let (u, v) = (curve.tangent(1.), next.tangent(0.));
            assert!(u.cross(v).atan2(u.dot(v)).abs() < 0.05, "a kink behind {curve:?}");
        }
    }

    #[test]
    fn what_has_no_steps_stays_exactly_as_drawn() {
        let hexagon: Vec<Point> =
            (0..=6).map(|i| Point::direction(TAU * f64::from(i % 6) / 6.) * 8.).collect();
        let star: Vec<Point> = (0..=24)
            .map(|i| {
                Point::direction(TAU * f64::from(i % 24) / 24.) * if i % 2 == 0 { 20. } else { 12. }
            })
            .collect();
        let circle = Contour { layer: "0".into(), curves: vec![Curve::circle(at(50., 0.), 4.)] };
        let drawing = Drawing {
            contours: vec![through(&plate(0.)), through(&hexagon), through(&star), circle],
        };
        assert_eq!(smooth(&drawing, 0.2, &[]), (drawing.clone(), 0));
        assert!((strength(&drawing, &[]) - GENTLEST).abs() < 1e-12);
    }

    #[test]
    fn an_open_path_keeps_its_ends() {
        let (start, end) = (at(0., 0.), at(35., 25.));
        let drawn = through(&stepped(&[start, at(35., 0.), end], 0.1));
        let smooth = smoothed(&drawn, 0.2).unwrap();
        assert_eq!(smooth.curves.len(), 2, "{:?}", smooth.curves);
        assert!(smooth.start().unwrap().distance(start) < 1e-6);
        assert!(smooth.end().unwrap().distance(end) < 1e-6);
    }

    #[test]
    fn the_steps_say_how_strongly_to_smooth() {
        let drawing = |high: f64| Drawing { contours: vec![through(&stepped(&plate(0.3), high))] };
        for high in [0.04, 0.1] {
            let strength = strength(&drawing(high), &[]);
            assert!(strength > 1.5 * high && strength < 3. * high, "{high}: {strength}");
        }
        // Even the coarsest steps are not smoothed further than this by themselves.
        assert!(strength(&drawing(0.6), &[]) <= STRONGEST);
    }

    #[test]
    fn nothing_strays_from_the_drawn_points() {
        // A leaf: two arcs that meet in sharp tips, drawn in short lines.
        let half = |turned: f64| {
            (0..40).map(move |i| {
                let angle = PI / 4. + PI / 2. * f64::from(i) / 40.;
                (Point::direction(angle) * 30. - at(0., 30. * (PI / 4.).sin())).rotated(turned)
            })
        };
        let mut points: Vec<Point> = half(0.).chain(half(PI)).collect();
        points.push(points[0]);
        let drawn = through(&points);
        let smooth = smoothed(&drawn, 0.05).unwrap();
        assert!(smooth.curves.len() <= 4, "{:?}", smooth.curves);
        for point in &points {
            let off = smooth
                .curves
                .iter()
                .map(|c| openlaser_core::fit::curve_distance(*point, c))
                .fold(f64::MAX, f64::min);
            assert!(off <= 0.065, "{off} mm off");
        }
    }
}
