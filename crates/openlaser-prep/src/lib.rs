// SPDX-License-Identifier: GPL-3.0-or-later

//! Preparation: turns a drawing and the operator's machining features into
//! an ordered toolpath.
//!
//! In order: bridges join contours, the pieces of an outline drawn on more
//! than one layer are put together, each contour's place in its part tells
//! outlines from what is cut out of them, kerf compensation moves each
//! closed contour into its waste, the start
//! point and direction are set, micro-joints and cooling stops split the
//! contour into tagged segments, the seam is treated, leads are attached,
//! and the contours are ordered: layer by layer in [`layer_order`], then
//! by the cutting order within each. A layer may have machining of its
//! own, and marked layers stay out of the outline and hole topology. The
//! output is a toolpath in [`openlaser_core`] types with a process tag on
//! every segment.
//!
//! This side of the design is ours: it owes nothing to the vendor software
//! and is free to be simpler than it.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::float_cmp,
        reason = "tests build small drawings and compare exact values"
    )
)]

mod bridge;
mod common;
mod flying;
pub mod heal;
mod joints;
mod leads;
pub mod mend;
mod order;
mod outline;
mod places;
mod provenance;
pub mod sections;
mod shape;
pub mod simplify;
pub mod smooth;
mod topology;

pub use bridge::project;
pub use outline::{Outline, assembled, outlines};
pub use topology::{groups, tangled};

use openlaser_core::features::{Bridges, Features, Kerf, LayerMode, Leads, Seam, Side, Spot};
use openlaser_core::geometry::{Contour, Drawing, Point, Transform};
use openlaser_core::raster::Raster;
use openlaser_core::toolpath::{PreparedContour, Toolpath};

/// Why a drawing could not be prepared.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// A contour cannot be cut as drawn.
    #[error("contour {index}: {reason}")]
    Contour {
        /// The contour's index in the drawing.
        index: usize,
        /// What is wrong.
        reason: String,
    },
    /// A feature has a value that makes no sense.
    #[error("{feature}: {reason}")]
    Feature {
        /// The feature.
        feature: &'static str,
        /// What is wrong.
        reason: String,
    },
    /// A bridge cannot be made.
    #[error("bridge {index}: {reason}")]
    Bridge {
        /// The bridge's index, counted from one.
        index: usize,
        /// What is wrong.
        reason: String,
    },
    /// Contours overlap, so inside and outside are ambiguous.
    #[error("{0}")]
    Topology(String),
    /// The drawing holds more than one sheet can prepare.
    #[error("{0}")]
    Limit(String),
    /// The drawing is larger than preparation is willing to handle.
    #[error("the drawing exceeds the {0} budget")]
    Budget(&'static str),
}

/// The crate's result type.
pub type Result<T> = std::result::Result<T, Error>;

/// The most contours one drawing, or one nested sheet, may hold.
/// Preparation runs on every edit and grows about linearly with contours:
/// some 0.3 s at this size with leads and kerf on a current desktop. Every
/// screen receives each prepared contour for its canvas, so what an edit
/// sends grows with it too, some 17 MB at this size.
pub const MAX_CONTOURS: usize = 20_000;

/// The most lines and arcs a drawing may hold, over all its contours.
/// Matching prepared curves to their sources grows with the square of a
/// contour's own curves, so drawings of dense curves reach this first.
pub const MAX_CURVES: usize = 200_000;

/// The most prepared lines and arcs, leads and compensation included.
pub const MAX_PREPARED_CURVES: usize = 400_000;

/// Work allowed to match prepared curves to the source curves they lie on.
const MATCHING_WORK: usize = 40_000_000;

/// A tolerance for comparing distances along a contour.
const EPS: f64 = 1e-8;

fn feature(feature: &'static str, reason: impl Into<String>) -> Error {
    Error::Feature { feature, reason: reason.into() }
}

/// A count as a float.
#[allow(clippy::cast_precision_loss, reason = "counts stay far below 2^53")]
fn float(count: usize) -> f64 {
    count as f64
}

/// Whether a closed contour crosses itself, which leaves its inside and
/// outside ambiguous; an open contour never does.
#[must_use]
pub fn crosses_itself(contour: &Contour) -> bool {
    contour.is_closed() && topology::polyline(contour).is_err()
}

/// Validate one physical piece with an outer boundary and disjoint internal holes.
/// Returns the outer contour index without changing source geometry.
pub fn reference_outline(drawing: &Drawing) -> Result<usize> {
    let contours: Vec<_> = drawing.contours.iter().collect();
    let depths = topology::depths(&contours)?;
    let outer: Vec<_> =
        depths.iter().enumerate().filter(|(_, d)| **d == 0).map(|(i, _)| i).collect();
    if outer.len() != 1 || depths.iter().any(|d| *d > 1) {
        return Err(feature("reference", "one outer boundary and internal holes are required"));
    }
    Ok(outer[0])
}

