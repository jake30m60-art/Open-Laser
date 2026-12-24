// SPDX-License-Identifier: GPL-3.0-or-later

//! Outlines drawn in pieces. Import joins the pieces of a shape that lie on
//! one layer; where its edges are on several, each piece stays an open
//! contour. Taken one by one they enclose nothing, so every hole inside
//! would pass for a part of its own, and its leads and kerf would go into
//! the good material. Here the pieces are one shape again.

use crate::bridge::Sourced;
use crate::topology;
use openlaser_core::features::{Features, LayerMode, Machining};
use openlaser_core::geometry::{Contour, Drawing};
use openlaser_core::repair;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Ends no further apart than this meet, in millimetres: as near as import
/// joins them on one layer.
const MEETING_MM: f64 = 0.05;

/// A closed shape drawn as several open contours.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// The contours it is made of, by index.
    pub pieces: Vec<usize>,
    /// The shape in one, on the layer most of it is drawn on.
    pub contour: Contour,
}

/// The closed shapes that open contours make together, whichever layers
/// they are on: each of their ends meets exactly one other.
#[must_use]
pub fn outlines(contours: &[Contour]) -> Vec<Outline> {
    closing(contours.iter().enumerate().map(|(index, contour)| Piece { index, kind: 0, contour }))
}

/// The contours with every outline drawn in pieces as the one closed shape
/// it is, in the place of its first piece.
#[must_use]
pub fn assembled(contours: Vec<Contour>) -> Vec<Contour> {
    let outlines = outlines(&contours);
    if outlines.is_empty() {
        return contours;
    }
    let mut kept: Vec<Option<Contour>> = contours.into_iter().map(Some).collect();
    for outline in outlines {
        for &piece in &outline.pieces {
            kept[piece] = None;
        }
        kept[outline.pieces[0]] = Some(outline.contour);
    }
    kept.into_iter().flatten().collect()
}

struct Piece<'a> {
    index: usize,
    /// Only pieces of one kind make a shape together.
    kind: usize,
    contour: &'a Contour,
}

fn closing<'a>(pieces: impl Iterator<Item = Piece<'a>>) -> Vec<Outline> {
    let open: Vec<Piece<'_>> = pieces
        .filter(|p| !p.contour.curves.is_empty() && p.contour.is_continuous())
        .filter(|p| !p.contour.is_closed())
        .collect();
    if open.len() < 2 {
        return Vec::new();
    }
    let keyed: Vec<Contour> = open
        .iter()
        .map(|p| Contour { layer: p.kind.to_string(), curves: p.contour.curves.clone() })
        .collect();
    repair::chained(&keyed, MEETING_MM)
        .0
        .into_iter()
        .filter(|chain| chain.pieces.len() > 1 && encloses(&chain.contour))
        .map(|chain| {
            let mut lengths = BTreeMap::<&str, f64>::new();
            for piece in chain.pieces.iter().map(|&at| &open[at]) {
                *lengths.entry(&piece.contour.layer).or_default() += piece.contour.length();
            }
            let layer = lengths
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or_else(String::new, |(layer, _)| layer.to_owned());
            let mut pieces: Vec<usize> = chain.pieces.iter().map(|&at| open[at].index).collect();
            pieces.sort_unstable();
            Outline { pieces, contour: Contour { layer, curves: chain.contour.curves } }
        })
        .collect()
}

/// Whether a contour goes once round an area. A line drawn twice, on two
/// layers, comes back to its start too, but has nothing inside.
fn encloses(contour: &Contour) -> bool {
    contour.is_closed()
        && 2. * contour.signed_area().abs() > MEETING_MM * contour.length()
        && topology::polyline(contour).is_ok()
}

