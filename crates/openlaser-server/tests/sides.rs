// SPDX-License-Identifier: GPL-3.0-or-later
//! Which side of a contour is waste, through nesting, pasting and jobs of
//! several parts: the copies of a part are cut alike.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known offline fixtures")]
mod common;

use common::start;
use openlaser_core::LaserMode;
use openlaser_core::features::{ContourMachining, Features, Lead, LeadShape, Leads, Machining};
use openlaser_core::geometry::{Contour, Curve, Drawing, Transform};
use openlaser_core::grouping::Grouping;
use openlaser_core::nesting::{NestRotation, NestSettings};
use openlaser_core::units::{Degrees, Millimeters};
use openlaser_library::Id;
use openlaser_server::coordinator::{NewRecipe, Shared, Values};
use openlaser_server::document::PreviewContour;
use openlaser_server::nesting::{self, NestRequest, StockSource};
use openlaser_server::{Error, machine};

fn path(layer: &str, points: &[[f64; 2]]) -> Contour {
    Contour {
        layer: layer.into(),
        curves: points
            .windows(2)
            .map(|w| Curve::Line { start: w[0].into(), end: w[1].into() })
            .collect(),
    }
}

fn square(x: f64, y: f64, size: f64) -> Contour {
    path("Cut", &[[x, y], [x + size, y], [x + size, y + size], [x, y + size], [x, y]])
}

/// A plate whose outline is drawn in two pieces on two layers, with two
/// holes in it.
fn plate() -> Drawing {
    Drawing {
        contours: vec![
            path("Cut", &[[0., 40.], [0., 0.], [60., 0.], [60., 40.]]),
            path("Edge", &[[60., 40.], [0., 40.]]),
            square(8., 12., 16.),
            square(36., 12., 16.),
        ],
    }
}

fn leads() -> Leads {
    let lead = |length| Lead {
        shape: LeadShape::Line,
        length: Millimeters(length),
        radius: Millimeters(1.),
        angle: Degrees(45.),
    };
    Leads { entry: Some(lead(2.)), exit: Some(lead(1.)), ..Leads::default() }
}

/// The contours cut as outer ones, whatever the drawing says.
fn outer(contours: Vec<usize>) -> ContourMachining {
    ContourMachining { contours, own: vec![], machining: Machining::default(), inner: Some(false) }
}

/// Opens `drawing` with leads and a material.
async fn open(shared: &Shared, drawing: Drawing) -> Id {
    let mut c = shared.lock().await;
    let part = c.library.add_part("sides.dxf", b"sides fixture geometry", drawing).unwrap();
    let recipe = c
        .add_recipe(&NewRecipe {
            name: "Side steel".into(),
            laser: LaserMode::Fiber,
            thickness_mm: 1.,
            values: Values::Bank(1),
            gas: None,
        })
        .unwrap();
    c.open_part(&part.id).unwrap();
    c.set_recipe(&recipe.id).unwrap();
    c.set_features(Features { leads: Some(leads()), ..Features::default() }).unwrap();
    drop(c);
    machine::prepare(shared).await.unwrap();
    part.id
}

/// Nests `quantity` more of everything on one sheet and applies it.
async fn nest(shared: &Shared, quantity: u32) {
    let (contours, revision) = {
        let c = shared.lock().await;
        let placed = c.draft.as_ref().unwrap().current.placed.len();
        ((0..placed).collect(), c.document().draft_revision)
    };
    let request = NestRequest {
        contours,
        quantity,
        settings: NestSettings {
            remnant_clearance: 0.,
            spacing: 4.,
            margin: 4.,
            rotation: NestRotation::HalfTurn,
        },
        seconds: 1,
        stock: vec![StockSource::Sheet { width: 400., height: 300., count: 1 }],
        quantities: Vec::new(),
        common_edges: false,
    };
    let task = nesting::start(shared, revision, request).await.unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let view = nesting::status(shared, task.id).await.unwrap();
        if !view.running {
            assert!(view.error.is_none(), "{:?}", view.error);
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "nesting did not finish");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    nesting::apply(shared, task.id).await.unwrap();
}

/// The prepared contours, those of each drawing contour's copies together:
/// where it comes from in the part, and the contour.
async fn cuts(shared: &Shared) -> Vec<(usize, PreviewContour)> {
    let c = shared.lock().await;
    let draft = c.draft.as_ref().unwrap();
    let preview = draft.prepared.as_ref().unwrap().preview.clone();
    let source = |c: &PreviewContour| {
        c.sources.iter().map(|&i| draft.current.placed[i].source).min().unwrap()
    };
    let mut cuts: Vec<_> = preview.contours.iter().map(|c| (source(c), c.clone())).collect();
    cuts.sort_by_key(|(source, _)| *source);
    cuts
}

