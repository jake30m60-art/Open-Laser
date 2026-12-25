// SPDX-License-Identifier: GPL-3.0-or-later

//! Cutting a prepared drawing longer than the machine's Y travel in
//! sections, the sheet pushed on between them.
//!
//! The drawing is divided along Y at boundaries. A contour that fits into
//! one section is cut there whole; one that crosses a boundary is divided
//! at it, each piece overlapping the next a little and starting and ending
//! in the waste. Boundaries are chosen where few contours cross, on
//! straight stretches running across them, away from corners.
//!
//! Just past each boundary two crosses are marked in the waste beside the
//! parts, far apart in X and at exactly the same Y: from one to the other
//! the head moves along X alone, so the operator sees how straight the sheet
//! lies. The head finds them again after the push, which gives the sheet's
//! place and angle for the next section.

use crate::{Error, Result};
use openlaser_core::geometry::{Bounds, Contour, Curve, Point};
use openlaser_core::toolpath::{
    LeadRole, PreparedContour, PreparedSegment, SegmentProcess, Toolpath,
};
use std::f64::consts::TAU;

/// The layer the crosses are on.
pub const MARK_LAYER: &str = "openlaser-fadenkreuz";

/// Lengths below this are nothing.
const TINY: f64 = 1e-6;
/// How far apart the places tried for a boundary lie.
const BOUNDARY_STEP: f64 = 2.;
/// A crossing nearer than this to a line's end is as good as in a corner.
const CORNER_MM: f64 = 5.;
/// The least room between a cross and any contour.
const MARK_ROOM: f64 = 3.;
/// How far apart the places tried for a cross lie.
const MARK_STEP: f64 = 3.;
/// The least distance between the two crosses of a boundary: nearer, the
/// angle they give is not worth having.
pub const MIN_MARK_DISTANCE: f64 = 100.;
/// How many of the best boundaries are tried for room for crosses.
const MARK_TRIES: usize = 60;

/// How a drawing is divided.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The longest stretch of the drawing one section covers.
    pub max_length: f64,
    /// The longest stretch the head reaches in one position of the sheet.
    pub reach: f64,
    /// How far the head reaches across, along X.
    pub width: f64,
    /// How far each piece of a divided contour runs past the boundary.
    pub overlap: f64,
    /// The length of the short leads at the boundary.
    pub lead: f64,
    /// How much sheet lies around the drawing, for the crosses.
    pub edge: f64,
    /// The sheet itself, when known; the crosses stay on it.
    pub sheet: Option<Bounds>,
    /// The width of a cross.
    pub mark_size: f64,
    /// How far past the boundary the crosses may lie.
    pub mark_zone: f64,
}

impl Options {
    /// The longest a section can be for the head to reach the pieces that
    /// run over its boundaries and the crosses past it as well.
    #[must_use]
    pub fn longest(&self) -> f64 {
        self.reach - self.over() - self.past()
    }

    /// How far the pieces of a divided contour run over a boundary.
    fn over(&self) -> f64 {
        self.overlap + self.lead
    }

    /// How far past its boundary a section goes at the least: to the end of
    /// its pieces, or of crosses right past it.
    fn past(&self) -> f64 {
        self.over().max(MARK_ROOM + self.mark_size)
    }

    /// Where the section past the boundary `before` begins to cut; the first
    /// one at the edge of all there is.
    fn begins(&self, before: Option<f64>, bounds: Bounds) -> f64 {
        before.map_or(bounds.min.y, |at| at - self.over())
    }

    /// Whether both sections at the boundary `index` reach a cross at the
    /// height `y`: the one that engraves it, and the one that looks for it
    /// and then cuts to its own end.
    #[must_use]
    pub fn reaches(&self, boundaries: &[f64], bounds: Bounds, index: usize, y: f64) -> bool {
        let half = self.mark_size * 0.5;
        let begins = self.begins(index.checked_sub(1).map(|b| boundaries[b]), bounds);
        let ends = boundaries.get(index + 1).map_or(bounds.max.y, |at| at + self.past());
        y + half - begins <= self.reach && ends - (y - half) <= self.reach
    }
}

/// Where a drawing is divided.
#[derive(Clone, Debug, PartialEq)]
pub struct Division {
    /// The extent of all there is to cut.
    pub bounds: Bounds,
    /// The boundaries along Y, first to last.
    pub boundaries: Vec<f64>,
    /// How far down each section goes: to the pieces that run over its
    /// boundary, the crosses it looks for, or a contour across the boundary
    /// that it cuts whole.
    pub starts: Vec<f64>,
    /// The two crosses past each boundary, left and right; none where there
    /// is no room for them in the waste.
    pub marks: Vec<Option<[Point; 2]>>,
}

fn refused(reason: impl Into<String>) -> Error {
    crate::feature("sections", reason)
}

/// Divides what `toolpath` cuts. `boundaries` and `marks` given by the
/// operator are kept; the rest is worked out.
pub fn divide(
    toolpath: &Toolpath,
    sheet: &[Contour],
    options: &Options,
    boundaries: Option<&[f64]>,
    marks: Option<&[[Point; 2]]>,
) -> Result<Division> {
    let bounds = toolpath.bounds().ok_or_else(|| refused("there is nothing to cut"))?;
    if !(options.max_length.is_finite() && options.max_length >= 50.)
        || options.max_length > options.reach
    {
        return Err(refused("a section must be 50 mm to the machine's travel long"));
    }
    if bounds.width() > options.width {
        return Err(refused(format!(
            "the drawing is {:.0} mm wide, the machine reaches {:.0} mm; turn it by 90°",
            bounds.width(),
            options.width
        )));
    }
    let room = Room::new(toolpath, sheet, options, bounds);
    let chosen = match boundaries {
        Some(given) => {
            // They may lie outside what is cut now: only a selection of the
            // drawing, for one.
            let rising = given.windows(2).all(|w| w[1] > w[0] + TINY);
            if !rising || given.iter().any(|at| !at.is_finite()) {
                return Err(refused("the boundaries must rise from one to the next"));
            }
            given.to_vec()
        }
        None => choose_boundaries(toolpath, &room, options, bounds),
    };
    let mut from = bounds.min.y;
    for &to in chosen.iter().chain([&bounds.max.y]) {
        let to = to.clamp(from, bounds.max.y.max(from));
        if to - from > options.reach + TINY {
            return Err(refused(format!(
                "a section is {:.0} mm long, the machine reaches {:.0} mm",
                to - from,
                options.reach
            )));
        }
        from = to;
    }
    let given = marks.filter(|given| given.len() == chosen.len());
    if given.is_some_and(|g| g.iter().any(|[a, b]| a.distance(*b) < MIN_MARK_DISTANCE)) {
        return Err(refused(format!(
            "the two crosses must be at least {MIN_MARK_DISTANCE:.0} mm apart"
        )));
    }
    let extents: Vec<Bounds> = toolpath.contours.iter().filter_map(reach_of).collect();
    let mut division =
        Division { bounds, boundaries: chosen, starts: vec![bounds.min.y], marks: Vec::new() };
    // One boundary after the other: how far down a section goes decides what
    // it reaches at its far end, and that what is left to the next one.
    for (i, &at) in division.boundaries.clone().iter().enumerate() {
        let pair = given.map_or_else(|| room.marks(division.starts[i], at), |given| Some(given[i]));
        let crosses = pair.into_iter().flatten().map(|m| m.y - options.mark_size * 0.5);
        let whole = extents
            .iter()
            .filter(|e| {
                section_at(&division.boundaries, e.min.y) == i
                    && whole_in(**e, &division, options) == Some(i + 1)
            })
            .map(|e| e.min.y);
        let start = crosses.chain(whole).fold(options.begins(Some(at), bounds), f64::min);
        division.marks.push(pair);
        division.starts.push(start);
    }
    Ok(division)
}

