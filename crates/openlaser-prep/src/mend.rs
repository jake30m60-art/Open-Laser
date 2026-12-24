// SPDX-License-Identifier: GPL-3.0-or-later

//! The repair of a whole drawing in one go: what was drawn twice goes, ends
//! that nearly meet are joined, contours that cross themselves are split, and
//! outlines that step along every edge become the lines and arcs they were
//! meant to be. It works on the contours of a part as well as on the single
//! curves of a sketch, and says which of them go and what takes their place,
//! so that everything else about the drawing stays as it is.

use crate::{MAX_CURVES, Result, feature, heal, smooth};
use openlaser_core::geometry::{Contour, Curve, Drawing, Point};
use openlaser_core::repair::{Repair, chain, without_duplicates};
use std::collections::{HashMap, HashSet};

/// What is repaired without asking: gaps and repeats up to this, in
/// millimetres. It is well under a kerf.
const FINE: f64 = 0.05;

/// Curves this near to another all along, in millimetres, were drawn twice.
/// More would take the edge of a needle for a repeat of its other edge.
const TWICE: f64 = 0.002;

/// The widest gap closed, in millimetres.
pub const WIDEST: f64 = 2.;

/// Curves nearer to each other than this are the same one.
const SAME: f64 = 1e-6;

/// The grid curves are looked up by, in millimetres.
const GRID: f64 = 0.01;

/// How to repair.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// How far smoothing may leave the drawn lines, in millimetres: zero for
    /// none; absent takes what the drawing itself suggests.
    pub smoothing: Option<f64>,
    /// Whether gaps up to [`WIDEST`] are closed too, not only the narrow ones.
    pub wide: bool,
    /// Contours given that are one exact curve, such as a spline, only written
    /// as short lines, by index. They are not smoothed, and stay as they are
    /// where only the end of one would move by a hair.
    pub exact: Vec<usize>,
}

/// A repaired drawing and what was done.
#[derive(Clone, Debug, PartialEq)]
pub struct Mended {
    /// The repaired drawing.
    pub drawing: Drawing,
    /// The contours of the drawing given that are no longer in it, by index.
    pub removed: Vec<usize>,
    /// What takes their place.
    pub added: Vec<Contour>,
    /// The smoothing used, and the one the drawing suggests, in millimetres.
    pub smoothing: f64,
    /// The smoothing the drawing suggests, in millimetres.
    pub suggested: f64,
    /// How many contours were smoothed.
    pub smoothed: usize,
    /// Lines and arcs before.
    pub curves_before: usize,
    /// Gaps closed between ends that nearly met.
    pub gaps: Vec<Repair>,
    /// Curves and contours dropped because another cuts the same path.
    pub duplicates: Vec<Repair>,
    /// Contours that crossed themselves and were split into simple loops.
    pub split: usize,
    /// Loops dropped for being specks, and how large they were.
    pub specks: Vec<Repair>,
    /// Gaps between open ends that are wider, and stay unless asked for.
    pub wide: Vec<Repair>,
    /// Contours that still cross themselves, or cross or touch another.
    pub unresolved: Vec<usize>,
}

/// Repairs `drawing`.
pub fn mend(drawing: &Drawing, options: &Options) -> Result<Mended> {
    if options.smoothing.is_some_and(|s| !(0. ..=1.).contains(&s)) {
        return Err(feature("repair", "smoothing must be 0 to 1 mm"));
    }
    let curves_before = drawing.contours.iter().map(|c| c.curves.len()).sum();
    if curves_before > MAX_CURVES {
        return Err(feature("repair", format!("the drawing has more than {MAX_CURVES} curves")));
    }
    let (once, mut duplicates) = without_duplicates(runs(&drawing.contours), TWICE);
    let (contours, _) = chain(&once, 0.);
    let healed = heal::heal(&Drawing { contours }, FINE)?;
    let mut gaps = healed.gaps;
    duplicates.extend(healed.duplicates);
    let (joined, mut wide) = chain(&healed.drawing.contours, WIDEST);
    let mut contours = healed.drawing.contours;
    if options.wide {
        contours = joined;
        gaps.append(&mut wide);
    }
    let exact: HashSet<_> = options
        .exact
        .iter()
        .filter_map(|&at| drawing.contours.get(at))
        .flat_map(|contour| &contour.curves)
        .map(|curve| cell(curve, 0, 0))
        .collect();
    let stay: Vec<bool> = contours
        .iter()
        .map(|contour| contour.curves.iter().any(|curve| exact.contains(&cell(curve, 0, 0))))
        .collect();
    let healed_drawing = Drawing { contours };
    let suggested = smooth::strength(&healed_drawing, &stay);
    let smoothing = options.smoothing.unwrap_or(suggested);
    let (result, smoothed) = if smoothing > 0. {
        smooth::smooth(&healed_drawing, smoothing, &stay)
    } else {
        (healed_drawing, 0)
    };
    let (removed, added) = replaced(&drawing.contours, &result.contours, &options.exact);
    Ok(Mended {
        unresolved: heal::faulty(&result),
        drawing: result,
        removed,
        added,
        smoothing,
        suggested,
        smoothed,
        curves_before,
        gaps,
        duplicates,
        split: healed.split,
        specks: healed.specks,
        wide,
    })
}