/// The drawing's contours with their indices, less the skipped layers.
fn kept<'a>(drawing: &'a Drawing, features: &Features) -> Vec<(usize, &'a Contour)> {
    drawing
        .contours
        .iter()
        .enumerate()
        .filter(|(_, contour)| !features.skip_layers.contains(&contour.layer))
        .collect()
}

/// Place saved bridge picks onto a sheet. A bridge result uses the local
/// coordinates of its lowest original placed owner, which is preserved
/// through each join/split. Missing ownership is a preparation error.
pub fn place_bridges(
    sheet: &Drawing,
    features: &Features,
    transforms: &[Transform],
) -> Result<Features> {
    let mut placed = features.clone();
    let (_, connections) =
        bridge::resolve(&kept(sheet, features), features.bridges.as_ref(), |owner, point| {
            transforms
                .get(owner)
                .filter(|t| t.is_similarity())
                .map(|t| t.apply(point))
                .ok_or_else(|| feature("bridges", "the placed owner has no valid transform"))
        })?;
    if let Some(bridges) = &mut placed.bridges {
        bridges.connections = connections;
    }
    Ok(placed)
}

/// The bridges without the one at `index` (from 0), the others kept where
/// they are on the sheet. Returns them with how many later bridges had to
/// go too because they were drawn on the removed one's channel.
pub fn without_bridge(
    sheet: &Drawing,
    features: &Features,
    transforms: &[Transform],
    index: usize,
) -> Result<(Bridges, usize)> {
    let Some(bridges) = &features.bridges else {
        return Err(feature("bridges", "there are no bridges"));
    };
    if index >= bridges.connections.len() {
        return Err(feature("bridges", "that bridge is not there"));
    }
    let ends: Vec<[Point; 2]> = bridge_ends(sheet, features, transforms)?
        .into_iter()
        .enumerate()
        .filter(|&(at, _)| at != index)
        .map(|(_, (ends, _))| ends)
        .collect();
    let (connections, dropped) =
        bridges_from_ends(sheet, features, transforms, bridges.width.0, &ends)?;
    Ok((Bridges { width: bridges.width, connections }, dropped))
}

fn owner_transform(transforms: &[Transform], owner: usize) -> Result<Transform> {
    transforms
        .get(owner)
        .filter(|t| t.is_similarity())
        .copied()
        .ok_or_else(|| feature("bridges", "the placed owner has no valid transform"))
}

/// Each bridge's ends on the sheet, with the placed contours it joins or
/// splits.
pub fn bridge_ends(
    sheet: &Drawing,
    features: &Features,
    transforms: &[Transform],
) -> Result<Vec<([Point; 2], Vec<usize>)>> {
    let placed = place_bridges(sheet, features, transforms)?;
    let Some(bridges) = &placed.bridges else { return Ok(Vec::new()) };
    let involved = bridge::involved(&kept(sheet, &placed), bridges)?;
    Ok(bridges
        .connections
        .iter()
        .zip(involved)
        .map(|(b, sources)| ([b.first.point, b.second.point], sources))
        .collect())
}

/// Bridges again from their ends on the sheet, as the contours now lie:
/// each end is found on the contour it lies on. Returns them with how many
/// could not be placed again because an end no longer lies on a contour.
pub fn bridges_from_ends(
    sheet: &Drawing,
    features: &Features,
    transforms: &[Transform],
    width: f64,
    ends: &[[Point; 2]],
) -> Result<(Vec<openlaser_core::features::Bridge>, usize)> {
    bridge::rebuild(&kept(sheet, features), width, ends, |owner, point| {
        Ok(owner_transform(transforms, owner)?.inverse().apply(point))
    })
}

/// The sheet's contours after the bridges, each with the placed contours
/// it was made from. Bridge picks must already be on the sheet.
pub fn bridged_contours(
    sheet: &Drawing,
    features: &Features,
) -> Result<Vec<(Vec<usize>, Contour)>> {
    Ok(bridge::apply(&kept(sheet, features), features.bridges.as_ref())?
        .into_iter()
        .map(|c| (c.sources, c.contour))
        .collect())
}

/// The local-coordinate owner of a contour in the current bridge result.
pub fn bridge_owner(sheet: &Drawing, placed: &Features, contour: usize) -> Result<usize> {
    bridge::apply(&kept(sheet, placed), placed.bridges.as_ref())?
        .get(contour)
        .and_then(|c| c.sources.first())
        .copied()
        .ok_or_else(|| feature("bridges", "the picked result no longer exists"))
}

