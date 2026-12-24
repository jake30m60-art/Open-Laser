// SPDX-License-Identifier: GPL-3.0-or-later

//! What one copy keeps free on the sheet: its outline and its leads, grown
//! by half the distance between parts. A lead takes room only where it
//! lies, not all round the part.

use crate::Error;
use crate::polygon::{GUARD, sample};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::outline::offset::OutlineOffset;
use i_overlay::mesh::stroke::offset::StrokeOffset;
use i_overlay::mesh::style::{LineCap, LineJoin, OutlineStyle, StrokeStyle};
use openlaser_core::geometry::Contour;
use openlaser_core::nesting::NestRotation;
use std::f64::consts::FRAC_PI_2;

/// Deviation, in millimetres, of the grown outline's round corners; well
/// inside [`GUARD`].
const ROUNDING: f64 = 0.015;
/// Share of a part's size a straight edge needs to count for its alignment.
const LONG_EDGE: f64 = 0.08;
/// Edges this close in direction, in radians, count as parallel.
const PARALLEL: f64 = 0.002;
/// Directions closer than this, in radians, are not worth both: a part
/// lined up by an edge that slopes a little only looks crooked.
const DISTINCT: f64 = 0.35;
/// Edge a direction needs, as a share of the one with the most.
const SHARE_OF_EDGES: f64 = 0.4;
/// Share of the most edge at which another direction close by is its
/// counterpart, as the two sides of a tapered or barrel-shaped part.
const ALIKE: f64 = 0.8;
/// The drawing's own axes.
const AXES: [f64; 2] = [1., 0.];
/// Most edge directions a part is lined up by; four quarter turns of each.
pub(crate) const DIRECTIONS: usize = 3;

pub(crate) type Ring = Vec<[f64; 2]>;

/// A rotation, exact for quarter turns and for turns that line an edge up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    pub(crate) sin: f64,
    pub(crate) cos: f64,
}

impl Turn {
    pub(crate) const NONE: Self = Self { sin: 0., cos: 1. };

    /// A quarter turn further, counterclockwise.
    pub(crate) fn quarter(self) -> Self {
        Self { sin: self.cos, cos: -self.sin }
    }

    /// Half a turn further.
    pub(crate) fn half(self) -> Self {
        Self { sin: -self.sin, cos: -self.cos }
    }

    pub(crate) fn angle(self) -> f64 {
        self.sin.atan2(self.cos)
    }

    pub(crate) fn apply(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [self.cos * x - self.sin * y, self.sin * x + self.cos * y]
    }

    /// Within a rounding error of a quarter turn, exactly that.
    pub(crate) fn exact(self) -> Self {
        if self.sin.abs() < 1e-9 {
            Self { sin: 0., cos: self.cos.signum() }
        } else if self.cos.abs() < 1e-9 {
            Self { sin: self.sin.signum(), cos: 0. }
        } else {
            self
        }
    }

    /// Whether the two differ by nothing or by half a turn.
    pub(crate) fn along(self, other: Self) -> bool {
        self.same(other) || self.same(other.half())
    }

    pub(crate) fn same(self, other: Self) -> bool {
        (self.sin - other.sin).abs() < 1e-7 && (self.cos - other.cos).abs() < 1e-7
    }
}

/// The leads as polylines, each starting on the outline.
pub(crate) fn leads<'a>(
    outline: &[[f64; 2]],
    leads: impl Iterator<Item = &'a Contour>,
) -> Result<Vec<Ring>, Error> {
    leads
        .filter(|lead| !lead.curves.is_empty())
        .map(|lead| {
            let mut points = Ring::new();
            for curve in &lead.curves {
                points.extend(sample(curve)?.into_iter().map(<[f64; 2]>::from));
            }
            points.dedup_by(|a, b| distance(*a, *b) < 1e-6);
            // Beam compensation parts a lead from the drawn outline: join them.
            let ends = [points[0], points[points.len() - 1]].map(|p| (p, nearest(outline, p)));
            let last = distance(ends[1].0, ends[1].1) < distance(ends[0].0, ends[0].1);
            if last {
                points.reverse();
            }
            let on = ends[usize::from(last)].1;
            if distance(on, points[0]) > 1e-6 {
                points.insert(0, on);
            }
            Ok(points)
        })
        .collect()
}