/// The contours joined as they were drawn: each goes on where the one before
/// it ended, until the way closes. A sketch keeps the lines of an outline one
/// by one but in their order, which still tells two outlines apart that touch.
fn runs(contours: &[Contour]) -> Vec<Contour> {
    let meet = |p: Point, q: Point| p.distance(q) <= SAME;
    let mut out: Vec<Contour> = Vec::with_capacity(contours.len());
    // The ends of the last run while it is open, and whether it is one piece.
    let mut open: Option<(Point, Point, bool)> = None;
    for contour in contours {
        let (Some(start), Some(end)) = (contour.start(), contour.end()) else { continue };
        let last = out.last_mut().filter(|last| last.layer == contour.layer);
        if let (Some((from, to, single)), Some(last), false) = (open, last, meet(start, end)) {
            let turned = single && !meet(to, start) && !meet(to, end);
            let (from, to) = if turned { (to, from) } else { (from, to) };
            if meet(to, start) || meet(to, end) {
                if turned {
                    *last = last.reversed();
                }
                let (piece, to) = if meet(to, start) {
                    (contour.clone(), end)
                } else {
                    (contour.reversed(), start)
                };
                last.curves.extend(piece.curves);
                open = (!meet(from, to)).then_some((from, to, false));
                continue;
            }
        }
        out.push(contour.clone());
        open = (!meet(start, end)).then_some((start, end, true));
    }
    out
}

/// The place of a curve's middle on a grid of a hundredth of a millimetre,
/// so many cells aside.
fn cell(curve: &Curve, right: i32, up: i32) -> (u64, u64) {
    let middle = curve.point(0.5);
    // Adding nothing turns a negative zero into the usual one.
    let on = |at: f64, aside: i32| ((at / GRID).round() + f64::from(aside) + 0.).to_bits();
    (on(middle.x, right), on(middle.y, up))
}

/// Which contours of `before` are not in `after` as they were, whatever they
/// are chained with there, and the curves of `after` that come from none. The
/// ends of an `exact` one may have moved a little.
fn replaced(before: &[Contour], after: &[Contour], exact: &[usize]) -> (Vec<usize>, Vec<Contour>) {
    let mut places: HashMap<(u64, u64), Vec<(usize, usize)>> = HashMap::new();
    for (c, contour) in after.iter().enumerate() {
        for (k, curve) in contour.curves.iter().enumerate() {
            places.entry(cell(curve, 0, 0)).or_default().push((c, k));
        }
    }
    let mut known: Vec<Vec<bool>> = after.iter().map(|c| vec![false; c.curves.len()]).collect();
    let mut removed = Vec::new();
    for (index, contour) in before.iter().enumerate() {
        let mut found = Vec::with_capacity(contour.curves.len());
        let (within, cells) = if exact.contains(&index) { (FINE, 3) } else { (SAME, 1) };
        for curve in &contour.curves {
            let near = (-cells..=cells).flat_map(|dx| (-cells..=cells).map(move |dy| (dx, dy)));
            let same = near
                .filter_map(|(dx, dy)| places.get(&cell(curve, dx, dy)))
                .flatten()
                .filter(|&&(c, k)| !known[c][k] && after[c].layer == contour.layer)
                .map(|&(c, k)| (apart(curve, &after[c].curves[k]), c, k))
                .filter(|&(apart, ..)| apart <= within)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, c, k)) = same else { break };
            known[c][k] = true;
            found.push((c, k));
        }
        if found.len() < contour.curves.len() {
            removed.push(index);
            for (c, k) in found {
                known[c][k] = false;
            }
        }
    }
    let mut added = Vec::new();
    for (contour, known) in after.iter().zip(&known) {
        let count = contour.curves.len();
        // A ring starts behind something known, so no run is torn at its seam.
        let from = known.iter().position(|&k| k).filter(|_| contour.is_closed()).unwrap_or(0);
        let mut run = Vec::new();
        for k in (from..from + count).map(|k| k % count) {
            if !known[k] {
                run.push(contour.curves[k]);
            } else if !run.is_empty() {
                added.push(Contour {
                    layer: contour.layer.clone(),
                    curves: std::mem::take(&mut run),
                });
            }
        }
        if !run.is_empty() {
            added.push(Contour { layer: contour.layer.clone(), curves: run });
        }
    }
    (removed, added)
}