/// Renumber the evolving bridge list when placed contours are removed.
/// A bridge touching removed geometry, and bridges depending on that
/// missing result, are removed together. Unrelated results keep their picks.
pub fn retained_bridges(
    sheet: &Drawing,
    features: &Features,
    keep: impl Fn(usize) -> bool,
) -> Result<Option<Bridges>> {
    let Some(bridges) = &features.bridges else { return Ok(None) };
    let mut old: Vec<_> = kept(sheet, features)
        .iter()
        .enumerate()
        .map(|(index, (source, _))| keep(*source).then_some(index))
        .collect();
    let mut new: Vec<_> = old.iter().flatten().copied().collect();
    let mut identity = old.len();
    let mut connections = Vec::new();
    for (index, bridge) in bridges.connections.iter().enumerate() {
        let (a, b) = (bridge.first.contour, bridge.second.contour);
        if a >= old.len() || b >= old.len() {
            return Err(Error::Bridge {
                index: index + 1,
                reason: "refers to a contour that is not there".into(),
            });
        }
        let mapped = |at: usize| old[at].and_then(|id| new.iter().position(|&other| id == other));
        let count = if a == b { 2 } else { 1 };
        let replacements = if let (Some(first), Some(second)) = (mapped(a), mapped(b)) {
            let mut kept = *bridge;
            kept.first.contour = first;
            kept.second.contour = second;
            connections.push(kept);
            let ids: Vec<_> = (identity..identity + count).collect();
            identity += count;
            if first != second {
                new.remove(first.max(second));
            }
            new.splice(first.min(second)..=first.min(second), ids.iter().copied());
            ids.into_iter().map(Some).collect::<Vec<_>>()
        } else {
            vec![None; count]
        };
        if a != b {
            old.remove(a.max(b));
        }
        old.splice(a.min(b)..=a.min(b), replacements);
    }
    Ok(Some(Bridges { width: bridges.width, connections }))
}

/// A tap on the drawing: the nearest point on a contour within
/// `tolerance`, as a spot on that contour. With `bridging` the contours
/// are as they stand after the features' bridges, which the next bridge
/// refers to; otherwise they are the drawing's own, which spots refer to.
pub fn pick(
    drawing: &Drawing,
    features: &Features,
    at: Point,
    tolerance: f64,
    bridging: bool,
) -> Result<Option<(Spot, Point)>> {
    let kept = kept(drawing, features);
    let contours: Vec<(usize, Contour)> = if bridging {
        let bridged = bridge::apply(&kept, features.bridges.as_ref())?;
        bridged.into_iter().enumerate().map(|(index, sourced)| (index, sourced.contour)).collect()
    } else {
        kept.into_iter().map(|(index, contour)| (index, contour.clone())).collect()
    };
    let mut best: Option<(f64, Spot, Point)> = None;
    for (contour, curves) in &contours {
        let Some((point, fraction)) = project(curves, at) else { continue };
        let distance = point.distance(at);
        if distance <= tolerance && best.as_ref().is_none_or(|b| distance < b.0) {
            best = Some((distance, Spot { contour: *contour, fraction }, point));
        }
    }
    Ok(best.map(|(_, spot, point)| (spot, point)))
}

/// The closed boundaries after bridges, before machining and scan filling.
pub fn bridge_boundaries(
    drawing: &Drawing,
    features: &Features,
) -> Result<Vec<(Vec<usize>, Contour)>> {
    Ok(bridge::apply(&kept(drawing, features), features.bridges.as_ref())?
        .into_iter()
        .map(|c| (c.sources, c.contour))
        .collect())
}

/// What a hand-picked order is told when it frees a part too soon.
const OUTSIDE_EARLY: &str =
    "The picked order cuts an outline before what lies inside it. The part may have moved by then.";