/// The outline and its leads, everything within `grow` of them.
pub(crate) fn region(outline: &[[f64; 2]], leads: &[Ring], grow: f64) -> Result<Ring, Error> {
    let mut outline = outline.to_vec();
    if area(&outline) < 0. {
        outline.reverse();
    }
    let corner = 2. * (1. - (ROUNDING / grow).min(0.2)).acos();
    let style = OutlineStyle::new(grow).line_join(LineJoin::Round(corner));
    let mut shapes = outline.outline(&style);
    for lead in leads.iter().filter(|lead| lead.len() > 1) {
        let style = StrokeStyle::new(2. * grow)
            .line_join(LineJoin::Round(corner))
            .start_cap(LineCap::Round(corner))
            .end_cap(LineCap::Round(corner));
        let stroke = lead.stroke(style, false);
        shapes = shapes.overlay(&stroke, OverlayRule::Union, FillRule::NonZero);
    }
    // A hole left between a lead and the outline stays closed: nothing fits.
    shapes
        .into_iter()
        .filter_map(|shape| shape.into_iter().next())
        .max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()))
        .filter(|ring| ring.len() > 2)
        .ok_or_else(|| Error::new("a part's outline encloses no area".into()))
}

/// A stock outline drawn in by `inset`; where that divides it, the largest
/// piece.
pub(crate) fn shrunk(outline: &[[f64; 2]], inset: f64) -> Result<Ring, Error> {
    if inset <= 0. {
        return Ok(outline.to_vec());
    }
    let mut outline = outline.to_vec();
    if area(&outline) < 0. {
        outline.reverse();
    }
    let corner = 2. * (1. - (ROUNDING / inset).min(0.2)).acos();
    outline
        .outline(&OutlineStyle::new(-inset).line_join(LineJoin::Round(corner)))
        .into_iter()
        .filter_map(|shape| shape.into_iter().next())
        .max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()))
        .filter(|ring| ring.len() > 2)
        .ok_or_else(|| Error::new("the edge margin leaves nothing of the sheet".into()))
}

