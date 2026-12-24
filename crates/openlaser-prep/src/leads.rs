// SPDX-License-Identifier: GPL-3.0-or-later

//! Entry and exit leads: the approach before the contour and the departure
//! after it, on the waste side, so the pierce and the finish stay off the
//! part's edge.

use crate::{Result, feature};
use openlaser_core::features::{Lead, LeadShape, Leads, Side};
use openlaser_core::geometry::{Curve, Point};
use openlaser_core::toolpath::{LeadRole, PreparedSegment, SegmentProcess};
use openlaser_core::units::Millimeters;
use std::f64::consts::FRAC_PI_2;

pub(crate) fn check(leads: &Leads) -> Result<()> {
    let roles = [("entry lead", leads.entry), ("exit lead", leads.exit)];
    let edited = leads.overrides.iter().flat_map(|edited| {
        [("edited entry lead", edited.entry), ("edited exit lead", edited.exit)]
    });
    for (name, lead) in roles.into_iter().chain(edited) {
        let Some(lead) = lead else { continue };
        check_lead(name, lead)?;
    }
    for edited in &leads.overrides {
        crate::joints::spots_ok("leads", std::slice::from_ref(&edited.location))?;
        if edited.entry.is_none() && edited.exit.is_none() {
            return Err(feature("leads", "an override must edit an entry or exit"));
        }
    }
    Ok(())
}

fn check_lead(name: &'static str, lead: Lead) -> Result<()> {
    let positive = |value: f64| value.is_finite() && value > 0.;
    let angle = lead.angle.0;
    if !angle.is_finite() {
        return Err(feature(name, "the angle must be a number"));
    }
    if matches!(lead.shape, LeadShape::Line | LeadShape::LineArc) && !positive(lead.length.0) {
        return Err(feature(name, "the length must be positive"));
    }
    if matches!(lead.shape, LeadShape::Arc | LeadShape::LineArc)
        && (!positive(lead.radius.0) || angle <= 0. || angle >= 360.)
    {
        return Err(feature(
            name,
            "an arc needs a positive radius and an angle between 0 and 360 degrees",
        ));
    }
    Ok(())
}

