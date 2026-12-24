// SPDX-License-Identifier: GPL-3.0-or-later

//! The same part drawn or already laid out more than once, turned or moved:
//! nested as one part, so its copies still come out in rows.

use crate::outline::Turn;
use crate::{Item, Placement, SheetSolution, Solution};
use openlaser_core::geometry::{Contour, Point, Transform};
use openlaser_core::nesting::NestRotation;

/// How far apart, in millimetres, matching points of two copies may lie.
const SAME: f64 = 1e-3;

/// One of the request's items among those that are the same part.
struct Member {
    item: usize,
    quantity: usize,
    /// Moves it onto the item that stands for all of them.
    back: Transform,
}

/// The request's items by part.
pub(crate) struct Kinds {
    /// One item for each part, wanted as often as all of its copies.
    pub(crate) items: Vec<Item>,
    members: Vec<Vec<Member>>,
}

impl Kinds {
    /// Items that differ only by a move, or by a turn `rotation` leaves
    /// free, count as one part.
    pub(crate) fn new(items: &[Item], rotation: NestRotation) -> Self {
        let mut kinds = Self { items: Vec::new(), members: Vec::new() };
        for (id, item) in items.iter().enumerate() {
            let known = kinds.items.iter().enumerate().find_map(|(kind, known)| {
                let back = between(item, known)?;
                allowed(&back, rotation).then_some((kind, back))
            });
            if let Some((kind, back)) = known {
                kinds.items[kind].quantity += item.quantity;
                kinds.members[kind].push(Member { item: id, quantity: item.quantity, back });
            } else {
                kinds.items.push(item.clone());
                let own = Member { item: id, quantity: item.quantity, back: Transform::IDENTITY };
                kinds.members.push(vec![own]);
            }
        }
        kinds
    }

    /// Sheets of these parts as sheets of the request's own items.
    pub(crate) fn split(&self, sheets: &[SheetSolution]) -> Vec<SheetSolution> {
        // The member each part's next copy is, and how many of it are out.
        let mut next = vec![(0, 0); self.items.len()];
        let mut own = |placement: &Placement| {
            let members = &self.members[placement.item];
            let (member, out) = &mut next[placement.item];
            while *out >= members[*member].quantity && *member + 1 < members.len() {
                (*member, *out) = (*member + 1, 0);
            }
            *out += 1;
            let Member { item, back, .. } = &members[*member];
            Placement { item: *item, transform: placement.transform.after(back) }
        };
        sheets
            .iter()
            .map(|sheet| SheetSolution {
                sheet: sheet.sheet,
                layout: Solution {
                    placements: sheet.layout.placements.iter().map(&mut own).collect(),
                    coverage: sheet.layout.coverage,
                },
            })
            .collect()
    }
}

/// Whether a rotation setting treats a part turned like this as the same.
fn allowed(turned: &Transform, rotation: NestRotation) -> bool {
    let [cos, sin, ..] = turned.0;
    match rotation {
        NestRotation::Any => true,
        NestRotation::HalfTurn | NestRotation::Across => sin.abs() < 1e-6,
        NestRotation::Fixed => sin.abs() < 1e-6 && cos > 0.,
    }
}

/// The turn and move that lays `from` onto `onto`, when they are the same
/// part drawn in the same order; a mirrored one is another part.
fn between(from: &Item, onto: &Item) -> Option<Transform> {
    let alike = |a: &[Contour], b: &[Contour]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.curves.len() == b.curves.len())
    };
    if !alike(&from.contours, &onto.contours) || !alike(&from.leads, &onto.leads) {
        return None;
    }
    let (first, second) = (points(from).next()?, points(onto).next()?);
    // The turn shows best at the point furthest from the first.
    let (far, there) = points(from)
        .zip(points(onto))
        .max_by(|(a, _), (b, _)| a.distance(first).total_cmp(&b.distance(first)))?;
    let (reach, other) = (far.distance(first), there.distance(second));
    if reach < SAME || (reach - other).abs() > SAME {
        return None;
    }
    let (ax, ay) = ((far.x - first.x) / reach, (far.y - first.y) / reach);
    let (bx, by) = ((there.x - second.x) / other, (there.y - second.y) / other);
    let turn = Turn { sin: ax * by - ay * bx, cos: ax * bx + ay * by }.exact();
    let [x, y] = turn.apply([first.x, first.y]);
    let Turn { sin, cos } = turn;
    let back = Transform([cos, sin, -sin, cos, second.x - x, second.y - y]);
    points(from).zip(points(onto)).all(|(a, b)| back.apply(a).distance(b) <= SAME).then_some(back)
}

/// Points that fix every curve of an item: its ends and its middle.
fn points(item: &Item) -> impl Iterator<Item = Point> + '_ {
    item.contours
        .iter()
        .chain(&item.leads)
        .flat_map(|contour| &contour.curves)
        .flat_map(|curve| [curve.start(), curve.point(0.5), curve.end()])
}
