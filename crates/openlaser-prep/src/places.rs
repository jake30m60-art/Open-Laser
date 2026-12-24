// SPDX-License-Identifier: GPL-3.0-or-later

//! What lies inside what: which contours are the outline of a part and
//! which are cut out of it, and which have to wait for others.
//!
//! The outermost contour of a part is its outline; everything inside is cut
//! out of it, however deep: the letters on a disc inside a ring as well as
//! the ring's own hole. Only a shape of another part, laid into a hole,
//! starts over as an outline. The operator can say otherwise for any
//! contour, and what lies inside that one follows.

use crate::bridge::Sourced;
use crate::{Error, Result, common, outline, topology};
use openlaser_core::features::{Features, LayerMode};
use openlaser_core::geometry::{Contour, Drawing};

/// Where one contour lies among those of its kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Place {
    /// How many closed contours enclose it; none count around an open one.
    pub depth: usize,
    /// As `depth`, but around an open one too: the higher, the sooner it is
    /// cut.
    pub level: usize,
    /// Whether it is cut out of a part, its waste inside it.
    pub inner: bool,
    /// Whether the operator said so, for this contour. That goes over the
    /// side the leads and the kerf are set to for others as well.
    pub chosen: bool,
    /// The contours cut around it: once they are through, it may have
    /// moved.
    pub around: Vec<usize>,
}

/// The place of every contour. The layers cut through decide together what
/// is a part and what is a hole; each marked layer only for itself, so a
/// mark never makes a hole in a part.
pub(crate) fn places(
    drawing: &Drawing,
    bridged: &[Sourced],
    features: &Features,
) -> Result<Vec<Place>> {
    if let Some(common) = &features.common {
        common::check(common, drawing.contours.len())?;
    }
    let mut sets: Vec<(Option<&str>, Vec<usize>)> = Vec::new();
    for (i, sourced) in bridged.iter().enumerate() {
        let layer = sourced.contour.layer.as_str();
        let key = (features.mode(layer) == LayerMode::Mark).then_some(layer);
        match sets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(i),
            None => sets.push((key, vec![i])),
        }
    }
    let mut places = vec![Place::default(); bridged.len()];
    for (marked, members) in sets {
        if marked.is_some() {
            for (at, around) in members.iter().zip(enclosing(bridged, &members, &[], features)?) {
                // What an engraved area leaves out alternates with the depth.
                places[*at] = Place {
                    depth: around.len(),
                    level: around.len(),
                    inner: around.len() % 2 == 1,
                    chosen: false,
                    around: Vec::new(),
                };
            }
        } else {
            cut(drawing, bridged, &members, features, &mut places)?;
        }
    }
    Ok(places)
}

/// The closed contours around each of `members`, as places in the list of
/// the members with `outlines` after them.
fn enclosing(
    bridged: &[Sourced],
    members: &[usize],
    outlines: &[&Contour],
    features: &Features,
) -> Result<Vec<Vec<usize>>> {
    let shared = |at: usize| {
        let edges = features.common.as_ref();
        edges.is_some_and(|c| bridged[members[at]].sources.iter().all(|s| c.contours.contains(s)))
    };
    let mut contours: Vec<&Contour> = members.iter().map(|&i| &bridged[i].contour).collect();
    contours.extend(outlines);
    topology::enclosing(&contours, members.len(), |a, b| shared(a) && shared(b)).map_err(|error| {
        match error {
            Error::Contour { index, reason } => Error::Contour { index: members[index], reason },
            other => other,
        }
    })
}

/// The places of the contours cut through.
fn cut(
    drawing: &Drawing,
    bridged: &[Sourced],
    members: &[usize],
    features: &Features,
    places: &mut [Place],
) -> Result<()> {
    // Outlines that stay in pieces enclose what lies inside them too. They
    // come after the contours themselves.
    let loose = outline::loose(bridged, drawing, features);
    let shapes: Vec<&Contour> = loose.iter().map(|o| &o.contour).collect();
    let mut around = enclosing(bridged, members, &shapes, features)?;
    let count = members.len();
    let first = |at: usize| match at.checked_sub(count) {
        None => members[at],
        Some(outline) => loose[outline].pieces[0],
    };
    let part = |at: usize| features.parts.get(bridged[first(at)].sources[0]).copied();
    let chosen = |at: usize| {
        let sources = &bridged[first(at)].sources;
        features.selection_of(sources).and_then(|selection| selection.inner)
    };
    // From the outermost in, so that around each contour is settled first.
    let mut inner = vec![false; around.len()];
    let mut order: Vec<usize> = (0..around.len()).collect();
    order.sort_by_key(|&at| around[at].len());
    for at in order {
        let next = around[at].iter().copied().max_by_key(|&outer| around[outer].len());
        inner[at] = chosen(at)
            .unwrap_or_else(|| next.is_some_and(|outer| !inner[outer] || part(outer) == part(at)));
    }
    let waits = |outer: &usize| match outer.checked_sub(count) {
        None => vec![members[*outer]],
        Some(outline) => loose[outline].pieces.clone(),
    };
    for (at, &i) in members.iter().enumerate() {
        if bridged[i].contour.is_closed() {
            places[i] = Place {
                depth: around[at].len(),
                level: around[at].len(),
                inner: inner[at],
                chosen: chosen(at).is_some(),
                around: around[at].iter().flat_map(waits).collect(),
            };
        }
    }
    // An open cut has no inside, but it too comes before what is around it.
    let open: Vec<usize> =
        (0..count).filter(|&at| !bridged[members[at]].contour.is_closed()).collect();
    if open.is_empty() {
        return Ok(());
    }
    let mut closed: Vec<&Contour> = members.iter().map(|&i| &bridged[i].contour).collect();
    closed.extend(&shapes);
    let lines: Vec<&Contour> = open.iter().map(|&at| closed[at]).collect();
    for (&at, holding) in open.iter().zip(topology::holding(&closed, &lines)) {
        let own = (0..loose.len()).find(|&o| loose[o].pieces.contains(&members[at]));
        // A piece of an outline lies on it, not inside.
        around[at] = own.map_or(holding, |o| around[count + o].clone());
        let place = &mut places[members[at]];
        place.level = around[at].len();
        place.around = around[at].iter().flat_map(waits).collect();
    }
    Ok(())
}