/// The contour with its leads attached and tagged. `whole` is the contour
/// before its seam was treated: a gap or an overcut ends the cut somewhere
/// else, but leaves the corners and the waste where they are.
/// `counterclockwise` is the winding of the contour as it runs; with it and
/// the side, the leads know which way is into the waste.
pub(crate) fn attached(
    segments: Vec<PreparedSegment>,
    whole: &[Curve],
    leads: Option<&Leads>,
    closed: bool,
    hole: bool,
    counterclockwise: bool,
) -> Vec<PreparedSegment> {
    let Some(leads) = leads else { return segments };
    if (leads.closed_only && !closed) || segments.is_empty() || whole.is_empty() {
        return segments;
    }
    let inside = match leads.side {
        Side::Inside => true,
        Side::Outside => false,
        Side::Auto => hole,
    };
    // Counterclockwise, the inside is to the left of travel.
    let side = if counterclockwise == inside { 1. } else { -1. };
    let first = segments[0].curve;
    let last = segments[segments.len() - 1].curve;
    // A lead longer than a hole or a notch allows would cut into the part on
    // the far side: shrink it until it fits.
    let clearance = leads.clearance.map_or(LEAD_CLEARANCE_MM, |c| c.0.max(0.));
    let waste = closed.then(|| Waste { polygon: outline(whole), inside, clearance });
    // A closed contour starting in a corner: a straight lead comes in along
    // the bisector of the corner on the waste side, so it lies in a hole and
    // outside an outline whichever way the corner turns.
    let turn = if closed {
        corner(whole[whole.len() - 1].tangent(1.), whole[0].tangent(0.), side)
    } else {
        None
    };
    let placed = |lead: Lead, anchor: Point, tangent: Point, entry: bool| {
        // Only what meets the contour in that corner takes its bisector: a
        // gap or an overcut ends beside it.
        let bisector = turn.filter(|_| anchor.distance(whole[0].start()) < AT_THE_START_MM);
        let straight = |b: Point, length: f64| {
            let far = anchor + b * length;
            let (start, end) = if entry { (far, anchor) } else { (anchor, far) };
            vec![Curve::Line { start, end }]
        };
        let asked = |k: f64| match bisector {
            Some(b) if lead.shape == LeadShape::Line => straight(b, lead.length.0 * k),
            _ => shape(scaled(lead, k), anchor, tangent, side, entry),
        };
        let Some(waste) = &waste else { return asked(1.) };
        let away = match bisector {
            Some(b) if lead.shape == LeadShape::Line => b,
            _ => tangent.rotated(FRAC_PI_2) * (1. / tangent.norm().max(f64::MIN_POSITIVE)),
        };
        let place = Place { anchor, away, entry };
        let scale = waste.fit(place, asked);
        let mut curves = asked(scale);
        // An arc runs in alongside the edge, which a narrow corner has no
        // room for: there a straight lead comes in between the edges.
        if let Some(b) = bisector.filter(|_| lead.shape != LeadShape::Line && scale < 0.5) {
            let reach = if lead.shape == LeadShape::Arc { lead.radius.0 } else { lead.length.0 };
            let between = |k: f64| straight(b, reach * k);
            let other = between(waste.fit(Place { away: b, ..place }, between));
            if waste.pierce(place, &other) > waste.pierce(place, &curves) {
                curves = other;
            }
        }
        let length: f64 = curves.iter().map(Curve::length).sum();
        if length < SHORTEST_LEAD_MM { Vec::new() } else { curves }
    };
    let entry = leads
        .entry
        .map_or_else(Vec::new, |lead| placed(lead, first.start(), first.tangent(0.), true));
    let exit =
        leads.exit.map_or_else(Vec::new, |lead| placed(lead, last.end(), last.tangent(1.), false));
    let tag = |role| SegmentProcess { lead: Some(role), ..SegmentProcess::default() };
    let mut all: Vec<_> =
        entry.into_iter().map(|curve| PreparedSegment::new(curve, tag(LeadRole::Entry))).collect();
    all.extend(segments);
    all.extend(exit.into_iter().map(|curve| PreparedSegment::new(curve, tag(LeadRole::Exit))));
    all
}

/// How near its start a cut must end to end in the same corner.
const AT_THE_START_MM: f64 = 0.01;

/// The closed contour as a polygon, a few points per curve.
fn outline(curves: &[Curve]) -> Vec<Point> {
    curves
        .iter()
        .flat_map(|curve| {
            // About every half millimetre, so an arc stays within a few
            // microns of its chords.
            let steps = if matches!(curve, Curve::Line { .. }) {
                1
            } else {
                (16..512u32).find(|n| f64::from(*n) * 0.5 >= curve.length()).unwrap_or(512)
            };
            (0..steps).map(move |i| curve.point(f64::from(i) / f64::from(steps)))
        })
        .collect()
}

fn inside_polygon(polygon: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

fn distance_to_polygon(polygon: &[Point], p: Point) -> f64 {
    let mut best = f64::INFINITY;
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let ab = b - *a;
        let t = if ab.dot(ab) > 0. { ((p - *a).dot(ab) / ab.dot(ab)).clamp(0., 1.) } else { 0. };
        best = best.min((p - (*a + ab * t)).norm());
    }
    best
}

/// How far a lead's free end stays off a hole's contour unless the job says.
const LEAD_CLEARANCE_MM: f64 = 0.5;

/// A lead shorter than this pierces on the edge as if it were not there, and
/// its arcs are too small to run.
const SHORTEST_LEAD_MM: f64 = 0.05;

fn scaled(lead: Lead, k: f64) -> Lead {
    Lead { length: Millimeters(lead.length.0 * k), radius: Millimeters(lead.radius.0 * k), ..lead }
}

