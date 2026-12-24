// SPDX-License-Identifier: GPL-3.0-or-later

//! Which side of a contour is waste: outside the outline of a part, and
//! inside everything cut out of it, whatever layers its edges are drawn on
//! and however deep it lies.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests build known drawings")]

use openlaser_core::features::{
    ContourMachining, CutOrder, Features, Kerf, Layer, LayerMode, Lead, LeadShape, Leads,
    Machining, OrderStrategy, Side, Spot, Start,
};
use openlaser_core::geometry::{Contour, Curve, Drawing, Point};
use openlaser_core::toolpath::{LeadRole, PreparedContour, Toolpath};
use openlaser_core::units::{Degrees, Millimeters};
use openlaser_prep::{groups, outlines, prepare};
use std::collections::BTreeMap;

fn path(layer: &str, points: &[[f64; 2]]) -> Contour {
    Contour {
        layer: layer.into(),
        curves: points
            .windows(2)
            .map(|p| Curve::Line { start: p[0].into(), end: p[1].into() })
            .collect(),
    }
}

fn square(layer: &str, center: [f64; 2], size: f64) -> Contour {
    let ([x, y], h) = (center, size / 2.);
    path(layer, &[[x - h, y - h], [x + h, y - h], [x + h, y + h], [x - h, y + h], [x - h, y - h]])
}

fn circle(layer: &str, center: [f64; 2], radius: f64) -> Contour {
    Contour { layer: layer.into(), curves: vec![Curve::circle(center.into(), radius)] }
}

/// A plate whose outline is drawn as four edges on two layers, one of them
/// the other way round, with two holes and a slit that stays open.
fn plate() -> Drawing {
    Drawing {
        contours: vec![
            path("Edge", &[[0., 0.], [100., 0.]]),
            square("Holes", [30., 40.], 20.),
            path("Side", &[[100., 80.], [100., 0.]]),
            circle("Holes", [70., 40.], 8.),
            path("Edge", &[[100., 80.], [0., 80.]]),
            path("Side", &[[0., 80.], [0., 0.]]),
            path("Holes", &[[20., 70.], [80., 70.]]),
        ],
    }
}

/// A ring with a disc in it, a square cut out of the disc, and an island
/// left in that square.
fn emblem() -> Drawing {
    Drawing {
        contours: vec![
            circle("0", [0., 0.], 50.),
            circle("0", [0., 0.], 40.),
            square("0", [0., 0.], 30.),
            circle("0", [0., 0.], 5.),
        ],
    }
}

fn machining() -> Features {
    let lead = Lead {
        shape: LeadShape::Line,
        length: Millimeters(3.),
        radius: Millimeters(1.),
        angle: Degrees(45.),
    };
    Features {
        leads: Some(Leads {
            entry: Some(lead),
            exit: Some(lead),
            side: Side::Auto,
            closed_only: false,
            clearance: None,
            overrides: Vec::new(),
        }),
        kerf: Some(Kerf { width: Millimeters(0.2), side: Side::Auto }),
        ..Features::default()
    }
}

fn of(toolpath: &Toolpath, source: usize) -> &PreparedContour {
    toolpath.contours.iter().find(|c| c.sources.contains(&source)).unwrap()
}

fn sources(toolpath: &Toolpath) -> Vec<Vec<usize>> {
    toolpath.contours.iter().map(|c| c.sources.clone()).collect()
}

/// Whether the cut lies inside the shape as drawn, by its kerf, and both of
/// its leads begin and end there too.
fn waste_inside(prepared: &PreparedContour, drawn: &Contour) -> bool {
    let cut = Contour {
        layer: String::new(),
        curves: prepared
            .segments
            .iter()
            .filter(|s| s.process.lead.is_none())
            .map(|s| s.curve)
            .collect(),
    };
    let smaller = cut.signed_area().abs() < drawn.signed_area().abs();
    let bounds = drawn.bounds().unwrap();
    // How far out from the middle, one being the edge of a square or circle.
    let away = |p: Point| {
        let d = p - bounds.center();
        (d.x / bounds.width()).abs().max((d.y / bounds.height()).abs())
    };
    for role in [LeadRole::Entry, LeadRole::Exit] {
        let lead: Vec<Curve> = prepared
            .segments
            .iter()
            .filter(|s| s.process.lead == Some(role))
            .map(|s| s.curve)
            .collect();
        let (free, met) = match role {
            LeadRole::Entry => (lead[0].start(), lead[lead.len() - 1].end()),
            LeadRole::Exit => (lead[lead.len() - 1].end(), lead[0].start()),
        };
        assert_eq!(away(free) < away(met), smaller, "a lead on the other side than the kerf");
    }
    smaller
}