/// The boundaries, one after another: as few sections as the length needs,
/// each boundary at the best place that still lets the rest fit.
fn choose_boundaries(
    toolpath: &Toolpath,
    room: &Room<'_>,
    options: &Options,
    bounds: Bounds,
) -> Vec<f64> {
    let mut count = 1;
    while f64::from(count) * options.max_length < bounds.height() - TINY {
        count += 1;
    }
    let ends: Vec<f64> = toolpath
        .contours
        .iter()
        .filter_map(|c| c.segments.iter().map(|s| s.curve.bounds()).reduce(Bounds::union))
        .flat_map(|b| [b.min.y, b.max.y])
        .collect();
    let mut chosen = Vec::new();
    let mut from = bounds.min.y;
    for left in (1..count).rev() {
        let high = from + options.max_length;
        let low = (bounds.max.y - f64::from(left) * options.max_length)
            .max(from + options.max_length * 0.4)
            .min(high);
        let mut tried: Vec<(f64, f64)> = Vec::new();
        let mut at = high;
        while at >= low - TINY {
            // Beside a contour rather than along its edge.
            let along = ends.iter().any(|y| (y - at).abs() < CORNER_MM);
            let cost = boundary_cost(toolpath, at) + f64::from(u8::from(along)) * 0.5;
            tried.push((cost + (high - at) * 0.002, at));
            at -= BOUNDARY_STEP;
        }
        tried.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = tried
            .iter()
            .take(MARK_TRIES)
            .find(|(_, at)| {
                let begins = options.begins(chosen.last().copied(), bounds);
                room.marks(begins, *at).is_some()
            })
            .or_else(|| tried.first())
            .map_or(high, |(_, at)| *at);
        chosen.push(best);
        from = best;
    }
    chosen
}

/// How bad it is to divide at `y`: what crosses there, and how.
fn boundary_cost(toolpath: &Toolpath, y: f64) -> f64 {
    let mut cost = 0.;
    for segment in toolpath.contours.iter().flat_map(|c| &c.segments) {
        if segment.process.run_up {
            continue;
        }
        for t in crossings(&segment.curve, y) {
            let across = segment.curve.tangent(t).y.abs();
            let near = t.min(1. - t) * segment.curve.length();
            cost += 1. + 3. * (1. - across);
            if matches!(segment.curve, Curve::Arc { .. }) {
                cost += 3.;
            }
            if near < CORNER_MM {
                cost += 2.;
            }
        }
    }
    cost
}

/// Where a curve passes through `y`, as fractions of it, in order.
fn crossings(curve: &Curve, y: f64) -> Vec<f64> {
    let mut found = Vec::new();
    match *curve {
        Curve::Line { start, end } => {
            if (start.y < y) != (end.y < y) {
                found.push((y - start.y) / (end.y - start.y));
            }
        }
        Curve::Arc { center, radius, start_angle, sweep } => {
            let height = (y - center.y) / radius;
            if height.abs() < 1. {
                let up = height.asin();
                for angle in [up, std::f64::consts::PI - up] {
                    let along = if sweep >= 0. {
                        (angle - start_angle).rem_euclid(TAU)
                    } else {
                        (start_angle - angle).rem_euclid(TAU)
                    };
                    let mut t = along / sweep.abs();
                    while t <= 1. {
                        found.push(t);
                        t += TAU / sweep.abs();
                    }
                }
            }
        }
    }
    found.retain(|t| *t > TINY && *t < 1. - TINY);
    found.sort_by(f64::total_cmp);
    found
}

/// A path as points, with its extent.
type Path = (Bounds, Vec<Point>);

fn path(curves: &[Curve]) -> Option<Path> {
    let points = points(curves);
    extent(&points).map(|b| (b, points))
}

/// Every path the head cuts.
fn paths_of(toolpath: &Toolpath) -> Vec<Path> {
    toolpath
        .contours
        .iter()
        .filter_map(|c| path(&c.segments.iter().map(|s| s.curve).collect::<Vec<_>>()))
        .collect()
}

/// Whether no path comes nearer to `at` than `clear`.
fn clear_of(paths: &[Path], at: Point, clear: f64) -> bool {
    !paths.iter().any(|(b, path)| {
        near(b, at, clear) && path.windows(2).any(|w| to_line(at, w[0], w[1]) < clear)
    })
}

fn near(b: &Bounds, at: Point, by: f64) -> bool {
    at.x > b.min.x - by && at.x < b.max.x + by && at.y > b.min.y - by && at.y < b.max.y + by
}

/// What the crosses must keep clear of.
struct Room<'a> {
    options: &'a Options,
    bounds: Bounds,
    /// Every path the head cuts.
    paths: Vec<Path>,
    /// The outlines of the parts, as closed polygons.
    parts: Vec<Path>,
}