/// Prepares `drawing` under `features`.
#[allow(clippy::too_many_lines, reason = "preparation runs its stages in order in one place")]
pub fn prepare(drawing: &Drawing, features: &Features) -> Result<Toolpath> {
    validate_drawing(drawing, features)?;
    check_images(drawing, features)?;
    let mut bridged = bridge::apply(&kept(drawing, features), features.bridges.as_ref())?;
    if let Some(only) = &features.only_contours {
        if bridged.iter().any(|c| {
            c.sources.iter().any(|s| only.contains(s))
                && !c.sources.iter().all(|s| only.contains(s))
        }) {
            return Err(feature("selection", "select the entire bridged contour"));
        }
        // Unselected invalid outlines do not determine the waste side. Valid
        // enclosing outlines remain context, so a selected hole keeps its depth.
        bridged
            .retain(|c| c.sources.iter().any(|s| only.contains(s)) || !crosses_itself(&c.contour));
    }
    let bridged = outline::joined(bridged, features);
    let all_places = places::places(drawing, &bridged, features)?;
    let mut places = Vec::new();
    let mut active = Vec::new();
    // Where each contour is in the list of those this job works.
    let mut at = vec![None; bridged.len()];
    for (i, (c, place)) in bridged.into_iter().zip(all_places).enumerate() {
        if features
            .only_contours
            .as_ref()
            .is_none_or(|ids| c.sources.iter().all(|s| ids.contains(s)))
        {
            at[i] = Some(active.len());
            active.push(c);
            places.push(place);
        }
    }
    for place in &mut places {
        place.around = place.around.iter().filter_map(|&outer| at[outer]).collect();
    }
    let bridged = active;
    let mapped = provenance::remap(drawing, &bridged, features)?;
    // Each layer with a table entry has its machining worked out once.
    let layered = features
        .layers
        .iter()
        .map(|l| (l.name.clone(), mapped.features.for_layer(&l.name).into_owned()))
        .collect::<std::collections::BTreeMap<_, _>>();
    // A selection's own machining over each layer its contours are on.
    let mut selected = std::collections::BTreeMap::new();
    for (at, selection) in mapped.features.contour_machining.iter().enumerate() {
        for sourced in
            bridged.iter().filter(|c| c.sources.iter().any(|s| selection.contours.contains(s)))
        {
            let layer = &sourced.contour.layer;
            if selected.contains_key(&(at, layer.clone())) {
                continue;
            }
            let base = layered.get(layer).unwrap_or(&mapped.features);
            selected
                .insert((at, layer.clone()), base.machined(&selection.machining, &selection.own));
        }
    }
    let mut preparation = Preparation {
        drawing,
        mapped: &mapped,
        layered,
        selected,
        warnings: Vec::new(),
        work: MATCHING_WORK,
    };
    let mut prepared = Vec::with_capacity(bridged.len());
    let mut items = Vec::with_capacity(bridged.len());
    let mut segment_count = 0usize;
    for (index, (sourced, place)) in bridged.iter().zip(places).enumerate() {
        let (contour, item) = preparation.contour(index, sourced, place)?;
        segment_count = segment_count.saturating_add(contour.segments.len());
        if segment_count > MAX_PREPARED_CURVES {
            return Err(Error::Limit(format!(
                "leads and compensation make more than {MAX_PREPARED_CURVES} lines and arcs, \
                 more than one sheet can prepare; split the parts over more sheets"
            )));
        }
        prepared.push(contour);
        items.push(item);
    }
    // Layers run in their order; within a layer, the cutting order holds.
    let ranks = layer_order(drawing, features);
    let rank = |layer: &str| ranks.iter().position(|l| l == layer).unwrap_or(ranks.len());
    let mut selected_order = features.order.clone();
    if features.only_contours.is_some()
        && let openlaser_core::features::OrderStrategy::Manual(ids) = &mut selected_order.strategy
    {
        ids.retain(|i| items.iter().any(|item| item.sources.contains(i)));
    }
    let mut sequence = order::arrange(&items, &selected_order)?;
    let layers: Vec<usize> = prepared.iter().map(|c| rank(&c.layer)).collect();
    sequence.sort_by_key(|&i| layers[i]);
    if selected_order.inside_first() {
        // The outline of a part waits for all that lies inside it, on
        // whichever layer that is.
        sequence = order::inside_first(&items, &sequence, |i| layers[i]);
    } else if order::outside_early(&items, &sequence) {
        preparation.warnings.push(OUTSIDE_EARLY.to_owned());
    }
    let ordered: Vec<_> = sequence.into_iter().map(|i| prepared[i].clone()).collect();
    let contours = if let Some(common) = &features.common {
        common::apply(&ordered, common)?
    } else {
        ordered
    };
    let mut warnings = preparation.warnings;
    let contours = match &features.fly {
        Some(fly) => {
            let marked: Vec<&str> = features
                .layers
                .iter()
                .filter(|l| l.mode == LayerMode::Mark)
                .map(|l| l.name.as_str())
                .collect();
            flying::fly(contours, fly, &marked, &mut warnings)?
        }
        None => contours,
    };
    let contours = fills(contours, features, drawing)?;
    let segments: usize = contours.iter().map(|c| c.segments.len()).sum();
    if segments > MAX_PREPARED_CURVES {
        return Err(Error::Limit(format!(
            "flying cuts and fills make more than {MAX_PREPARED_CURVES} lines and arcs;              widen the fill spacing or split the parts over more sheets"
        )));
    }
    Ok(Toolpath { contours, warnings })
}