/// An outline drawn in pieces on more than one layer is one closed cut,
/// and what lies inside is cut out of the part, before it.
#[test]
fn an_outline_drawn_on_several_layers_is_one_cut_round_its_holes() {
    let drawing = plate();
    let found = outlines(&drawing.contours);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pieces, [0, 2, 4, 5]);
    assert_eq!(found[0].contour.layer, "Edge", "most of it is drawn there");
    assert!((found[0].contour.signed_area().abs() - 8000.).abs() < 1e-9);
    assert_eq!(groups(&drawing.contours), vec![vec![0, 1, 2, 3, 4, 5, 6]]);

    let toolpath = prepare(&drawing, &machining()).unwrap();
    assert_eq!(sources(&toolpath), [vec![1], vec![3], vec![6], vec![0, 2, 4, 5]]);
    let edge = of(&toolpath, 0);
    assert!(edge.closed && !edge.inner && edge.depth == 0);
    assert!(!waste_inside(edge, &found[0].contour));
    for hole in [1, 3] {
        let cut = of(&toolpath, hole);
        assert!(cut.inner && cut.depth == 1);
        assert!(waste_inside(cut, &drawing.contours[hole]));
    }
}

/// Lines that only touch, or are drawn twice, make no outline.
#[test]
fn lines_that_enclose_nothing_stay_what_they_are() {
    let lines = [
        path("A", &[[0., 0.], [50., 0.], [50., 30.]]),
        path("B", &[[50., 30.], [50., 0.], [0., 0.]]),
        path("A", &[[100., 0.], [150., 0.]]),
        path("B", &[[150., 0.], [150., 40.]]),
    ];
    assert!(outlines(&lines).is_empty());
    assert_eq!(groups(&lines).len(), 4);
    let toolpath = prepare(&Drawing { contours: lines.to_vec() }, &Features::default()).unwrap();
    assert!(toolpath.contours.iter().all(|c| !c.closed && !c.inner));
}

/// Edges cut under different recipes, or not cut at all, stay apart; the
/// holes are holes all the same, and still come first.
#[test]
fn edges_cut_in_different_ways_still_enclose_the_holes() {
    let drawing = plate();
    let other = BTreeMap::from([("Side".to_owned(), 0)]);
    let mark = Layer { name: "Side".into(), mode: LayerMode::Mark, color: None, machining: None };
    for (features, pieces) in [
        (Features { layer_recipes: other, ..machining() }, vec![0, 2, 4, 5]),
        (Features { skip_layers: vec!["Side".into()], ..machining() }, vec![0, 4]),
        (Features { layers: vec![mark], ..machining() }, vec![0, 4]),
    ] {
        let toolpath = prepare(&drawing, &features).unwrap();
        let place = |source: usize| {
            toolpath.contours.iter().position(|c| c.sources == [source]).expect("cut on its own")
        };
        for hole in [1, 3] {
            assert!(toolpath.contours[place(hole)].inner);
            assert!(waste_inside(&toolpath.contours[place(hole)], &drawing.contours[hole]));
        }
        for piece in pieces {
            assert!(!toolpath.contours[place(piece)].closed);
            assert!([1, 3, 6].iter().all(|&inside| place(inside) < place(piece)));
        }
    }
    // The same recipe on both layers is no reason to keep them apart.
    let same = BTreeMap::from([("Side".to_owned(), 3), ("Edge".to_owned(), 3)]);
    let toolpath = prepare(&drawing, &Features { layer_recipes: same, ..machining() }).unwrap();
    assert_eq!(of(&toolpath, 0).sources, [0, 2, 4, 5]);
}

/// A place picked on one edge stays where it is once the edges are one;
/// places on two of them leave the edges as drawn.
#[test]
fn a_start_picked_on_one_edge_is_kept() {
    let start = |contours: &[usize]| Features {
        start: Start {
            spots: contours.iter().map(|&contour| Spot { contour, fraction: 0.5 }).collect(),
            ..Start::default()
        },
        ..Features::default()
    };
    let toolpath = prepare(&plate(), &start(&[2])).unwrap();
    let edge = of(&toolpath, 2);
    assert_eq!(edge.sources, [0, 2, 4, 5]);
    assert!(edge.segments[0].curve.start().distance(Point::new(100., 40.)) < 1e-9);
    let toolpath = prepare(&plate(), &start(&[0, 2])).unwrap();
    assert_eq!(of(&toolpath, 2).sources, [2]);
}