/// The convex hull, counterclockwise.
pub(crate) fn hull(mut points: Ring) -> Ring {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = &[f64; 2]>| {
        let mut chain = Ring::new();
        for &p in points {
            while let [.., a, b] = chain[..]
                && (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) <= 0.
            {
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let mut ring = half(&mut points.iter());
    ring.extend(half(&mut points.iter().rev()));
    ring
}

/// How far a part's region reaches beyond its outline.
pub(crate) fn growth(spacing: f64, clearance: f64) -> f64 {
    spacing / 2. + clearance + GUARD
}

/// The turns a part may take. Free rotation lines its long edges up with
/// the sheet, in up to `most` directions with four turns each: a few
/// straight positions, never a crooked one.
pub(crate) fn turns(outline: &[[f64; 2]], rotation: NestRotation, most: usize) -> Vec<Turn> {
    let quarter = Turn::NONE.quarter();
    match rotation {
        NestRotation::Fixed => vec![Turn::NONE],
        NestRotation::HalfTurn => vec![Turn::NONE, Turn::NONE.half()],
        NestRotation::Across => vec![quarter, quarter.half()],
        NestRotation::Any => {
            let mut turns: Vec<Turn> = Vec::new();
            for direction in directions(outline).into_iter().take(most) {
                // Turned back by the edge's own direction, it lies level.
                let mut turn = Turn { sin: -direction[1], cos: direction[0] }.exact();
                for _ in 0..4 {
                    if !turns.iter().any(|t| t.same(turn)) {
                        turns.push(turn);
                    }
                    turn = turn.quarter();
                }
            }
            turns
        }
    }
}

/// The directions of a part's long straight edges, the most edge first, or
/// the drawn one when a long edge has it. Of several close together only
/// that one counts, and two alike stand for the middle between them: a part
/// whose sides slope a little is not laid crooked. A round part takes the
/// drawing's axes and their diagonal.
fn directions(outline: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let size = extent(outline);
    let least = LONG_EDGE * (size[2] - size[0]).hypot(size[3] - size[1]);
    // Each direction with its longest edge and the length of all of them.
    let mut found: Vec<([f64; 2], f64, f64)> = Vec::new();
    for (a, b) in edges(outline) {
        let length = distance(a, b);
        if length < least {
            continue;
        }
        let unit = level([(b[0] - a[0]) / length, (b[1] - a[1]) / length]);
        match found.iter_mut().find(|(known, ..)| apart(*known, unit) < PARALLEL) {
            Some((known, longest, total)) => {
                *total += length;
                if length > *longest {
                    (*known, *longest) = (unit, length);
                }
            }
            None => found.push((unit, length, length)),
        }
    }
    found.sort_by(|a, b| b.2.total_cmp(&a.2));
    let Some(&(_, _, most)) = found.first() else {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        return vec![AXES, [half, half]];
    };
    found.retain(|(_, _, total)| *total >= most * SHARE_OF_EDGES);
    let straight = found[0].0;
    let mut kept: Vec<[f64; 2]> = Vec::new();
    if found.iter().any(|(unit, ..)| apart(*unit, AXES) < PARALLEL) {
        kept.push(AXES);
    } else if let Some((other, ..)) = found[1..]
        .iter()
        .find(|(unit, _, total)| apart(*unit, straight) < DISTINCT && *total >= most * ALIKE)
    {
        kept.push(middle(straight, *other));
    }
    for (unit, ..) in found {
        if kept.iter().all(|k| apart(*k, unit) >= DISTINCT) {
            kept.push(unit);
        }
    }
    kept.truncate(DIRECTIONS);
    kept
}

/// A direction within a rounding error of an axis, exactly on it.
fn level(unit: [f64; 2]) -> [f64; 2] {
    if unit[1].abs() < 1e-6 || unit[0].abs() < 1e-6 { [1., 0.] } else { unit }
}

/// The turn from one direction to another, in radians, up to whole quarter
/// turns: at most an eighth of a turn either way.
fn between(a: [f64; 2], b: [f64; 2]) -> f64 {
    let turn = (b[1].atan2(b[0]) - a[1].atan2(a[0])).rem_euclid(FRAC_PI_2);
    if turn > FRAC_PI_2 / 2. { turn - FRAC_PI_2 } else { turn }
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    between(a, b).abs()
}

/// The direction halfway between two.
fn middle(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let (sin, cos) = (between(a, b) / 2.).sin_cos();
    level([cos * a[0] - sin * a[1], sin * a[0] + cos * a[1]])
}

pub(crate) fn edges(ring: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (*a, *b)).take(ring.len())
}

/// The signed area, positive counterclockwise.
pub(crate) fn area(ring: &[[f64; 2]]) -> f64 {
    edges(ring).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.
}

/// Lowest and highest x and y: `[x, y, x, y]`.
pub(crate) fn extent(ring: &[[f64; 2]]) -> [f64; 4] {
    ring.iter()
        .fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |e, p| {
            [e[0].min(p[0]), e[1].min(p[1]), e[2].max(p[0]), e[3].max(p[1])]
        })
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The point of a closed outline nearest to `p`.
fn nearest(ring: &[[f64; 2]], p: [f64; 2]) -> [f64; 2] {
    edges(ring)
        .map(|(a, b)| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = dx * dx + dy * dy;
            let t = if length > 0. {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0., 1.)
            } else {
                0.
            };
            [a[0] + t * dx, a[1] + t * dy]
        })
        .min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p)))
        .unwrap_or(p)
}