/// Each marked layer with a fill of its own: its closed shapes become one
/// scan zigzag where the first of them ran, followed by the shapes
/// themselves when the fill keeps its outlines.
#[allow(clippy::too_many_lines, reason = "a fill's pieces, scan and outlines are built together")]
fn fills(
    contours: Vec<PreparedContour>,
    features: &Features,
    drawing: &Drawing,
) -> Result<Vec<PreparedContour>> {
    let filled: Vec<(&str, &openlaser_core::features::Fill)> = features
        .layers
        .iter()
        .filter(|l| l.mode == LayerMode::Mark)
        .filter_map(|l| Some((l.name.as_str(), l.machining.as_ref()?.fill.as_ref()?)))
        .collect();
    if filled.is_empty() {
        return Ok(contours);
    }
    let mut zigzags = Vec::with_capacity(filled.len());
    for (name, fill) in &filled {
        let explicit: Vec<_> = features
            .fill_regions
            .iter()
            .filter(|r| {
                drawing.contours.get(r.contour).is_some_and(|c| c.layer == *name)
                    && contours.iter().any(|c| c.sources.contains(&r.contour))
            })
            .collect();
        let mut paths = Vec::new();
        // Every chosen area's boundary and holes, checked area by area.
        let mut boundaries_all: Vec<PreparedContour> = Vec::new();
        let mut owners: Vec<usize> = Vec::new();
        let mut batches: Vec<(Vec<PreparedContour>, Vec<usize>)> = Vec::new();
        let mut handled = std::collections::HashSet::new();
        for region in &explicit {
            if handled.contains(&region.contour) {
                continue;
            }
            // A bridge joins the area with other contours or splits it into
            // pieces: then the bridged pieces are the area, their channels
            // left unengraved, rather than the drawing's own outline.
            let pieces: Vec<&PreparedContour> = contours
                .iter()
                .filter(|c| c.closed && c.layer == *name && c.sources.contains(&region.contour))
                .collect();
            if pieces.len() > 1 || pieces.iter().any(|c| c.sources.len() > 1) {
                let mut ids: Vec<usize> =
                    pieces.iter().flat_map(|c| c.sources.iter().copied()).collect();
                ids.sort_unstable();
                ids.dedup();
                let mut batch: Vec<PreparedContour> = pieces.iter().map(|c| (*c).clone()).collect();
                let loose: Vec<usize> =
                    region.holes.iter().copied().filter(|h| !ids.contains(h)).collect();
                for hole in loose {
                    let Some(prepared) =
                        contours.iter().find(|c| c.closed && c.sources.contains(&hole))
                    else {
                        continue;
                    };
                    batch.push(prepared.clone());
                    ids.push(hole);
                }
                handled.extend(ids.iter().copied());
                boundaries_all.extend(batch.iter().cloned());
                owners.extend(ids.iter().copied());
                batches.push((batch, ids));
                continue;
            }
            let from = boundaries_all.len();
            let ids: Vec<_> =
                std::iter::once(region.contour).chain(region.holes.iter().copied()).collect();
            let boundaries: Vec<_> = ids
                .iter()
                .map(|&i| {
                    drawing
                        .contours
                        .get(i)
                        .ok_or_else(|| feature("engraving area", "a boundary is missing"))
                })
                .collect::<Result<_>>()?;
            if boundaries.iter().any(|c| !c.is_closed()) {
                return Err(feature("engraving area", "every boundary must be closed"));
            }
            let depths = topology::depths_with(&boundaries, |_, _| false)?;
            if depths.first() != Some(&0) || depths.iter().skip(1).any(|&d| d != 1) {
                return Err(feature("engraving area", "holes must lie directly inside their area"));
            }
            boundaries_all.extend(ids.iter().zip(&boundaries).map(|(&i, c)| {
                PreparedContour {
                    sources: vec![i],
                    lead_target: None,
                    layer: (*name).to_owned(),
                    closed: true,
                    depth: 0,
                    inner: false,
                    segments: c
                        .curves
                        .iter()
                        .map(|&curve| {
                            openlaser_core::toolpath::PreparedSegment::new(
                                curve,
                                openlaser_core::toolpath::SegmentProcess::default(),
                            )
                        })
                        .collect(),
                    film: Vec::new(),
                }
            }));
            // Referenced holes do not become the selection/placement owner of a fill.
            owners.push(region.contour);
            let raw = boundaries_all[from..].to_vec();
            if let Some(raster) = image_of(features, &raw[0]) {
                let refs: Vec<_> = raw.iter().collect();
                let mut picture = flying::fill_framing(&refs, fill, Some(raster))?;
                for path in &mut picture {
                    path.sources = vec![region.contour];
                }
                paths.extend(picture);
                boundaries_all.truncate(from);
                owners.pop();
            } else {
                batches.push((raw, vec![region.contour]));
            }
        }
        let shapes: Vec<&PreparedContour> = contours
            .iter()
            .filter(|c| {
                c.layer == *name
                    && c.closed
                    && !c
                        .sources
                        .iter()
                        .any(|s| explicit.iter().any(|r| r.contour == *s || r.holes.contains(s)))
            })
            .collect();
        // A shape that frames an image engraves that image, on its own.
        let (pictures, plain): (Vec<_>, Vec<_>) =
            shapes.into_iter().partition(|c| image_of(features, c).is_some());
        for picture in pictures {
            paths.extend(flying::fill_framing(&[picture], fill, image_of(features, picture))?);
        }
        // The chosen areas and the layer's other shapes are engraved together,
        // line by line across all of them, the beam off between them, not one
        // area after another. Even-odd keeps every hole clear.
        owners.extend(plain.iter().flat_map(|c| c.sources.iter().copied()));
        owners.sort_unstable();
        owners.dedup();
        let mut together: Vec<&PreparedContour> = boundaries_all.iter().collect();
        together.extend(plain.iter().copied());
        let mut combined = if fill.per_object == Some(true) {
            let mut result = Vec::new();
            for (boundaries, ids) in &batches {
                let refs: Vec<_> = boundaries.iter().collect();
                let mut object = flying::fill(&refs, fill)?;
                for path in &mut object {
                    path.sources.clone_from(ids);
                }
                result.extend(object);
            }
            for outer in plain.iter().filter(|c| c.depth % 2 == 0) {
                let mut refs = vec![*outer];
                for hole in plain.iter().filter(|c| c.depth == outer.depth + 1) {
                    let pair = [contour_geometry(outer), contour_geometry(hole)];
                    if topology::depths_with(&[&pair[0], &pair[1]], |_, _| false)? == [0, 1] {
                        refs.push(*hole);
                    }
                }
                result.extend(flying::fill(&refs, fill)?);
            }
            result
        } else {
            flying::fill(&together, fill)?
        };
        for path in &mut combined {
            if fill.per_object != Some(true) {
                path.sources.clone_from(&owners);
            }
        }
        paths.extend(combined);
        zigzags.push(paths);
    }
    let mut out = Vec::with_capacity(contours.len() + zigzags.len());
    for contour in contours {
        let Some(at) = filled.iter().position(|(name, _)| contour.closed && contour.layer == *name)
        else {
            out.push(contour);
            continue;
        };
        out.append(&mut zigzags[at]);
        // An image's frame is where the picture ends, never a line of its own.
        // Holes sit at odd depths; an island inside a hole is an outline again.
        let traced = filled[at].1.outline_holes != Some(false) || contour.depth % 2 == 0;
        if filled[at].1.outline && traced && image_of(features, &contour).is_none() {
            out.push(contour);
        }
    }
    Ok(out)
}