impl<'a> Room<'a> {
    fn new(toolpath: &Toolpath, sheet: &[Contour], options: &'a Options, bounds: Bounds) -> Self {
        Self {
            options,
            bounds,
            paths: paths_of(toolpath),
            parts: sheet.iter().filter(|c| c.is_closed()).filter_map(|c| path(&c.curves)).collect(),
        }
    }

    /// Whether a cross at `at` lies in the waste, clear of every path.
    fn free(&self, at: Point) -> bool {
        !self.parts.iter().any(|(b, polygon)| near(b, at, 0.) && inside(polygon, at))
            && clear_of(&self.paths, at, self.options.mark_size * 0.5 + MARK_ROOM)
    }

    /// From where to where along X the middle of a cross can lie.
    fn across(&self) -> (f64, f64) {
        let (low, high) = self.options.sheet.map_or(
            (self.bounds.min.x - self.options.edge, self.bounds.max.x + self.options.edge),
            |s| (s.min.x, s.max.x),
        );
        let keep = self.options.mark_size * 0.5 + 2.;
        (low + keep, high - keep)
    }

    /// The two crosses for a boundary at `y` of a section that begins at
    /// `from`: past it, level with each other, as far apart as the waste
    /// allows.
    fn marks(&self, from: f64, y: f64) -> Option<[Point; 2]> {
        let half = self.options.mark_size * 0.5;
        let (left, right) = self.across();
        let edge = self.options.sheet.map_or(self.bounds.max.y + self.options.edge, |s| s.max.y);
        // On the sheet, near the boundary, and within the section's reach.
        let top = (edge - 2.).min(y + self.options.mark_zone).min(from + self.options.reach) - half;
        let mut best: Option<[Point; 2]> = None;
        let mut height = y + half + MARK_ROOM;
        while height <= top {
            let find = |from_left: bool| {
                let mut away = 0.;
                while away <= right - left {
                    let x = if from_left { left + away } else { right - away };
                    let at = Point::new(x, height);
                    if self.free(at) {
                        return Some(at);
                    }
                    away += MARK_STEP;
                }
                None
            };
            if let Some((a, b)) = find(true).zip(find(false)) {
                let apart = b.x - a.x;
                if apart >= MIN_MARK_DISTANCE && best.is_none_or(|[p, q]| apart > q.x - p.x + TINY)
                {
                    best = Some([a, b]);
                }
                if apart >= right - left - TINY {
                    break;
                }
            }
            height += MARK_STEP;
        }
        best
    }

    /// The free place level with `at` nearest to `other`, on its side of
    /// `at` and far enough from it; `other`'s own X when there is none.
    fn level(&self, at: Point, other: Point) -> Point {
        let (left, right) = self.across();
        let side = if other.x < at.x { -1. } else { 1. };
        let fits = |x: f64| {
            (left..=right).contains(&x)
                && (x - at.x) * side >= MIN_MARK_DISTANCE
                && self.free(Point::new(x, at.y))
        };
        let mut off = 0.;
        while off <= right - left {
            // Outwards first: the farther apart, the better the angle.
            for x in [other.x + side * off, other.x - side * off] {
                if fits(x) {
                    return Point::new(x, at.y);
                }
            }
            off += MARK_STEP;
        }
        Point::new(other.x, at.y)
    }
}

/// The crosses for one of `boundaries`, where a division puts them by
/// itself; none without room for them.
#[must_use]
pub fn crosses(
    toolpath: &Toolpath,
    sheet: &[Contour],
    bounds: Bounds,
    options: &Options,
    boundaries: &[f64],
    index: usize,
) -> Option<[Point; 2]> {
    let begins = options.begins(index.checked_sub(1).map(|b| boundaries[b]), bounds);
    Room::new(toolpath, sheet, options, bounds).marks(begins, *boundaries.get(index)?)
}

/// Where the other cross of a boundary goes when one is put at `at` by hand:
/// level with it, in the waste nearest to where it was.
#[must_use]
pub fn level_with(
    toolpath: &Toolpath,
    sheet: &[Contour],
    bounds: Bounds,
    options: &Options,
    at: Point,
    other: Point,
) -> Point {
    Room::new(toolpath, sheet, options, bounds).level(at, other)
}

fn extent(points: &[Point]) -> Option<Bounds> {
    let mut rest = points.iter();
    let mut bounds = Bounds::of(*rest.next()?);
    rest.for_each(|p| bounds.include(*p));
    Some(bounds)
}

/// The curves as points, fine enough to measure a cross's room by.
fn points(curves: &[Curve]) -> Vec<Point> {
    let mut points = Vec::new();
    for curve in curves {
        if points.is_empty() {
            points.push(curve.start());
        }
        let steps: u32 = match curve {
            Curve::Line { .. } => 1,
            Curve::Arc { .. } => 32,
        };
        points.extend((1..=steps).map(|i| curve.point(f64::from(i) / f64::from(steps))));
    }
    points
}