/// How far apart two curves lie at most, whichever way they run: at their
/// ends and in the middle. A line and an arc are never the same.
fn apart(a: &Curve, b: &Curve) -> f64 {
    let kind = matches!(
        (a, b),
        (Curve::Line { .. }, Curve::Line { .. }) | (Curve::Arc { .. }, Curve::Arc { .. })
    );
    if !kind {
        return f64::INFINITY;
    }
    let along = a.start().distance(b.start()).max(a.end().distance(b.end()));
    let against = a.start().distance(b.end()).max(a.end().distance(b.start()));
    along.min(against).max(a.point(0.5).distance(b.point(0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn line(from: (f64, f64), to: (f64, f64)) -> Contour {
        let curve = Curve::Line { start: at(from.0, from.1), end: at(to.0, to.1) };
        Contour { layer: "0".into(), curves: vec![curve] }
    }

    fn mended(contours: Vec<Contour>, options: &Options) -> Mended {
        mend(&Drawing { contours }, options).unwrap()
    }

    /// The four sides of a square as a sketch keeps them.
    fn square(x: f64, size: f64) -> Vec<Contour> {
        let corners = [(x, 0.), (x + size, 0.), (x + size, size), (x, size), (x, 0.)];
        corners.windows(2).map(|c| line(c[0], c[1])).collect()
    }

    #[test]
    fn only_what_is_repaired_is_replaced() {
        let mut lines = square(0., 10.);
        // The last side ends short, and the second is drawn twice.
        lines[3] = line((0., 10.), (0., 0.03));
        lines.push(line((10., 0.), (10., 10.)));
        lines.extend(square(20., 5.));
        let circle = Contour { layer: "0".into(), curves: vec![Curve::circle(at(40., 0.), 3.)] };
        lines.push(circle);
        let result = mended(lines, &Options::default());
        assert_eq!((result.gaps.len(), result.duplicates.len()), (1, 1));
        assert_eq!(result.drawing.contours.len(), 3);
        assert!(result.drawing.contours.iter().all(Contour::is_closed));
        assert!(result.unresolved.is_empty() && result.wide.is_empty());
        // The repeat goes, and one side is drawn anew to meet the other.
        assert_eq!(result.removed.len(), 2, "{:?}", result.removed);
        assert!(result.removed.contains(&4));
        assert_eq!(result.added.iter().map(|c| c.curves.len()).sum::<usize>(), 1);
    }

    #[test]
    fn a_sound_drawing_stays_as_it_is() {
        let result = mended(square(0., 10.), &Options::default());
        assert!(result.removed.is_empty() && result.added.is_empty());
        assert_eq!(result.smoothed, 0);
        assert!(result.drawing.contours[0].is_closed());
    }

    #[test]
    fn a_wide_gap_is_shown_and_closed_only_when_asked_for() {
        // Two sides miss their corner by most of a millimetre, one overshoots.
        let mut lines = square(0., 20.);
        lines[0] = line((0., 0.), (19.4, 0.));
        lines[1] = line((20., 0.5), (20., 20.7));
        let shown = mended(lines.clone(), &Options::default());
        assert_eq!((shown.gaps.len(), shown.wide.len()), (0, 2));
        assert!(!shown.drawing.contours.iter().any(Contour::is_closed));
        let closed = mended(lines, &Options { wide: true, ..Options::default() });
        assert_eq!((closed.gaps.len(), closed.wide.len()), (2, 0));
        let [contour] = &closed.drawing.contours[..] else { panic!("{:?}", closed.drawing) };
        assert!(contour.is_closed() && contour.curves.len() == 4);
        // Both sides run on to the corner they were drawn for.
        assert!((contour.signed_area().abs() - 400.).abs() < 1e-6);
        assert!(contour.curves.iter().any(|c| c.end().distance(at(20., 0.)) < 1e-9));
    }

    #[test]
    fn outlines_that_share_an_edge_stay_closed() {
        let mut lines = square(0., 10.);
        lines.extend(square(10., 10.));
        let result = mended(lines, &Options::default());
        assert_eq!(result.drawing.contours.len(), 2);
        assert!(result.drawing.contours.iter().all(Contour::is_closed));
        assert!(result.removed.is_empty() && result.added.is_empty());
    }

    #[test]
    fn an_outline_drawn_over_goes_whichever_way_its_lines_run() {
        let mut lines = square(0., 10.);
        lines.extend(square(0., 10.).iter().map(Contour::reversed).rev());
        let result = mended(lines, &Options::default());
        assert_eq!(result.drawing.contours.len(), 1);
        assert!(result.drawing.contours[0].is_closed());
        assert_eq!((result.removed.len(), result.added.len()), (4, 0));
        let path = [line((0., 0.), (9., 0.)), line((9., 0.), (9., 9.))];
        let result = mended([path.clone(), path].concat(), &Options::default());
        assert_eq!((result.drawing.contours.len(), result.removed.len()), (1, 2));
        assert!(!result.drawing.contours[0].is_closed());
    }

    #[test]
    fn a_stepped_outline_is_smoothed_unless_switched_off() {
        let points: Vec<Point> = (0..=160)
            .map(|i| {
                let radius = if i % 2 == 1 { 20.1 } else { 20. };
                Point::direction(std::f64::consts::TAU * f64::from(i % 160) / 160.) * radius
            })
            .collect();
        let ring: Vec<Contour> =
            points.windows(2).map(|p| line((p[0].x, p[0].y), (p[1].x, p[1].y))).collect();
        let lines = [square(50., 10.), ring].concat();
        let result = mended(lines.clone(), &Options::default());
        assert_eq!((result.smoothed, result.curves_before), (1, 164));
        assert_eq!(result.removed, (4..164).collect::<Vec<_>>());
        assert_eq!(result.added.len(), 1);
        assert!(result.suggested > 0.1 && (result.smoothing - result.suggested).abs() < 1e-12);
        let off = mended(lines.clone(), &Options { smoothing: Some(0.), ..Options::default() });
        assert!(off.removed.is_empty() && off.smoothed == 0 && off.suggested > 0.1);
        let far = Options { smoothing: Some(3.), ..Options::default() };
        assert!(mend(&Drawing { contours: lines }, &far).is_err());
    }

    #[test]
    fn an_exact_curve_written_as_lines_stays_that_curve() {
        // Half an ellipse in short lines, closed by a line that misses its
        // end by a hair, beside a circle drawn as a polygon.
        let around = |x: f64, high: f64, steps: i32, count: i32| -> Vec<Curve> {
            let on = |i: i32| {
                let turn = std::f64::consts::TAU * f64::from(i) / f64::from(steps);
                at(x + 30. * turn.cos(), high * turn.sin())
            };
            (0..count).map(|i| Curve::Line { start: on(i), end: on(i + 1) }).collect()
        };
        let ellipse = Contour { layer: "0".into(), curves: around(0., 15., 96, 48) };
        let polygon = Contour { layer: "0".into(), curves: around(80., 30., 60, 60) };
        let lines = vec![ellipse, line((-30.02, 0.), (30.02, 0.)), polygon];
        let options = Options { exact: vec![0], ..Options::default() };
        let result = mended(lines.clone(), &options);
        assert!(result.drawing.contours.iter().all(Contour::is_closed));
        assert_eq!((result.gaps.len(), result.smoothed), (2, 1));
        assert_eq!(result.removed, [1, 2], "the ellipse stays");
        assert_eq!(result.added.iter().map(|c| c.curves.len()).collect::<Vec<_>>(), [1, 1]);
        // Not known to be exact, it is lines like any others.
        let result = mended(lines, &Options::default());
        assert_eq!((result.smoothed, result.removed.len()), (2, 3));
    }
}