fn contour_geometry(prepared: &PreparedContour) -> Contour {
    Contour {
        layer: prepared.layer.clone(),
        curves: prepared
            .segments
            .iter()
            .filter(|s| s.process.lead.is_none())
            .map(|s| s.curve)
            .collect(),
    }
}

/// The image a prepared contour frames, if it frames one.
fn image_of<'a>(features: &'a Features, contour: &PreparedContour) -> Option<&'a Raster> {
    features.rasters.iter().find(|r| contour.sources.contains(&r.contour)).map(|r| &r.raster)
}

/// An image engraves only by a fill on a marking layer: its frame must
/// never be cut, nor traced as a line.
fn check_images(drawing: &Drawing, features: &Features) -> Result<()> {
    for placed in &features.rasters {
        placed.raster.check().map_err(|reason| feature("image", reason))?;
        let Some(frame) = drawing.contours.get(placed.contour) else {
            return Err(feature("image", "the image's frame is missing"));
        };
        if features.skip_layers.contains(&frame.layer) {
            continue;
        }
        let filled = features.layer(&frame.layer).is_some_and(|l| {
            l.mode == LayerMode::Mark && l.machining.as_ref().is_some_and(|m| m.fill.is_some())
        });
        if !filled || !frame.is_closed() {
            return Err(feature(
                "image",
                format!(
                    "the image on layer {} engraves only on an engraving layer with a fill",
                    frame.layer
                ),
            ));
        }
    }
    Ok(())
}