fn inside(polygon: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

fn to_line(p: Point, a: Point, b: Point) -> f64 {
    let along = b - a;
    let squared = along.dot(along);
    let t = if squared > 0. { ((p - a).dot(along) / squared).clamp(0., 1.) } else { 0. };
    p.distance(a.lerp(b, t))
}

/// One section of the toolpath: what is cut in it, the crosses past its
/// boundary first.
pub fn section(
    toolpath: &Toolpath,
    division: &Division,
    options: &Options,
    index: usize,
) -> Result<Toolpath> {
    if index > division.boundaries.len() {
        return Err(refused("there is no such section"));
    }
    let mut contours = Vec::new();
    if let Some(Some(marks)) = division.marks.get(index) {
        contours.extend(marks.iter().flat_map(|at| cross(*at, options.mark_size)));
    }
    // Every path, once a contour is divided: its short leads keep clear.
    let mut paths: Option<Vec<Path>> = None;
    for contour in &toolpath.contours {
        let Some(extent) = reach_of(contour) else { continue };
        match whole_in(extent, division, options) {
            Some(at) if at == index => contours.push(contour.clone()),
            Some(_) => {}
            None if is_fill(contour) => contours.extend(fill_lines(contour, division, index)?),
            None => {
                let paths = paths.get_or_insert_with(|| paths_of(toolpath));
                contours.extend(pieces(contour, paths, division, options, index));
            }
        }
    }
    Ok(Toolpath { contours, warnings: toolpath.warnings.clone() })
}

/// A cross as two strokes.
fn cross(at: Point, size: f64) -> [PreparedContour; 2] {
    let half = size * 0.5;
    [Point::new(half, 0.), Point::new(0., half)].map(|arm| {
        let curve = Curve::Line { start: at - arm, end: at + arm };
        PreparedContour {
            sources: Vec::new(),
            lead_target: None,
            layer: MARK_LAYER.to_owned(),
            closed: false,
            depth: 0,
            inner: false,
            segments: vec![PreparedSegment::new(curve, SegmentProcess::default())],
            film: Vec::new(),
        }
    })
}

/// The extent of all the head does for a contour.
fn reach_of(contour: &PreparedContour) -> Option<Bounds> {
    contour.segments.iter().map(|s| s.curve.bounds()).reduce(Bounds::union)
}

/// The section the height `y` lies in.
fn section_at(boundaries: &[f64], y: f64) -> usize {
    boundaries.partition_point(|b| *b <= y)
}

/// The section a contour of this extent is cut in whole, or none when it
/// must be divided. How far down the section it begins in goes must be
/// known.
fn whole_in(extent: Bounds, division: &Division, options: &Options) -> Option<usize> {
    let (low, high) = (extent.min.y, extent.max.y);
    let first = section_at(&division.boundaries, low);
    let last = section_at(&division.boundaries, high - TINY).max(first);
    if first == last {
        return Some(first);
    }
    if last > first + 1 {
        return None;
    }
    // Over one boundary: whole in the section before it when the head
    // reaches its far end there, else in the one after.
    let ends = division
        .boundaries
        .get(last)
        .map_or(division.bounds.max.y, |b| b + options.mark_zone + options.mark_size * 0.5);
    if high - division.starts[first] <= options.reach {
        Some(first)
    } else if ends.max(high) - low <= options.reach {
        Some(last)
    } else {
        None
    }
}

/// Whether a contour is an engraving's scan lines or a flying cut.
#[must_use]
pub fn is_fill(contour: &PreparedContour) -> bool {
    contour.segments.iter().any(|s| s.process.run_up || s.process.levels.is_some())
}

/// The scan lines of an engraving that lie in the section. The lines run
/// along X, so each belongs to one section.
fn fill_lines(
    contour: &PreparedContour,
    division: &Division,
    index: usize,
) -> Result<Vec<PreparedContour>> {
    let of = |s: &PreparedSegment| {
        let y = s.curve.point(0.5).y;
        section_at(&division.boundaries, y)
    };
    let marks = |s: &PreparedSegment| !s.process.run_up;
    if contour.segments.iter().any(|s| {
        marks(s) && division.boundaries.iter().any(|b| !crossings(&s.curve, *b).is_empty())
    }) {
        return Err(refused(
            "an engraved area or a flying cut runs across a boundary; engrave it with lines at 0°, switch flying cut off, or move the boundary",
        ));
    }
    let mut found = Vec::new();
    let mut run: Vec<PreparedSegment> = Vec::new();
    let mut lead_in: Option<PreparedSegment> = None;
    let mut keep = |run: &mut Vec<PreparedSegment>| {
        let segments = std::mem::take(run);
        if segments.iter().any(marks) {
            found.push(PreparedContour { segments, film: Vec::new(), ..contour.clone() });
        }
    };
    for segment in &contour.segments {
        if marks(segment) {
            if of(segment) == index {
                if run.is_empty() {
                    run.extend(lead_in.take());
                }
                run.push(segment.clone());
            } else {
                keep(&mut run);
            }
        } else if run.is_empty() {
            lead_in = Some(segment.clone());
        } else {
            run.push(segment.clone());
        }
    }
    keep(&mut run);
    Ok(found)
}

/// The contour without its leads and without what runs past its own start.
fn core(contour: &PreparedContour) -> Vec<PreparedSegment> {
    let mut segments: Vec<PreparedSegment> =
        contour.segments.iter().filter(|s| s.process.lead.is_none()).cloned().collect();
    if !contour.closed {
        return segments;
    }
    let bare: f64 = contour.film.iter().map(Curve::length).sum();
    let mut over = segments.iter().map(|s| s.curve.length()).sum::<f64>() - bare;
    if bare <= 0. {
        return segments;
    }
    while over > TINY
        && let Some(last) = segments.pop()
    {
        let length = last.curve.length();
        if length > over + TINY {
            segments.push(last.slice(0., 1. - over / length));
        }
        over -= length;
    }
    segments
}

/// Twice the area is enough: only its sign is asked for.
fn loop_area(segments: &[PreparedSegment]) -> f64 {
    let curves: Vec<Curve> = segments.iter().map(|s| s.curve).collect();
    let points = points(&curves);
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum()
}

/// The segment from `from` to `to`, its stops only where it began.
fn part(segment: &PreparedSegment, from: f64, to: f64) -> PreparedSegment {
    let mut part = segment.slice(from, to);
    if from > 0. {
        part.process.repierce = false;
        part.process.cool_ms = 0;
    }
    part
}

/// The pieces of a divided contour in the section, each with a little
/// overlap and short leads in the waste.
fn pieces(
    contour: &PreparedContour,
    paths: &[Path],
    division: &Division,
    options: &Options,
    index: usize,
) -> Vec<PreparedContour> {
    let core = core(contour);
    let area = loop_area(&core);
    let mut parts: Vec<(usize, PreparedSegment)> = Vec::new();
    for segment in core {
        let mut cuts: Vec<f64> =
            division.boundaries.iter().flat_map(|b| crossings(&segment.curve, *b)).collect();
        cuts.sort_by(f64::total_cmp);
        let mut from = 0.;
        for to in cuts.into_iter().chain([1.]) {
            if (to - from) * segment.curve.length() > TINY {
                let part = part(&segment, from, to);
                let y = part.curve.point(0.5).y;
                parts.push((section_at(&division.boundaries, y), part));
            }
            from = to;
        }
    }
    let joined =
        |a: &PreparedSegment, b: &PreparedSegment| a.curve.end().distance(b.curve.start()) < 1e-3;
    let closes =
        contour.closed && parts.first().zip(parts.last()).is_some_and(|(a, b)| joined(&b.1, &a.1));
    if closes && let Some(turn) = (1..parts.len()).find(|&i| parts[i].0 != parts[i - 1].0) {
        parts.rotate_left(turn);
    }
    let count = parts.len();
    // The neighbour's stretch next to a piece, for the overlap.
    let beyond = |at: usize, after: bool| -> Option<PreparedSegment> {
        let next = if after {
            if at + 1 < count {
                at + 1
            } else if closes {
                0
            } else {
                return None;
            }
        } else if at > 0 {
            at - 1
        } else if closes {
            count - 1
        } else {
            return None;
        };
        let (here, there) = (&parts[at].1, &parts[next].1);
        let touches = if after { joined(here, there) } else { joined(there, here) };
        let length = there.curve.length();
        let share = (options.overlap / length).min(1.);
        (touches && share > 0. && parts[next].0 != parts[at].0).then(|| {
            let (from, to) = if after { (0., share) } else { (1. - share, 1.) };
            let mut over = there.slice(from, to);
            over.process.repierce = false;
            over.process.cool_ms = 0;
            over
        })
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at < count {
        let mut end = at + 1;
        while end < count && parts[end].0 == parts[at].0 && joined(&parts[end - 1].1, &parts[end].1)
        {
            end += 1;
        }
        if parts[at].0 == index {
            let mut segments: Vec<PreparedSegment> = Vec::new();
            let (before, after) = (beyond(at, false), beyond(end - 1, true));
            let (starts, stops) = (before.is_some(), after.is_some());
            segments.extend(before);
            segments.extend(parts[at..end].iter().map(|(_, s)| s.clone()));
            segments.extend(after);
            if !closes {
                // It begins and ends where the whole does, with its leads.
                let led = |role| {
                    let lead = move |s: &&PreparedSegment| s.process.lead == Some(role);
                    contour.segments.iter().filter(lead).cloned()
                };
                if at == 0 {
                    segments.splice(0..0, led(LeadRole::Entry));
                }
                if end == count {
                    segments.extend(led(LeadRole::Exit));
                }
            }
            if contour.closed {
                // The waste lies inside a cut-out and outside an outline.
                let left = (area > 0.) == contour.inner;
                add_leads(&mut segments, left, [starts, stops], |at, way| {
                    lead_length(paths, at, way, options.lead)
                });
            }
            found.push(PreparedContour {
                sources: contour.sources.clone(),
                lead_target: None,
                layer: contour.layer.clone(),
                closed: false,
                depth: contour.depth,
                inner: contour.inner,
                film: segments.iter().map(|s| s.curve).collect(),
                segments,
            });
        }
        at = end;
    }
    found
}

/// How long a lead from `at` the way `way` can be, up to `longest`, without
/// coming near another cut: a narrow slot or a part close by leaves room for
/// a shorter one, or for none.
fn lead_length(paths: &[Path], at: Point, way: Point, longest: f64) -> f64 {
    let clear = |length: f64| {
        (1..=4).all(|i| {
            let along = length * f64::from(i) * 0.25;
            // Its own path lies 0.8 of the way beside it.
            clear_of(paths, at + way * along, along * 0.4)
        })
    };
    [1., 0.7, 0.4].map(|share| share * longest).into_iter().find(|l| clear(*l)).unwrap_or(0.)
}

/// Short straight leads from and into the waste, on its side of the path;
/// `length` says how long one from a point in a direction can be.
fn add_leads(
    segments: &mut Vec<PreparedSegment>,
    left: bool,
    [starts, stops]: [bool; 2],
    length: impl Fn(Point, Point) -> f64,
) {
    let tip = |(at, tangent): (Point, Point), along: f64| {
        let side = if left { tangent.perpendicular() } else { tangent.perpendicular() * -1. };
        let way = side * 0.8 + tangent * along;
        let length = length(at, way);
        (length > TINY).then(|| at + way * length)
    };
    let lead = |role| SegmentProcess { lead: Some(role), ..SegmentProcess::default() };
    let first = segments.first().map(|s| (s.curve.start(), s.curve.tangent(0.)));
    let last = segments.last().map(|s| (s.curve.end(), s.curve.tangent(1.)));
    if let Some(place) = first.filter(|_| starts)
        && let Some(start) = tip(place, -0.6)
    {
        let curve = Curve::Line { start, end: place.0 };
        segments.insert(0, PreparedSegment::new(curve, lead(LeadRole::Entry)));
    }
    if let Some(place) = last.filter(|_| stops)
        && let Some(end) = tip(place, 0.6)
    {
        let curve = Curve::Line { start: place.0, end };
        segments.push(PreparedSegment::new(curve, lead(LeadRole::Exit)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openlaser_core::features::Features;
    use openlaser_core::geometry::Drawing;

    fn options() -> Options {
        Options {
            max_length: 850.,
            reach: 940.,
            width: 1360.,
            overlap: 1.,
            lead: 3.,
            edge: 20.,
            sheet: None,
            mark_size: 10.,
            mark_zone: 60.,
        }
    }

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
        let (right, top) = (x + width, y + height);
        let corners =
            [(x, y), (right, y), (right, top), (x, top), (x, y)].map(|(x, y)| Point::new(x, y));
        Contour {
            layer: "0".into(),
            curves: corners.windows(2).map(|c| Curve::Line { start: c[0], end: c[1] }).collect(),
        }
    }

    fn hole(x: f64, y: f64, r: f64) -> Contour {
        Contour { layer: "0".into(), curves: vec![Curve::circle(Point::new(x, y), r)] }
    }

    fn prepared(contours: Vec<Contour>, features: &Features) -> (Toolpath, Vec<Contour>) {
        let drawing = Drawing { contours };
        (crate::prepare(&drawing, features).unwrap(), drawing.contours)
    }

    /// A 600 × 2000 mm panel with holes, one on the way of the first
    /// boundary: three sections, whose pieces make up the whole outline and
    /// each reach no further than the head, and every hole cut once, whole.
    #[test]
    fn a_long_panel_is_cut_in_three_sections() {
        let mut drawn = vec![rectangle(0., 0., 600., 2000.)];
        drawn.extend((0..10).map(|i| hole(100., 85. + 190. * f64::from(i), 20.)));
        let (toolpath, sheet) = prepared(drawn, &Features::default());
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        assert_eq!(division.boundaries.len(), 2, "{division:?}");
        let (mut holes, mut outline) = (0, 0.);
        for i in 0..3 {
            let part = section(&toolpath, &division, &options, i).unwrap();
            let bounds = part.bounds().unwrap();
            assert!(bounds.height() <= options.reach, "{i}: {}", bounds.height());
            let crosses = part.contours.iter().filter(|c| c.layer == MARK_LAYER).count();
            assert_eq!(crosses, if i < 2 { 4 } else { 0 });
            assert!(part.contours[..crosses].iter().all(|c| c.layer == MARK_LAYER), "first");
            for contour in part.contours.iter().filter(|c| c.layer != MARK_LAYER) {
                if contour.closed {
                    holes += 1;
                    assert_eq!(contour.sources.len(), 1);
                } else {
                    let cut = contour.segments.iter().filter(|s| s.process.lead.is_none());
                    outline += cut.map(|s| s.curve.length()).sum::<f64>();
                    for pair in contour.segments.windows(2) {
                        assert!(pair[0].curve.end().distance(pair[1].curve.start()) < 1e-9);
                    }
                }
            }
        }
        assert_eq!(holes, 10);
        // Two boundaries, crossed on two sides, each end 1 mm over.
        assert!((outline - (5200. + 8.)).abs() < 1e-6, "{outline}");
    }

    #[test]
    fn leads_at_a_boundary_start_and_end_in_the_waste() {
        let outer = rectangle(0., 0., 600., 1600.);
        let window = rectangle(200., 200., 100., 1200.);
        let (toolpath, sheet) = prepared(vec![outer, window], &Features::default());
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        let mut leads = 0;
        for i in 0..2 {
            for contour in section(&toolpath, &division, &options, i).unwrap().contours {
                for s in contour.segments.iter().filter(|s| s.process.lead.is_some()) {
                    let tip = match s.process.lead {
                        Some(LeadRole::Entry) => s.curve.start(),
                        _ => s.curve.end(),
                    };
                    let in_outer = tip.x > 0. && tip.x < 600. && tip.y > 0. && tip.y < 1600.;
                    let in_window = tip.x > 200. && tip.x < 300. && tip.y > 200. && tip.y < 1400.;
                    assert!(!in_outer || in_window, "{tip:?} is in the part");
                    leads += 1;
                }
            }
        }
        assert_eq!(leads, 8);
    }

    /// The crosses lie past the boundary in the waste, clear of every path,
    /// and near the boundary, so both sections reach them.
    #[test]
    fn crosses_lie_in_the_waste_far_apart() {
        let (toolpath, sheet) =
            prepared(vec![rectangle(0., 0., 600., 1600.)], &Features::default());
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        let [a, b] = division.marks[0].unwrap();
        let boundary = division.boundaries[0];
        for at in [a, b] {
            assert!(at.x < -8. || at.x > 608., "{at:?}");
            assert!(at.x > -20. + 5. && at.x < 620. - 5., "{at:?} on the sheet");
            assert!(at.y > boundary && at.y < boundary + options.mark_zone);
        }
        assert!(a.distance(b) > 600.);
        assert_eq!(a.y.to_bits(), b.y.to_bits(), "on one line along X");
        // Without sheet beside the part there is no room.
        let tight = Options { edge: 2., ..options };
        assert_eq!(divide(&toolpath, &sheet, &tight, None, None).unwrap().marks, [None]);
    }

    /// The panel is stepped: on the left there is waste only higher up than
    /// on the right. Both crosses go where there is some on either side, and
    /// one put by hand takes the other one along to its height.
    #[test]
    fn both_crosses_lie_on_one_line_along_x() {
        let steps = [
            (0., 0.),
            (600., 0.),
            (600., 1600.),
            (100., 1600.),
            (100., 830.),
            (0., 830.),
            (0., 0.),
        ]
        .map(|(x, y)| Point::new(x, y));
        let outline = Contour {
            layer: "0".into(),
            curves: steps.windows(2).map(|c| Curve::Line { start: c[0], end: c[1] }).collect(),
        };
        // Only the panel's own width is sheet, but for a strip on the right.
        let stock = Bounds { min: Point::new(0., 0.), max: Point::new(640., 1600.) };
        let options = Options { sheet: Some(stock), ..options() };
        let (toolpath, sheet) = prepared(vec![outline], &Features::default());
        let division = divide(&toolpath, &sheet, &options, Some(&[800.]), None).unwrap();
        let [a, b] = division.marks[0].unwrap();
        assert!(a.x < 100. && a.y > 830. && b.x > 600., "{a:?} {b:?}");
        assert_eq!(a.y.to_bits(), b.y.to_bits());
        let level = |at, other| level_with(&toolpath, &sheet, division.bounds, &options, at, other);
        assert_eq!(level(Point::new(620., 850.), a), Point::new(a.x, 850.));
        // At 810 mm the left side is all panel: nowhere to go but where it was.
        assert_eq!(level(Point::new(620., 810.), a), Point::new(a.x, 810.));
        assert_eq!(level(Point::new(40., 852.), Point::new(300., 840.)), Point::new(609., 852.));
    }

    /// A section as long as it can be: the crosses lie right past the
    /// boundary, and with the pieces run over at its beginning the head still
    /// reaches all of it. Any longer there is no room for them.
    #[test]
    fn the_head_reaches_the_crosses_past_a_long_section() {
        let (toolpath, sheet) =
            prepared(vec![rectangle(0., 0., 600., 2400.)], &Features::default());
        let options = options();
        let longest = options.longest();
        assert!((longest - (940. - 4. - 13.)).abs() < 1e-9, "{longest}");
        let from = 700.;
        let divided = |length: f64| {
            let at = [from, from + length];
            divide(&toolpath, &sheet, &options, Some(&at), None).unwrap()
        };
        let division = divided(longest);
        assert!(division.marks[1].is_some());
        let mut extent = section(&toolpath, &division, &options, 1).unwrap().bounds().unwrap();
        division.marks[0].unwrap().iter().for_each(|m| extent.include(*m));
        assert!(extent.height() <= options.reach, "{}", extent.height());
        assert_eq!(divided(longest + 1.).marks[1], None);
        let height = division.marks[1].unwrap()[0].y;
        let reaches = |y| options.reaches(&division.boundaries, division.bounds, 1, y);
        assert!(reaches(height) && !reaches(height + 1.));
    }

    /// Two tall contours over the two ends of a middle section would each fit
    /// into it, but not both: it cuts the one it reaches with the other.
    #[test]
    fn a_section_is_never_longer_than_the_head_reaches() {
        let drawn = vec![
            rectangle(0., 0., 600., 2300.),
            // Too high for the first section, so whole in the second.
            rectangle(100., 640., 40., 320.),
            // In the second as well by itself, but not with the one before.
            rectangle(200., 1400., 40., 330.),
            hole(450., 790., 30.),
            hole(450., 1500., 30.),
        ];
        let (toolpath, sheet) = prepared(drawn, &Features::default());
        let options = options();
        let division = divide(&toolpath, &sheet, &options, Some(&[800., 1500.]), None).unwrap();
        let mut whole = [0; 3];
        for (i, whole) in whole.iter_mut().enumerate() {
            let part = section(&toolpath, &division, &options, i).unwrap();
            let mut extent = part.bounds().unwrap();
            if let Some(Some(marks)) = i.checked_sub(1).map(|b| division.marks[b]) {
                for mark in marks {
                    extent.include(mark);
                }
            }
            assert!(extent.height() <= options.reach, "{i}: {}", extent.height());
            assert!(extent.min.y >= division.starts[i] - 1e-9, "{i}: {division:?}");
            *whole = part.contours.iter().filter(|c| c.closed).count();
        }
        assert_eq!(whole, [1, 2, 1], "each once, whole");
    }

    /// The short leads at a boundary become shorter in a narrow slot, and are
    /// left out where they would cut into the next part.
    #[test]
    fn leads_at_a_boundary_keep_clear_of_other_cuts() {
        let drawn = vec![
            rectangle(0., 0., 300., 1600.),
            // A slot 3 mm wide, and a part 1 mm beside the first one.
            rectangle(100., 200., 3., 1200.),
            rectangle(301., 0., 200., 1600.),
        ];
        let (toolpath, sheet) = prepared(drawn, &Features::default());
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        let mut found: Vec<(bool, f64)> = Vec::new();
        for i in 0..2 {
            for contour in section(&toolpath, &division, &options, i).unwrap().contours {
                for s in contour.segments.iter().filter(|s| s.process.lead.is_some()) {
                    let (a, b) = (s.curve.start(), s.curve.end());
                    let slot = a.x > 99. && a.x < 104.;
                    assert!(!slot || (a.x.min(b.x) >= 100. && a.x.max(b.x) <= 103.), "{a:?} {b:?}");
                    assert!(slot || a.x.max(b.x) <= 0. || a.x.min(b.x) >= 501., "{a:?} {b:?}");
                    found.push((slot, s.curve.length()));
                }
            }
        }
        let lengths = |slot: bool| found.iter().filter(move |f| f.0 == slot).map(|f| f.1);
        assert_eq!(lengths(true).count(), 4);
        assert!(lengths(true).all(|l| (l - 2.1).abs() < 1e-9), "{found:?}");
        // On the outside of both parts, none in the 1 mm between them.
        assert_eq!(lengths(false).count(), 4);
        assert!(lengths(false).all(|l| (l - 3.).abs() < 1e-9), "{found:?}");
    }

    /// A boundary avoids a hole and a slanted edge when a clean place is near.
    #[test]
    fn a_boundary_goes_where_straight_edges_cross_it() {
        let holes = [hole(300., 840., 30.), hole(300., 760., 25.)];
        let mut drawn = vec![rectangle(0., 0., 600., 1500.)];
        drawn.extend(holes);
        let (toolpath, sheet) = prepared(drawn, &Features::default());
        let options = options();
        let at = divide(&toolpath, &sheet, &options, None, None).unwrap().boundaries[0];
        let through = |low: f64, high: f64| at > low && at < high;
        assert!(!through(810., 870.) && !through(735., 785.), "{at}");
        assert!([735., 785., 810., 870.].iter().all(|y: &f64| (y - at).abs() >= 5.), "{at}");
        assert!(at <= 850. && 1500. - at <= 850.);
    }

    #[test]
    fn a_drawing_that_fits_stays_one_section() {
        let (toolpath, sheet) = prepared(vec![rectangle(0., 0., 600., 800.)], &Features::default());
        let division = divide(&toolpath, &sheet, &options(), None, None).unwrap();
        assert!(division.boundaries.is_empty());
        let same = section(&toolpath, &division, &options(), 0).unwrap();
        assert_eq!(same, toolpath);
    }

    /// Kerf, leads and an overcut on the whole contour do not disturb the
    /// pieces: no old lead is left and the pieces close the path.
    #[test]
    fn leads_and_overcut_of_the_whole_contour_are_left_out() {
        use openlaser_core::features::{Lead, LeadShape, Leads, Seam};
        use openlaser_core::units::{Degrees, Millimeters};
        let lead = Lead {
            shape: LeadShape::Line,
            length: Millimeters(5.),
            radius: Millimeters(0.),
            angle: Degrees(90.),
        };
        let features = Features {
            leads: Some(Leads { entry: Some(lead), exit: Some(lead), ..Leads::default() }),
            seam: Seam::Overcut(Millimeters(2.)),
            ..Features::default()
        };
        let (toolpath, sheet) = prepared(vec![rectangle(0., 0., 600., 1600.)], &features);
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        let mut cut = 0.;
        for i in 0..2 {
            let part = section(&toolpath, &division, &options, i).unwrap();
            let pieces: Vec<_> = part.contours.iter().filter(|c| c.layer != MARK_LAYER).collect();
            assert_eq!(pieces.len(), 1);
            let leads = pieces[0].segments.iter().filter(|s| s.process.lead.is_some()).count();
            assert_eq!(leads, 2);
            cut += pieces[0]
                .segments
                .iter()
                .filter(|s| s.process.lead.is_none())
                .map(|s| s.curve.length())
                .sum::<f64>();
        }
        assert!((cut - (4400. + 4.)).abs() < 1e-6, "{cut}");
    }

    /// An engraved area and flying cuts longer than the travel are shared
    /// out by their lines: each runs in one section and none is lost.
    #[test]
    fn engraved_areas_and_flying_cuts_are_shared_out_by_their_lines() {
        use openlaser_core::features::{Fill, FlyCut, Layer, LayerMode, Machining};
        let area = Contour { layer: "Gravur".into(), ..rectangle(480., 50., 80., 1500.) };
        let mut drawn = vec![rectangle(0., 0., 600., 1600.), area];
        for (row, column) in (0..24).flat_map(|row| (0..5).map(move |column| (row, column))) {
            let (x, y) = (40. + 60. * f64::from(column), 60. + 62. * f64::from(row));
            drawn.push(if column < 3 {
                rectangle(x, y, 40., 40.)
            } else {
                hole(x + 20., y + 20., 15.)
            });
        }
        let fly = FlyCut {
            contours: (2..drawn.len()).collect(),
            run_up: 3.,
            overcut: 0.,
            tolerance: 0.01,
            one_way: false,
            from_far_side: false,
            directions_reversed: false,
            circles: true,
            outlines: false,
            overlap: 0.3,
        };
        let fill = Fill { spacing: 2., image: None, ..Fill::for_image() };
        let engraved = Layer {
            name: "Gravur".into(),
            mode: LayerMode::Mark,
            color: None,
            machining: Some(Machining { fill: Some(fill), ..Machining::default() }),
        };
        let features = Features { fly: Some(fly), layers: vec![engraved], ..Features::default() };
        let (toolpath, sheet) = prepared(drawn, &features);
        assert!(toolpath.contours.iter().filter(|c| is_fill(c)).count() > 1);
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        // What the laser marks of the flying cuts and the area.
        let marked = |path: &Toolpath| -> (usize, f64) {
            let flying = path.contours.iter().filter(|c| is_fill(c));
            let on = flying.flat_map(|c| &c.segments).filter(|s| !s.process.run_up);
            on.fold((0, 0.), |(count, sum), s| (count + 1, sum + s.curve.length()))
        };
        let whole = marked(&toolpath);
        let mut found = (0, 0.);
        for i in 0..=division.boundaries.len() {
            let part = section(&toolpath, &division, &options, i).unwrap();
            assert!(part.bounds().unwrap().height() <= options.reach);
            for contour in part.contours.iter().filter(|c| is_fill(c)) {
                for pair in contour.segments.windows(2) {
                    assert!(pair[0].curve.end().distance(pair[1].curve.start()) < 1e-6);
                }
            }
            let (count, length) = marked(&part);
            assert!(count > 100, "{i}: {count}");
            found = (found.0 + count, found.1 + length);
        }
        assert_eq!(found.0, whole.0);
        assert!((found.1 - whole.1).abs() < 1e-6, "{found:?} {whole:?}");
        // At a height where cuts run across, nothing is divided in flight.
        let through = divide(&toolpath, &sheet, &options, Some(&[700.]), None).unwrap();
        assert!(section(&toolpath, &through, &options, 0).is_err());
    }

    /// A contour left open by a gap at its seam still begins and ends there
    /// with its own leads, and is led in and out at the boundary.
    #[test]
    fn a_contour_with_a_gap_keeps_its_leads() {
        use openlaser_core::features::{Lead, LeadShape, Leads, Seam};
        use openlaser_core::units::{Degrees, Millimeters};
        let lead = |length| Lead {
            shape: LeadShape::Line,
            length: Millimeters(length),
            radius: Millimeters(0.),
            angle: Degrees(90.),
        };
        let leads = Leads { entry: Some(lead(5.)), exit: Some(lead(4.)), ..Leads::default() };
        let features = Features {
            leads: Some(leads),
            seam: Seam::Gap(Millimeters(2.)),
            ..Features::default()
        };
        let (toolpath, sheet) = prepared(vec![rectangle(0., 0., 600., 1600.)], &features);
        let options = options();
        let division = divide(&toolpath, &sheet, &options, None, None).unwrap();
        let (mut cut, mut leads) = (0., Vec::new());
        for i in 0..2 {
            let part = section(&toolpath, &division, &options, i).unwrap();
            for piece in part.contours.iter().filter(|c| c.layer != MARK_LAYER) {
                for pair in piece.segments.windows(2) {
                    assert!(pair[0].curve.end().distance(pair[1].curve.start()) < 1e-9);
                }
                for s in &piece.segments {
                    match s.process.lead {
                        Some(role) => leads.push((role == LeadRole::Entry, s.curve.length())),
                        None => cut += s.curve.length(),
                    }
                }
            }
        }
        assert!((cut - (4400. - 2. + 4.)).abs() < 1e-6, "{cut}");
        let lengths = |entry: bool| {
            let mut found: Vec<f64> =
                leads.iter().filter(|l| l.0 == entry).map(|l| (l.1 * 1e6).round() / 1e6).collect();
            found.sort_by(f64::total_cmp);
            found
        };
        assert_eq!(lengths(true), [3., 3., 5.]);
        assert_eq!(lengths(false), [3., 3., 4.]);
    }

    #[test]
    fn arcs_cross_a_height_where_they_should() {
        let circle = Curve::circle(Point::new(0., 0.), 10.);
        for (curve, count) in [(circle, 2), (circle.reversed(), 2)] {
            let found = crossings(&curve, 5.);
            assert_eq!(found.len(), count);
            assert!(found.iter().all(|t| (curve.point(*t).y - 5.).abs() < 1e-9));
        }
        assert!(crossings(&circle, 11.).is_empty());
    }

    #[test]
    fn wrong_boundaries_are_refused() {
        let (toolpath, sheet) =
            prepared(vec![rectangle(0., 0., 600., 2000.)], &Features::default());
        for given in [vec![900., 800.], vec![500.], vec![f64::NAN]] {
            assert!(
                divide(&toolpath, &sheet, &options(), Some(&given), None).is_err(),
                "{given:?}"
            );
        }
        assert!(divide(&toolpath, &sheet, &options(), Some(&[700., 1400.]), None).is_ok());
        // Wider than the machine: it has to be turned first.
        let (wide, sheet) = prepared(vec![rectangle(0., 0., 2000., 600.)], &Features::default());
        let refused = divide(&wide, &sheet, &options(), None, None).unwrap_err().to_string();
        assert!(refused.contains("turn it by 90°"), "{refused}");
    }

    /// Cutting only a selection again leaves the boundaries where they are,
    /// and the sections without any of it empty.
    #[test]
    fn a_selection_keeps_the_boundaries() {
        let (toolpath, sheet) = prepared(
            vec![rectangle(0., 0., 600., 2000.), hole(100., 100., 20.)],
            &Features { only_contours: Some(vec![1]), ..Features::default() },
        );
        let options = options();
        let given = [700., 1400.];
        let division = divide(&toolpath, &sheet, &options, Some(&given), None).unwrap();
        assert_eq!(division.boundaries, given);
        let cuts = |i| {
            let part = section(&toolpath, &division, &options, i).unwrap();
            part.contours.iter().filter(|c| c.layer != MARK_LAYER).count()
        };
        assert_eq!([cuts(0), cuts(1), cuts(2)], [1, 0, 0]);
    }
}