/// The contours with every outline drawn in pieces put together, so it is
/// cut in one pass with its kerf and its leads on the waste side. The
/// pieces must be cut alike: a different recipe or machining keeps them
/// apart, as do places picked on more than one of them.
pub(crate) fn joined(list: Vec<Sourced>, features: &Features) -> Vec<Sourced> {
    let mut kinds: Vec<Kind<'_>> = Vec::new();
    let pieces = list.iter().enumerate().filter_map(|(index, sourced)| {
        let kind = Kind::of(sourced, features)?;
        let kind = kinds.iter().position(|k| *k == kind).unwrap_or_else(|| {
            kinds.push(kind);
            kinds.len() - 1
        });
        Some(Piece { index, kind, contour: &sourced.contour })
    });
    let mut outlines = closing(pieces);
    outlines.retain(|outline| {
        let sources = || outline.pieces.iter().flat_map(|&at| &list[at].sources);
        let starts = features.start.spots.iter().map(|s| s.contour);
        let leads = features.leads.iter().flat_map(|l| &l.overrides).map(|o| o.location.contour);
        let picked = |places: &mut dyn Iterator<Item = usize>| {
            places.filter(|place| sources().any(|s| s == place)).count()
        };
        picked(&mut starts.into_iter()) <= 1 && picked(&mut leads.into_iter()) <= 1
    });
    if outlines.is_empty() {
        return list;
    }
    // One that crosses another cut stays in pieces: put together it would
    // be refused, for a crossing that open cuts are free to have.
    let shapes: Vec<Contour> = outlines
        .iter()
        .map(|outline| outline.contour.clone())
        .chain(
            list.iter()
                .filter(|c| features.mode(&c.contour.layer) == LayerMode::Cut)
                .map(|c| c.contour.clone())
                .filter(Contour::is_closed),
        )
        .collect();
    let crossing = topology::tangled(&shapes);
    let mut list: Vec<Option<Sourced>> = list.into_iter().map(Some).collect();
    for (at, outline) in outlines.into_iter().enumerate() {
        if crossing.contains(&at) {
            continue;
        }
        let mut sources: Vec<usize> = Vec::new();
        for &piece in &outline.pieces {
            sources.extend(list[piece].take().into_iter().flat_map(|c| c.sources));
        }
        sources.sort_unstable();
        list[outline.pieces[0]] = Some(Sourced { sources, contour: outline.contour });
    }
    list.into_iter().flatten().collect()
}

/// How an open contour is cut, as far as joining it to another goes.
#[derive(PartialEq)]
struct Kind<'a> {
    recipe: Option<usize>,
    machining: Option<&'a Machining>,
    /// The selection of contours it belongs to.
    selection: Option<usize>,
    /// Whether this job works it.
    worked: bool,
}

impl<'a> Kind<'a> {
    /// None for a contour that is not cut through.
    fn of(sourced: &Sourced, features: &'a Features) -> Option<Self> {
        let layer = &sourced.contour.layer;
        if features.mode(layer) != LayerMode::Cut {
            return None;
        }
        let among = |contours: &[usize]| sourced.sources.iter().any(|s| contours.contains(s));
        Some(Self {
            recipe: features.layer_recipes.get(layer).copied(),
            machining: features.layer(layer).and_then(|l| l.machining.as_ref()),
            selection: features.contour_machining.iter().position(|m| among(&m.contours)),
            worked: features.only_contours.as_ref().is_none_or(|only| among(only)),
        })
    }
}

/// The outlines that stay in pieces: those cut in more than one way, or
/// with an edge that is only marked or left out. What lies inside still
/// belongs to their part. Each comes with the contours of `list` it is
/// made of, at least one.
pub(crate) fn loose(list: &[Sourced], drawing: &Drawing, features: &Features) -> Vec<Outline> {
    let cut = |layer: &str| {
        features.mode(layer) == LayerMode::Cut
            && !features.skip_layers.iter().any(|skipped| skipped == layer)
    };
    let pieces: Vec<(usize, Cow<'_, Contour>)> = list
        .iter()
        .enumerate()
        .filter(|(_, c)| cut(&c.contour.layer))
        .map(|(at, c)| (at, Cow::Borrowed(&c.contour)))
        .chain(
            drawing
                .contours
                .iter()
                .filter(|c| !cut(&c.layer))
                .map(|c| (usize::MAX, Cow::Borrowed(c))),
        )
        .collect();
    let mut outlines =
        closing(pieces.iter().map(|(index, contour)| Piece { index: *index, kind: 0, contour }));
    for outline in &mut outlines {
        outline.pieces.retain(|&piece| piece != usize::MAX);
    }
    outlines.retain(|outline| !outline.pieces.is_empty());
    outlines
}