fn validate_drawing(drawing: &Drawing, features: &Features) -> Result<()> {
    let contours = drawing.contours.len();
    if contours > MAX_CONTOURS {
        return Err(Error::Limit(format!(
            "the drawing has {contours} contours; one sheet can prepare up to {MAX_CONTOURS}, \
             so split the parts over more sheets"
        )));
    }
    let curves = drawing.contours.iter().map(|c| c.curves.len()).sum::<usize>();
    if curves > MAX_CURVES {
        return Err(Error::Limit(format!(
            "the drawing has {curves} lines and arcs; one sheet can prepare up to {MAX_CURVES}, \
             so split the parts over more sheets or simplify dense curves"
        )));
    }
    if features.only_contours.as_ref().is_some_and(|ids| ids.iter().any(|&i| i >= contours)) {
        return Err(feature("selection", "select existing contours again"));
    }
    for (index, contour) in kept(drawing, features) {
        if features.only_contours.as_ref().is_none_or(|ids| ids.contains(&index)) {
            validate(index, contour)?;
        }
    }
    for layer in features.layers.iter().filter(|l| l.machining.is_some()) {
        check(&features.for_layer(&layer.name))?;
    }
    for (at, selection) in features.contour_machining.iter().enumerate() {
        if selection.contours.iter().any(|&i| i >= contours) {
            return Err(feature("selection", "select the contours again: the drawing has changed"));
        }
        if features.contour_machining[..at]
            .iter()
            .any(|other| other.contours.iter().any(|c| selection.contours.contains(c)))
        {
            return Err(feature("selection", "a contour belongs to more than one selection"));
        }
        check(&features.machined(&selection.machining, &selection.own))?;
    }
    if features.fly.as_ref().is_some_and(|f| f.contours.iter().any(|&i| i >= contours)) {
        return Err(feature("flying cut", "select the contours again: the drawing has changed"));
    }
    let mut owners = std::collections::HashSet::new();
    for region in &features.fill_regions {
        if region.contour >= contours || !owners.insert(region.contour) {
            return Err(feature("engraving area", "select each existing area only once"));
        }
        let mut boundaries = std::collections::HashSet::from([region.contour]);
        for &hole in &region.holes {
            if hole >= contours || !boundaries.insert(hole) {
                return Err(feature("engraving area", "select each existing hole only once"));
            }
        }
    }
    check(features)
}

/// The order the layers run in: the operator's table first, then the
/// drawing's other layers with smaller shapes first, so a layer of holes
/// runs before the outlines around them.
#[must_use]
pub fn layer_order(drawing: &Drawing, features: &Features) -> Vec<String> {
    let mut found: Vec<(String, f64)> = Vec::new();
    for contour in &drawing.contours {
        let area = contour.bounds().map_or(0., |b| b.width() * b.height());
        match found.iter_mut().find(|(name, _)| *name == contour.layer) {
            Some((_, largest)) => *largest = largest.max(area),
            None => found.push((contour.layer.clone(), area)),
        }
    }
    let mut order: Vec<String> = features
        .layers
        .iter()
        .filter(|l| found.iter().any(|(name, _)| *name == l.name))
        .map(|l| l.name.clone())
        .collect();
    let mut rest: Vec<_> = found.into_iter().filter(|(name, _)| !order.contains(name)).collect();
    rest.sort_by(|a, b| a.1.total_cmp(&b.1));
    order.extend(rest.into_iter().map(|(name, _)| name));
    order
}

struct Preparation<'a> {
    drawing: &'a Drawing,
    mapped: &'a provenance::Remapped,
    /// The features of each layer with its own entry.
    layered: std::collections::BTreeMap<String, Features>,
    /// The features of each selection with its own machining, by its place
    /// in the job's list and the layer.
    selected: std::collections::BTreeMap<(usize, String), Features>,
    warnings: Vec<String>,
    work: usize,
}