/// Letters on a disc inside a ring are cut out of the disc: inside one part
/// only the outermost contour is an outline. Another part laid into a hole
/// is one again.
#[test]
fn everything_inside_one_part_is_cut_out_of_it() {
    let drawing = emblem();
    let toolpath = prepare(&drawing, &machining()).unwrap();
    assert_eq!(sources(&toolpath), [[3], [2], [1], [0]]);
    for source in 0..4 {
        let cut = of(&toolpath, source);
        assert_eq!(cut.depth, source);
        assert_eq!(cut.inner, source > 0);
        assert_eq!(waste_inside(cut, &drawing.contours[source]), source > 0);
    }
    let nested = Features { parts: vec![0, 0, 1, 1], ..machining() };
    let toolpath = prepare(&drawing, &nested).unwrap();
    let inner: Vec<bool> = (0..4).map(|source| of(&toolpath, source).inner).collect();
    assert_eq!(inner, [false, true, false, true]);
    assert!(!waste_inside(of(&toolpath, 2), &drawing.contours[2]));
}

/// The operator's word on a contour counts, and what lies inside it follows.
#[test]
fn a_contour_can_be_turned_into_an_outline_and_back() {
    let drawing = emblem();
    let set = |contours: Vec<usize>, inner| ContourMachining {
        contours,
        own: Vec::new(),
        machining: Machining::default(),
        inner: Some(inner),
    };
    let sides = |contour_machining| {
        let toolpath = prepare(&drawing, &Features { contour_machining, ..machining() }).unwrap();
        let mut sides = [false; 4];
        for (source, side) in sides.iter_mut().enumerate() {
            *side = of(&toolpath, source).inner;
            assert_eq!(waste_inside(of(&toolpath, source), &drawing.contours[source]), *side);
        }
        sides
    };
    assert_eq!(sides(vec![set(vec![1], false)]), [false, false, true, true]);
    assert_eq!(sides(vec![set(vec![3], false)]), [false, true, true, false]);
    assert_eq!(sides(vec![set(vec![0], true), set(vec![2], false)]), [true, true, false, true]);
    // It also counts where the leads and the kerf are set to one side.
    let mut fixed = machining();
    fixed.leads.as_mut().unwrap().side = Side::Outside;
    fixed.kerf.as_mut().unwrap().side = Side::Outside;
    fixed.contour_machining = vec![set(vec![1], true)];
    let toolpath = prepare(&drawing, &fixed).unwrap();
    let inside: Vec<bool> =
        (0..4).map(|i| waste_inside(of(&toolpath, i), &drawing.contours[i])).collect();
    assert_eq!(inside, [false, true, false, false]);
}

/// What an engraved area leaves out still alternates with the depth.
#[test]
fn marks_alternate_with_the_depth() {
    let mark = Layer { name: "0".into(), mode: LayerMode::Mark, color: None, machining: None };
    let toolpath =
        prepare(&emblem(), &Features { layers: vec![mark], ..Features::default() }).unwrap();
    let inner: Vec<bool> = (0..4).map(|source| of(&toolpath, source).inner).collect();
    assert_eq!(inner, [false, true, false, true]);
}

/// No outline is cut before what lies inside it, open cuts included, unless
/// the order is picked by hand.
#[test]
fn outlines_come_last_unless_picked_otherwise() {
    let drawing = Drawing {
        contours: vec![
            square("0", [0., 0.], 40.),
            path("0", &[[-10., 0.], [10., 0.]]),
            circle("0", [0., 10.], 4.),
            path("0", &[[-20., -30.], [20., -30.]]),
        ],
    };
    let ordered = |strategy, inner_first| {
        let order = CutOrder { strategy, inner_first, ..CutOrder::default() };
        let toolpath = prepare(&drawing, &Features { order, ..Features::default() }).unwrap();
        (sources(&toolpath).concat(), toolpath.warnings.len())
    };
    for strategy in [OrderStrategy::AsDrawn, OrderStrategy::BottomToTop, OrderStrategy::Nearest] {
        let (order, warnings) = ordered(strategy, false);
        let place = |source| order.iter().position(|&s| s == source).unwrap();
        assert!(place(1) < place(0) && place(2) < place(0), "{order:?}");
        assert_eq!(warnings, 0);
    }
    // A picked one stays as it is, with a word about what it does.
    let picked = |order: &[usize]| OrderStrategy::Manual(order.to_vec());
    assert_eq!(ordered(picked(&[0, 3, 2, 1]), false), (vec![0, 3, 2, 1], 1));
    assert_eq!(ordered(picked(&[2, 1, 0, 3]), false), (vec![2, 1, 0, 3], 0));
    assert_eq!(ordered(picked(&[0, 3, 2, 1]), true), (vec![2, 1, 0, 3], 0));
}