/// Where one lead meets its contour.
#[derive(Clone, Copy)]
struct Place {
    anchor: Point,
    /// The direction straight off the edge there.
    away: Point,
    entry: bool,
}

impl Place {
    /// The end of the lead away from the contour.
    fn free_end(self, lead: &[Curve]) -> Point {
        let end =
            if self.entry { lead.first().map(Curve::start) } else { lead.last().map(Curve::end) };
        end.unwrap_or(self.anchor)
    }
}

/// Where the leads of a closed contour may run.
struct Waste {
    polygon: Vec<Point>,
    /// Whether the waste is inside the contour rather than around it.
    inside: bool,
    /// How far a lead's free end stays off the contour.
    clearance: f64,
}

impl Waste {
    /// How far off the contour a lead pierces, or stops.
    fn pierce(&self, place: Place, lead: &[Curve]) -> f64 {
        distance_to_polygon(&self.polygon, place.free_end(lead))
    }

    /// Whether every point of a lead lies in the waste.
    fn holds(&self, lead: &[Curve]) -> bool {
        lead.iter()
            .flat_map(|c| {
                (1..8).map(move |i| c.point(f64::from(i) / 8.)).chain([c.start(), c.end()])
            })
            .all(|p| {
                inside_polygon(&self.polygon, p) == self.inside
                    || distance_to_polygon(&self.polygon, p) < 0.02
            })
    }

    /// Whether the free end keeps the clearance from the contour, or as much
    /// as the lead holds off a straight edge where it is shorter: an arc
    /// lead runs alongside the contour on purpose.
    fn clear(&self, place: Place, lead: &[Curve]) -> bool {
        let off_edge = (place.free_end(lead) - place.anchor).dot(place.away).abs();
        self.pierce(place, lead) >= self.clearance.min(off_edge * 0.5)
    }

    /// The largest scale up to one at which the `lead` lies in the waste
    /// with its free end clear of the contour. Where no size is clear, as in
    /// a sharp corner, the one whose free end keeps farthest off it.
    fn fit(&self, place: Place, lead: impl Fn(f64) -> Vec<Curve>) -> f64 {
        const STEPS: u32 = 20;
        let step = |i: u32| f64::from(i) / f64::from(STEPS);
        let fits = |k: f64| {
            let curves = lead(k);
            self.clear(place, &curves) && self.holds(&curves)
        };
        if self.polygon.len() < 3 || fits(1.) {
            return 1.;
        }
        // Next to the tip of a corner there is less room than farther in, so
        // the sizes are tried from the largest down.
        let (mut lo, mut hi) = (1..STEPS)
            .rev()
            .find(|&i| fits(step(i)))
            .map_or((0., step(1)), |i| (step(i), step(i + 1)));
        for _ in 0..16 {
            let mid = f64::midpoint(lo, hi);
            if fits(mid) { lo = mid } else { hi = mid }
        }
        if lo >= step(1) {
            return lo;
        }
        (1..=STEPS)
            .map(|i| (step(i), lead(step(i))))
            .filter(|(_, curves)| self.holds(curves))
            .map(|(k, curves)| (k, self.pierce(place, &curves)))
            .fold(
                (lo, self.pierce(place, &lead(lo))),
                |best, next| {
                    if next.1 > best.1 { next } else { best }
                },
            )
            .0
    }
}

/// The unit bisector into the waste of a corner where travel turns from
/// `incoming` to `outgoing`; none where the contour runs on smoothly.
fn corner(incoming: Point, outgoing: Point, side: f64) -> Option<Point> {
    let (a, b) = (incoming.norm(), outgoing.norm());
    if a < 1e-12 || b < 1e-12 {
        return None;
    }
    let (incoming, outgoing) = (incoming * (1. / a), outgoing * (1. / b));
    // Below about two degrees the contour runs on smoothly.
    if incoming.cross(outgoing).abs() < 0.035 && incoming.dot(outgoing) > 0. {
        return None;
    }
    let waste = incoming.rotated(side * FRAC_PI_2) + outgoing.rotated(side * FRAC_PI_2);
    let length = waste.norm();
    (length > 1e-6).then(|| waste * (1. / length))
}

