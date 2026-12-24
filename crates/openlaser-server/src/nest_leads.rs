// SPDX-License-Identifier: GPL-3.0-or-later

//! What machining needs beside a part on a nested sheet: its leads and the
//! circles that clean its pierces, just where they lie, and half the kerf
//! all round.

use crate::Result;
use crate::document::PreviewContour;
use crate::draft::{Draft, Prepared};
use crate::nesting::curve;
use openlaser_compiler::settings::Settings;
use openlaser_core::features::{Features, Machining};
use openlaser_core::fit::curve_distance;
use openlaser_core::geometry::{Bounds, Contour, Curve, Drawing, Point, Transform};
use openlaser_core::toolpath::LeadRole;
use openlaser_library::Recipe;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// How far apart, in millimetres, parts are laid to see each one's leads,
/// and how wide a row of them gets.
const APART: f64 = 10.;
const ROW: f64 = 10_000.;
/// How far, in millimetres, a lead may lie from where it was expected.
const SAME_PLACE: f64 = 0.02;
/// A circle ending this close, in millimetres, to the edge of its part
/// counts as leaving it.
const NEAR_EDGE: f64 = 1.;

/// How wide, in millimetres, the head circles over a pierce to burn off what
/// it threw up: by the job's recipe, and by those of layers with their own.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cleaning {
    job: f64,
    layers: Vec<(String, f64)>,
}

impl Cleaning {
    /// As the recipes of a draft `bind`; one that does not cleans nothing.
    pub(crate) fn of(draft: &Draft, bind: impl Fn(&Recipe) -> Result<Settings>) -> Self {
        let radius = |recipe: &Recipe| {
            bind(recipe).ok().and_then(|bound| bound.residue).map_or(0., |residue| residue.radius)
        };
        let own = |layer: &openlaser_library::LayerChoice| {
            layer.recipe.as_ref().map(|recipe| (layer.layer.clone(), radius(recipe)))
        };
        Self {
            job: draft.current.recipe.as_ref().map_or(0., radius),
            layers: draft.current.layers.iter().filter_map(own).collect(),
        }
    }

    fn radius(&self, layer: &str) -> f64 {
        self.layers.iter().find(|(name, _)| name == layer).map_or(self.job, |&(_, radius)| radius)
    }

    /// The widest circle of the job.
    pub(crate) fn widest(&self) -> f64 {
        self.layers.iter().map(|&(_, radius)| radius).fold(self.job, f64::max)
    }
}

/// Each group's paths outside its outline, in the drawing's coordinates and
/// as cut with no other part beside or around it: where the parts lie now,
/// one may cover another.
pub(crate) fn outside(
    draft: &Draft,
    drawing: &Drawing,
    cleaning: &Cleaning,
) -> Result<Vec<Vec<Contour>>> {
    let mut apart = draft.clone();
    let placed = &mut apart.current.placed;
    let mut moved = vec![(0, Point::ORIGIN); placed.len()];
    let (mut x, mut y, mut tallest) = (0f64, 0f64, 0f64);
    for (group, contours) in draft.groups.iter().enumerate() {
        let extent = contours
            .iter()
            .map(|&i| placed[i])
            .filter_map(|p| p.transform.contour(&drawing.contours[p.source]).bounds())
            .reduce(Bounds::union);
        let Some(extent) = extent else { continue };
        if x > ROW {
            (x, y, tallest) = (0., y + tallest + APART, 0.);
        }
        let by = Point::new(x - extent.min.x, y - extent.min.y);
        for &i in contours {
            placed[i].transform = Transform::translation(by).after(&placed[i].transform);
            moved[i] = (group, by);
        }
        x += extent.max.x - extent.min.x + APART;
        tallest = tallest.max(extent.max.y - extent.min.y);
    }
    let mut found = vec![Vec::new(); draft.groups.len()];
    let prepared = apart.prepared_alone(drawing)?;
    for (contour, path) in leads(&prepared).chain(circles(&prepared, &draft.groups, cleaning)) {
        let (group, by) = moved[contour];
        let back = Transform::translation(Point::new(-by.x, -by.y));
        found[group].push(back.contour(&path));
    }
    Ok(found)
}

/// Whether everything a nested sheet cuts beside its parts lies where
/// `known`, each group's own such paths, had the search keep it clear.
pub(crate) fn kept(
    known: &[Vec<Contour>],
    placements: &[openlaser_nest::Placement],
    sheet: &Draft,
    cleaning: &Cleaning,
) -> bool {
    let Some(prepared) = &sheet.prepared else { return false };
    leads(prepared).chain(circles(prepared, &sheet.groups, cleaning)).all(|(contour, path)| {
        let copy = sheet.current.placed.get(contour).map(|p| p.copy as usize);
        copy.and_then(|copy| placements.get(copy)).is_some_and(|placement| {
            let path = placement.transform.inverse().contour(&path);
            known[placement.item].iter().any(|known| same(known, &path))
        })
    })
}