impl Preparation<'_> {
    /// The features a contour is prepared with: its selection's, else its
    /// layer's, else the job's.
    fn machining(&self, layer: &str, sources: &[usize]) -> &Features {
        let selection = self
            .mapped
            .features
            .contour_machining
            .iter()
            .position(|m| sources.iter().any(|s| m.contours.contains(s)));
        if let Some(features) = selection.and_then(|at| self.selected.get(&(at, layer.to_owned())))
        {
            return features;
        }
        self.layered.get(layer).unwrap_or(&self.mapped.features)
    }

    fn contour(
        &mut self,
        index: usize,
        sourced: &bridge::Sourced,
        place: places::Place,
    ) -> Result<(PreparedContour, order::Item)> {
        let edited = self.mapped.lead_overrides.get(&index);
        let features = self.machining(&sourced.contour.layer, &sourced.sources);
        let leads = features.leads.as_ref().map(|leads| {
            let leads = leads.resolved(edited);
            Leads { side: if place.chosen { Side::Auto } else { leads.side }, ..leads }
        });
        let lead_target = if leads.as_ref().is_some_and(|l| l.entry.is_some() || l.exit.is_some()) {
            match edited {
                Some(edited) => Some(edited.location),
                None => provenance::lead_target(sourced, self.drawing, &mut self.work)?,
            }
        } else {
            None
        };
        let (contour, frame) = self.shape(index, &sourced.contour, &sourced.sources, &place)?;
        let film = contour.curves.clone();
        let segments = self.segments(&contour, sourced, &frame)?;
        let counterclockwise = contour.signed_area() >= 0.;
        let segments = leads::attached(
            segments,
            &contour.curves,
            leads.as_ref(),
            frame.closed,
            frame.hole,
            counterclockwise,
        );
        let item = order::Item {
            center: contour.bounds().map_or(Point::ORIGIN, |b| b.center()),
            circle: contour.is_circle(),
            level: place.level,
            around: place.around,
            sources: sourced.sources.clone(),
        };
        Ok((
            PreparedContour {
                sources: sourced.sources.clone(),
                lead_target,
                layer: contour.layer,
                closed: frame.closed,
                depth: place.depth,
                inner: place.inner,
                segments,
                film,
            },
            item,
        ))
    }

    fn shape(
        &mut self,
        index: usize,
        source: &Contour,
        sources: &[usize],
        place: &places::Place,
    ) -> Result<(Contour, joints::Frame)> {
        let closed = source.is_closed();
        let hole = place.inner;
        let features = self.machining(&source.layer, sources);
        let (kerf, direction, position) =
            (features.kerf, features.start.direction, features.start.position);
        let kerf = kerf
            .map(|kerf| Kerf { side: if place.chosen { Side::Auto } else { kerf.side }, ..kerf });
        let picked = features.start.spots.iter().find(|s| index == s.contour).map(|s| s.fraction);
        let mut contour = match (&kerf, closed) {
            (Some(kerf), true) => topology::compensated(source, kerf, hole)
                .map_err(|reason| Error::Contour { index, reason })?,
            (kerf, _) => {
                if kerf.is_some() {
                    self.warnings.push(format!(
                        "contour {index} is open, so it is cut without kerf compensation"
                    ));
                }
                source.clone()
            }
        };
        let reversed = shape::reverses(&contour, direction);
        if reversed {
            contour = contour.reversed();
        }
        let start = shape::start_fraction(&contour, position, picked, reversed);
        if start > 0. {
            contour = contour.started_at(start * contour.length());
        }
        Ok((contour, joints::Frame { closed, hole, reversed, start, contour: index }))
    }

    fn segments(
        &mut self,
        contour: &Contour,
        sourced: &bridge::Sourced,
        frame: &joints::Frame,
    ) -> Result<Vec<openlaser_core::toolpath::PreparedSegment>> {
        let features = self.machining(&contour.layer, &sourced.sources);
        let seam = features.seam;
        let mut segments =
            joints::split(contour, features.joints.as_ref(), features.cooling.as_ref(), frame)?;
        for segment in &mut segments {
            segment.source = provenance::interval(
                &segment.curve,
                &sourced.sources,
                self.drawing,
                &mut self.work,
            )?;
        }
        match shape::seamed(&segments, seam, frame.closed) {
            Ok(seamed) => segments = seamed,
            Err(reason) => self.warnings.push(format!("contour {}: {reason}", frame.contour)),
        }
        Ok(segments)
    }
}

/// A contour must have geometry, every curve must be sound, and each curve
/// must start where the one before ends.
fn validate(index: usize, contour: &Contour) -> Result<()> {
    let reason = if contour.curves.is_empty() {
        "has no geometry"
    } else if contour.curves.iter().any(|c| !c.is_valid()) {
        "has a degenerate curve"
    } else if !contour.is_continuous() {
        "is not continuous"
    } else {
        return Ok(());
    };
    Err(Error::Contour { index, reason: reason.into() })
}

/// Every feature value must make sense before any contour is touched.
fn check(features: &Features) -> Result<()> {
    if let Some(kerf) = &features.kerf
        && !(kerf.width.0.is_finite() && kerf.width.0 > 0.)
    {
        return Err(feature("kerf", "the width must be positive"));
    }
    if let Some(joints) = &features.joints {
        joints::check(joints)?;
    }
    if let Some(cooling) = &features.cooling {
        joints::check_cooling(cooling)?;
    }
    if let Some(leads) = &features.leads {
        leads::check(leads)?;
    }
    check_shape_features(features)
}

fn check_shape_features(features: &Features) -> Result<()> {
    if let Some(bridges) = &features.bridges
        && !(bridges.width.0.is_finite() && bridges.width.0 > 0.)
    {
        return Err(feature("bridges", "the width must be positive"));
    }
    if let openlaser_core::features::StartPosition::Manual(fraction) = features.start.position
        && !(0. ..=1.).contains(&fraction)
    {
        return Err(feature("start", "the position is a fraction from 0 to 1"));
    }
    joints::spots_ok("start", &features.start.spots)?;
    if let Seam::Gap(length) | Seam::Overcut(length) = features.seam
        && !(length.0.is_finite() && length.0 >= 0.)
    {
        return Err(feature("seam", "the length must not be negative"));
    }
    Ok(())
}