/// The curves of one lead at `anchor`, where the contour's tangent is
/// `tangent`; `side` is +1 when the waste is to the left of travel.
fn shape(lead: Lead, anchor: Point, tangent: Point, side: f64, entry: bool) -> Vec<Curve> {
    let angle = lead.angle.0.to_radians();
    let length = lead.length.0;
    let line = |at: Point, direction: Point| {
        if entry {
            Curve::Line { start: at - direction * length, end: at }
        } else {
            Curve::Line { start: at, end: at + direction * length }
        }
    };
    if lead.shape == LeadShape::Line {
        let turn = if entry { -side * angle } else { side * angle };
        return vec![line(anchor, tangent.rotated(turn))];
    }
    let radius = lead.radius.0;
    let center = anchor + tangent.rotated(side * FRAC_PI_2) * radius;
    let at = (anchor - center).angle();
    let sweep = side * angle;
    let arc =
        Curve::Arc { center, radius, start_angle: if entry { at - sweep } else { at }, sweep };
    if lead.shape == LeadShape::Arc {
        return vec![arc];
    }
    let (join, direction) =
        if entry { (arc.start(), arc.tangent(0.)) } else { (arc.end(), arc.tangent(1.)) };
    let straight = line(join, direction);
    if entry { vec![straight, arc] } else { vec![arc, straight] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attached(
        curves: Vec<Curve>,
        processes: Vec<SegmentProcess>,
        leads: Option<&Leads>,
        closed: bool,
        hole: bool,
        counterclockwise: bool,
    ) -> (Vec<Curve>, Vec<SegmentProcess>) {
        let whole = curves.clone();
        let segments =
            curves.into_iter().zip(processes).map(|(c, p)| PreparedSegment::new(c, p)).collect();
        super::attached(segments, &whole, leads, closed, hole, counterclockwise)
            .into_iter()
            .map(|s| (s.curve, s.process))
            .unzip()
    }

    use openlaser_core::units::{Degrees, Millimeters};

    fn lead(shape: LeadShape) -> Lead {
        Lead { shape, length: Millimeters(2.), radius: Millimeters(1.), angle: Degrees(90.) }
    }

    fn leads(shape: LeadShape) -> Leads {
        Leads {
            entry: Some(lead(shape)),
            exit: Some(lead(shape)),
            side: Side::Auto,
            closed_only: false,
            clearance: None,
            overrides: Vec::new(),
        }
    }

    /// A line running along +X on a counterclockwise outline gets its
    /// entry from below (the waste is outside, to the right) and its exit
    /// to below; on a hole both go up, into the hole.
    #[test]
    fn line_leads_lie_on_the_waste_side() {
        let along = Curve::Line { start: Point::ORIGIN, end: Point::new(10., 0.) };
        let (curves, tags) = attached(
            vec![along],
            vec![SegmentProcess::default()],
            Some(&leads(LeadShape::Line)),
            true,
            false,
            true,
        );
        assert_eq!(curves.len(), 3);
        assert_eq!(tags[0].lead, Some(LeadRole::Entry));
        assert_eq!(tags[2].lead, Some(LeadRole::Exit));
        assert!(curves[0].start().distance(Point::new(0., -2.)) < 1e-9);
        assert_eq!(curves[0].end(), Point::ORIGIN);
        assert!(curves[2].end().distance(Point::new(10., -2.)) < 1e-9);
        let (hole, _) = attached(
            vec![along],
            vec![SegmentProcess::default()],
            Some(&leads(LeadShape::Line)),
            true,
            true,
            true,
        );
        assert!(hole[0].start().distance(Point::new(0., 2.)) < 1e-9);
        assert!(hole[2].end().distance(Point::new(10., 2.)) < 1e-9);
    }

    /// An arc lead is tangent to the contour where it meets it, and a
    /// line-arc lead runs straight into the arc's far end.
    #[test]
    fn arc_leads_are_tangent_at_the_anchor() {
        let along = Curve::Line { start: Point::ORIGIN, end: Point::new(10., 0.) };
        let (curves, _) = attached(
            vec![along],
            vec![SegmentProcess::default()],
            Some(&leads(LeadShape::Arc)),
            true,
            false,
            true,
        );
        let entry = curves[0];
        assert!(entry.end().distance(Point::ORIGIN) < 1e-9);
        assert!(entry.tangent(1.).distance(Point::new(1., 0.)) < 1e-9);
        assert!(entry.start().distance(Point::new(-1., -1.)) < 1e-9);
        let (curves, _) = attached(
            vec![along],
            vec![SegmentProcess::default()],
            Some(&leads(LeadShape::LineArc)),
            true,
            false,
            true,
        );
        assert_eq!(curves.len(), 5);
        assert!(curves[0].end().distance(curves[1].start()) < 1e-9);
        assert!(curves[0].tangent(1.).distance(curves[1].tangent(0.)) < 1e-9);
        assert!(curves[0].start().distance(Point::new(-1., -3.)) < 1e-9);
    }

    /// Open contours get no leads when only closed ones should, and bad
    /// lead values are refused.
    #[test]
    fn closed_only_and_checks() {
        let along = Curve::Line { start: Point::ORIGIN, end: Point::new(10., 0.) };
        let only = Leads { closed_only: true, ..leads(LeadShape::Line) };
        assert_eq!(
            attached(vec![along], vec![SegmentProcess::default()], Some(&only), false, false, true)
                .0
                .len(),
            1
        );
        assert!(
            check(&Leads {
                entry: Some(Lead { length: Millimeters(0.), ..lead(LeadShape::Line) }),
                ..leads(LeadShape::Line)
            })
            .is_err()
        );
        assert!(
            check(&Leads {
                exit: Some(Lead { angle: Degrees(360.), ..lead(LeadShape::Arc) }),
                ..leads(LeadShape::Arc)
            })
            .is_err()
        );
        assert!(check(&leads(LeadShape::LineArc)).is_ok());
    }

    #[test]
    fn leads_in_a_small_hole_shrink_to_fit() {
        // A 4 mm hole, its leads asked for 5 mm: they must stay inside it.
        let circle = Curve::Arc {
            center: Point::new(0., 0.),
            radius: 2.,
            start_angle: 0.,
            sweep: 2. * std::f64::consts::PI,
        };
        for shape in [LeadShape::Line, LeadShape::LineArc, LeadShape::Arc] {
            let mut leads = leads(shape);
            for l in [leads.entry.as_mut().unwrap(), leads.exit.as_mut().unwrap()] {
                l.length = Millimeters(5.);
                l.radius = Millimeters(3.);
                l.angle = Degrees(45.);
            }
            let (curves, _) = attached(
                vec![circle],
                vec![SegmentProcess::default()],
                Some(&leads),
                true,
                true,
                true,
            );
            for c in &curves[..curves.len()] {
                for i in 0..=8 {
                    let p = c.point(f64::from(i) / 8.);
                    assert!(p.norm() <= 2. + 1e-6, "{shape:?} lead leaves the hole at {p:?}");
                }
            }
            let entry = curves.first().unwrap();
            assert!(entry.start().norm() > 0.1, "{shape:?} lead is not collapsed to nothing");
        }
    }

    /// The leads of a contour starting in its first corner, as cut: a hole,
    /// or the outline of a part.
    fn round(points: &[[f64; 2]], shape: LeadShape, hole: bool) -> (Vec<Point>, Vec<Vec<Curve>>) {
        let ring: Vec<Point> = points.iter().map(|p| Point::new(p[0], p[1])).collect();
        let segments: Vec<PreparedSegment> = (0..ring.len())
            .map(|i| Curve::Line { start: ring[i], end: ring[(i + 1) % ring.len()] })
            .map(|curve| PreparedSegment::new(curve, SegmentProcess::default()))
            .collect();
        let turning: f64 =
            (0..ring.len()).map(|i| ring[i].cross(ring[(i + 1) % ring.len()])).sum::<f64>();
        let whole: Vec<Curve> = segments.iter().map(|s| s.curve).collect();
        let cut = super::attached(segments, &whole, Some(&leads(shape)), true, hole, turning > 0.);
        let of = |role| {
            cut.iter().filter(|s| s.process.lead == Some(role)).map(|s| s.curve).collect::<Vec<_>>()
        };
        (ring, vec![of(LeadRole::Entry), of(LeadRole::Exit)])
    }

    fn on_side(ring: &[Point], lead: &[Curve], inside: bool) -> bool {
        lead.iter()
            .flat_map(|c| (0..=16).map(|i| c.point(f64::from(i) / 16.)))
            .all(|p| inside_polygon(ring, p) == inside || distance_to_polygon(ring, p) < 0.021)
    }

    /// In the corner of a small cut-out an arc finds no room: the lead comes
    /// in between the edges instead, and still pierces well off both.
    #[test]
    fn leads_from_a_corner_pierce_off_the_edges() {
        // Each with how far off its edges a lead as long as asked can pierce.
        let shapes: [(&[[f64; 2]], f64); 5] = [
            (&[[0., 0.], [6., 0.], [3., 5.2]], 0.49),
            (&[[0., 0.], [3., 5.2], [6., 0.]], 0.49),
            (&[[0., 0.], [7., 1.], [7., -1.]], 0.28),
            (&[[0., 0.], [5., 0.], [5., 5.], [0., 5.]], 0.49),
            (&[[0., 0.], [1.2, 0.], [0.6, 1.]], 0.25),
        ];
        for (ring, room) in shapes {
            for kind in [LeadShape::Line, LeadShape::LineArc, LeadShape::Arc] {
                let (ring, leads) = round(ring, kind, true);
                for (lead, entry) in leads.iter().zip([true, false]) {
                    let free = if entry { lead[0].start() } else { lead[lead.len() - 1].end() };
                    let off = distance_to_polygon(&ring, free);
                    assert!(on_side(&ring, lead, true), "{kind:?} runs into the part: {ring:?}");
                    // An arc of 1 mm reaches half as far as a line of 2 mm.
                    let asked = if kind == LeadShape::Arc { room * 0.5 } else { room };
                    assert!(off >= asked, "{kind:?} pierces {off} off {ring:?}");
                }
            }
        }
    }

    /// An outline starting in a notch has no more room there than a hole.
    #[test]
    fn leads_of_an_outline_stay_out_of_the_part() {
        let notch = [[5., 2.], [6., 0.], [10., 0.], [10., 10.], [0., 10.], [0., 0.], [4., 0.]];
        for kind in [LeadShape::Line, LeadShape::LineArc, LeadShape::Arc] {
            let (ring, leads) = round(&notch, kind, false);
            for lead in &leads {
                assert!(!lead.is_empty());
                assert!(on_side(&ring, lead, false), "{kind:?} runs into the part");
            }
        }
        // Anywhere else it is cut as asked.
        let square = [[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
        let (_, leads) = round(&square, LeadShape::LineArc, false);
        assert_eq!(leads[0].len(), 2);
        assert!((leads[0][0].length() - 2.).abs() < 1e-9);
    }

    /// A gap ends the cut before the start and an overcut after it. Neither
    /// makes a corner where the contour runs on smoothly, nor hides one.
    #[test]
    fn a_gap_or_an_overcut_leaves_the_leads_where_they_are() {
        use openlaser_core::features::Seam;
        let slot = |from: usize| {
            let line = |a: [f64; 2], b: [f64; 2]| Curve::Line {
                start: Point::new(a[0], a[1]),
                end: Point::new(b[0], b[1]),
            };
            let end = |x: f64, start_angle: f64| Curve::Arc {
                center: Point::new(x, 0.),
                radius: 4.,
                start_angle,
                sweep: std::f64::consts::PI,
            };
            // A slot starting where its round end runs into the straight,
            // and a square starting in a corner.
            [
                vec![
                    line([0., -4.], [20., -4.]),
                    end(20., -FRAC_PI_2),
                    line([20., 4.], [0., 4.]),
                    end(0., FRAC_PI_2),
                ],
                vec![
                    line([0., 0.], [20., 0.]),
                    line([20., 0.], [20., 20.]),
                    line([20., 20.], [0., 20.]),
                    line([0., 20.], [0., 0.]),
                ],
            ][from]
                .clone()
        };
        let leads = Leads {
            entry: Some(Lead { angle: Degrees(45.), ..lead(LeadShape::Line) }),
            exit: Some(Lead { angle: Degrees(45.), ..lead(LeadShape::Line) }),
            ..leads(LeadShape::Line)
        };
        for which in 0..2 {
            let whole = slot(which);
            let ring = outline(&whole);
            let cut = |seam: Seam| {
                let plain: Vec<_> = whole
                    .iter()
                    .map(|c| PreparedSegment::new(*c, SegmentProcess::default()))
                    .collect();
                let seamed = crate::shape::seamed(&plain, seam, true).unwrap();
                let all = super::attached(seamed, &whole, Some(&leads), true, true, true);
                let of = |role| {
                    all.iter().find(|s| s.process.lead == Some(role)).map(|s| s.curve).unwrap()
                };
                (of(LeadRole::Entry), of(LeadRole::Exit))
            };
            let (sealed, _) = cut(Seam::Seal);
            for seam in [
                Seam::Gap(Millimeters(1.)),
                Seam::Overcut(Millimeters(1.)),
                Seam::Overcut(Millimeters(23.)),
            ] {
                let (entry, exit) = cut(seam);
                assert!(
                    entry.start().distance(sealed.start()) < 1e-9,
                    "{which} {seam:?}: {entry:?}"
                );
                assert!(on_side(&ring, &[exit], true), "{which} {seam:?} runs into the part");
                assert!(exit.length() > 0.5, "{which} {seam:?} loses its exit: {exit:?}");
            }
        }
    }

    /// A cut-out too small for any lead gets none, rather than one of no
    /// length that the machine refuses.
    #[test]
    fn a_speck_has_no_leads() {
        for kind in [LeadShape::Line, LeadShape::LineArc, LeadShape::Arc] {
            let (_, leads) = round(&[[0., 0.], [0.05, 0.], [0.025, 0.05]], kind, true);
            assert!(leads.iter().all(Vec::is_empty), "{kind:?}: {leads:?}");
        }
    }

    #[test]
    fn an_arc_lead_that_fits_a_hole_is_kept() {
        let circle = Curve::Arc {
            center: Point::new(20., 30.),
            radius: 5.,
            start_angle: 0.,
            sweep: 2. * std::f64::consts::PI,
        };
        let mut leads = leads(LeadShape::Arc);
        leads.exit = None;
        leads.entry.as_mut().unwrap().radius = Millimeters(1.5);
        leads.entry.as_mut().unwrap().angle = Degrees(45.);
        let (curves, _) =
            attached(vec![circle], vec![SegmentProcess::default()], Some(&leads), true, true, true);
        assert_eq!(curves.len(), 2);
        let Curve::Arc { radius, .. } = curves[0] else { panic!() };
        assert!((radius - 1.5).abs() < 1e-9, "radius {radius}");
    }
}