/// The leads of the paths no other contour encloses, each with the placed
/// contour it belongs to.
fn leads(prepared: &Prepared) -> impl Iterator<Item = (usize, Contour)> {
    prepared
        .contours
        .iter()
        .zip(&prepared.preview.contours)
        .filter(|(_, view)| view.depth == 0)
        .flat_map(|(path, view)| {
            let owner = owner(view);
            [LeadRole::Entry, LeadRole::Exit].into_iter().filter_map(move |role| {
                let curves: Vec<_> = path
                    .segments
                    .iter()
                    .filter(|s| s.process.lead == Some(role))
                    .map(|s| curve(&s.curve))
                    .collect();
                let lead = Contour { layer: String::new(), curves };
                owner.filter(|_| !lead.curves.is_empty()).map(|owner| (owner, lead))
            })
        })
}

/// The placed contour a prepared path belongs to.
fn owner(view: &PreviewContour) -> Option<usize> {
    view.lead_target.map(|t| t.contour).or(view.sources.first().copied())
}

/// The circles cleaning the pierces, each with the placed contour it belongs
/// to: of the holes only those that leave their part.
fn circles(
    prepared: &Prepared,
    groups: &[Vec<usize>],
    cleaning: &Cleaning,
) -> Vec<(usize, Contour)> {
    if cleaning.widest() <= 0. {
        return Vec::new();
    }
    let mut group_of = HashMap::new();
    for (group, contours) in groups.iter().enumerate() {
        group_of.extend(contours.iter().map(|&contour| (contour, group)));
    }
    let paths = || {
        prepared.contours.iter().zip(&prepared.preview.contours).filter_map(|(path, view)| {
            let owner = owner(view)?;
            Some((path, view, owner, *group_of.get(&owner)?))
        })
    };
    let mut outlines = vec![Vec::new(); groups.len()];
    for (path, _, _, group) in paths().filter(|(_, view, ..)| view.depth == 0) {
        outlines[group].extend(path.segments.iter().map(|s| curve(&s.curve)));
    }
    paths()
        .filter_map(|(path, view, owner, group)| {
            let radius = cleaning.radius(&view.layer);
            let first = curve(&path.segments.first()?.curve);
            let center = first.start();
            let near = |edge: &Curve| curve_distance(center, edge) < radius + NEAR_EDGE;
            if radius <= 0. || (view.depth > 0 && !outlines[group].iter().any(near)) {
                return None;
            }
            // Begun in the direction of the cut, it turns along with a part.
            let start_angle = first.tangent(0.).angle();
            let circle = Curve::Arc { center, radius, start_angle, sweep: TAU };
            Some((owner, Contour { layer: String::new(), curves: vec![circle] }))
        })
        .collect()
}

fn same(a: &Contour, b: &Contour) -> bool {
    a.curves.len() == b.curves.len()
        && a.curves.iter().zip(&b.curves).all(|(a, b)| {
            [0., 0.5, 1.].iter().all(|&t| a.point(t).distance(b.point(t)) < SAME_PLACE)
        })
}

/// The machining of layers and of selected contours, beside the job's own.
fn special(features: &Features) -> impl Iterator<Item = &Machining> {
    let layers = features.layers.iter().filter_map(|layer| layer.machining.as_ref());
    layers.chain(features.contour_machining.iter().map(|own| &own.machining))
}

/// Half the widest kerf any contour is compensated for.
pub(crate) fn half_kerf(features: &Features) -> f64 {
    special(features)
        .filter_map(|own| own.kerf.as_ref())
        .chain(&features.kerf)
        .map(|kerf| kerf.width.0 / 2.)
        .fold(0., f64::max)
}

/// How far any lead of the job may reach: the room to leave all round a
/// part when it is not known where its leads will lie.
pub(crate) fn reach(features: &Features) -> f64 {
    special(features)
        .filter_map(|own| own.leads.as_ref())
        .chain(&features.leads)
        .flat_map(|leads| {
            let edited = leads
                .overrides
                .iter()
                .flat_map(|edit| [leads.entry.and(edit.entry), leads.exit.and(edit.exit)]);
            [leads.entry, leads.exit].into_iter().chain(edited)
        })
        .flatten()
        .map(|lead| lead.length.0 + 2. * lead.radius.0)
        .fold(0., f64::max)
}