#[tokio::test]
async fn an_outline_in_pieces_nests_as_one_part_and_its_copies_are_alike() {
    let (_sim, shared) = start("sides-nest").await;
    open(&shared, plate()).await;
    // One hole is a part of its own, the operator says, before nesting.
    {
        let mut c = shared.lock().await;
        let mut features = c.draft.as_ref().unwrap().current.features.clone();
        features.contour_machining = vec![outer(vec![3])];
        c.set_features(features).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    nest(&shared, 3).await;
    {
        let c = shared.lock().await;
        let draft = c.draft.as_ref().unwrap();
        assert_eq!(draft.groups.len(), 3, "the plate counts once, whatever its outline is made of");
        assert_eq!(draft.current.placed.len(), 12);
        assert_eq!(draft.current.features.contour_machining.len(), 1);
        assert_eq!(draft.current.features.contour_machining[0].contours.len(), 3);
    }
    let cuts = cuts(&shared).await;
    assert_eq!(cuts.iter().map(|(s, _)| *s).collect::<Vec<_>>(), [0, 0, 0, 2, 2, 2, 3, 3, 3]);
    for (source, cut) in &cuts {
        assert!(cut.closed, "the pieces of the outline are one cut");
        assert_eq!(cut.inner, *source == 2, "{source}");
        assert_eq!(cut.sources.len(), if *source == 0 { 2 } else { 1 });
    }
    // The same contour is known on every copy, and told from the others.
    let matching: Vec<_> = cuts.iter().map(|(_, c)| c.matching_contour).collect();
    assert!(matching.iter().all(Option::is_some));
    for copies in matching.chunks(3) {
        assert!(copies.iter().all(|m| *m == copies[0]));
    }
    assert!(matching[0] != matching[3] && matching[3] != matching[6] && matching[0] != matching[6]);
    openlaser_server::shutdown(&shared).await.unwrap();
}

#[tokio::test]
async fn a_pasted_contour_keeps_the_side_chosen_for_it() {
    let (_sim, shared) = start("sides-paste").await;
    open(&shared, plate()).await;
    let apart = Transform([1., 0., 0., 1., 100., 0.]);
    let grouping = Grouping::default();
    {
        let mut c = shared.lock().await;
        let nothing = ContourMachining { inner: None, ..outer(vec![0]) };
        let refused = c.add_pasted(&[(2, apart)], &[], &grouping, &[nothing]);
        assert!(matches!(refused, Err(Error::Request(_))), "a selection that sets nothing");
        let whole: Vec<_> = (0..4).map(|i| (i, apart)).collect();
        c.add_pasted(&whole, &[], &grouping, &[outer(vec![2])]).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    let inner: Vec<_> = cuts(&shared).await.iter().map(|(s, c)| (*s, c.inner)).collect();
    let holes = [(2, true), (2, false), (3, true), (3, true)];
    assert_eq!(inner[..2], [(0, false), (0, false)]);
    let mut found = inner[2..].to_vec();
    found.sort_by_key(|&(source, inner)| (source, !inner));
    assert_eq!(found, holes);
    openlaser_server::shutdown(&shared).await.unwrap();
}

#[tokio::test]
async fn a_part_lying_in_the_hole_of_another_stays_a_part() {
    let (_sim, shared) = start("sides-hole").await;
    open(&shared, plate()).await;
    {
        let mut c = shared.lock().await;
        let small = Drawing { contours: vec![square(0., 0., 6.)] };
        let small = c.library.add_part("small.dxf", b"small fixture geometry", small).unwrap();
        c.add_parts(&[small.id]).unwrap();
        // Into the middle of the plate's first hole.
        let at = c.draft.as_ref().unwrap().current.placed[4].transform.0;
        let to = c.draft.as_ref().unwrap().current.placed[2].transform.0;
        let moved = Transform([1., 0., 0., 1., to[4] + 13. - at[4], to[5] + 17. - at[5]]);
        c.transform(&[4], Some(moved)).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    let inner: Vec<_> = cuts(&shared).await.iter().map(|(s, c)| (*s, c.inner)).collect();
    assert_eq!(inner, [(0, false), (2, true), (3, true), (4, false)]);
    openlaser_server::shutdown(&shared).await.unwrap();
}
