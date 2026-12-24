// SPDX-License-Identifier: GPL-3.0-or-later
//! Physical quantity, exact-curve preservation, grain and container acceptance.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known geometry fixtures")]

use openlaser_core::geometry::{Contour, Curve, Point, Transform};
use openlaser_core::nesting::{NestRotation, NestSettings, NestStock, Nesting};
use openlaser_nest::{Item, Request, Sheet, SheetLimit, nest};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn shape(points: &[[f64; 2]]) -> Contour {
    Contour {
        layer: "Cut".into(),
        curves: (0..points.len())
            .map(|i| Curve::Line {
                start: points[i].into(),
                end: points[(i + 1) % points.len()].into(),
            })
            .collect(),
    }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Contour {
    shape(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

/// The request's own stock, as many times as needed.
fn repeated(input: &Request) -> Vec<Sheet> {
    vec![Sheet {
        stock: input.stock.clone(),
        cutouts: input.cutouts.clone(),
        rectangular: input.rectangular,
        margin: input.settings.margin,
        count: None,
    }]
}

#[test]
fn remnant_overflow_uses_fresh_stock_and_preserves_every_copy() {
    let mut input = request();
    input.stock = rect(0., 0., 100., 60.);
    input.cutouts = vec![rect(0., 0., 75., 60.)];
    input.rectangular = false;
    input.items =
        vec![Item { contours: vec![rect(0., 0., 15., 15.)], leads: Vec::new(), quantity: 16 }];
    input.settings = NestSettings {
        remnant_clearance: 0.,
        spacing: 2.,
        margin: 1.,
        rotation: NestRotation::Fixed,
    };
    input.time_limit = Duration::from_secs(5);
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &[
            Sheet { count: Some(1), ..repeated(&input).remove(0) },
            Sheet {
                stock: input.stock.clone(),
                cutouts: Vec::new(),
                rectangular: true,
                margin: input.settings.margin,
                count: None,
            },
        ],
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(sheets.len() > 1);
    assert_eq!(sheets[0].sheet, 0);
    assert!(sheets.iter().skip(1).all(|s| s.sheet == 1));
    assert!(sheets[0].layout.placements.len() < 4);
    assert_eq!(sheets.iter().map(|s| s.layout.placements.len()).sum::<usize>(), 16);
    for sheet in &sheets {
        for placement in &sheet.layout.placements {
            let moved = placement.transform.contour(&input.items[0].contours[0]);
            let bounds = moved.bounds().unwrap();
            assert!(
                bounds.min.x >= 1.
                    && bounds.max.x <= 99.
                    && bounds.min.y >= 1.
                    && bounds.max.y <= 59.
            );
            if sheet.sheet == 0 {
                assert!(bounds.min.x > 76.);
            }
        }
    }
    assert!(
        sheets.iter().skip(1).flat_map(|s| &s.layout.placements).any(|p| p
            .transform
            .contour(&input.items[0].contours[0])
            .bounds()
            .unwrap()
            .min
            .x
            < 70.)
    );
}

#[test]
fn cutout_checks_reject_crossing_covering_and_nearby_paths() {
    let stock = rect(0., 0., 100., 100.);
    let cutouts = vec![rect(40., 40., 20., 20.)];
    assert!(
        openlaser_nest::check_region(&stock, &cutouts, &[rect(30., 30., 40., 40.)], 1.).is_err()
    );
    let cross = Contour {
        layer: "Lead".into(),
        curves: vec![Curve::Line { start: Point::new(20., 50.), end: Point::new(80., 50.) }],
    };
    assert!(openlaser_nest::check_region(&stock, &cutouts, &[cross], 1.).is_err());
    assert!(
        openlaser_nest::check_region(&stock, &cutouts, &[rect(30., 45., 9.5, 10.)], 1.).is_err()
    );
    openlaser_nest::check_region(&stock, &cutouts, &[rect(5., 5., 25., 25.)], 1.).unwrap();
}

#[test]
fn manual_remnant_alignment_adds_clearance_to_cutouts_and_edges_only_on_remnants() {
    let outline = rect(0., 0., 100., 100.);
    let cutouts = vec![rect(40., 40., 20., 20.)];
    let mut nesting = Nesting {
        stock: NestStock::Remnant {
            reference: "fixture".into(),
            name: "Remainder".into(),
            outline: outline.clone(),
            cutouts: cutouts.clone(),
            clearance: 4.,
        },
        settings: NestSettings { margin: 3., remnant_clearance: 10., ..NestSettings::default() },
    };
    assert!((nesting.margin() - 14.).abs() < f64::EPSILON);
    for nearby in [rect(8., 15., 8., 8.), rect(25., 44., 6., 6.)] {
        openlaser_nest::check_region(&outline, &cutouts, std::slice::from_ref(&nearby), 4.)
            .unwrap();
        assert!(
            openlaser_nest::check_region(&outline, &cutouts, &[nearby], nesting.margin()).is_err()
        );
    }
    openlaser_nest::check_region(&outline, &cutouts, &[rect(16., 16., 8., 8.)], nesting.margin())
        .unwrap();
    nesting.stock = NestStock::Rectangle { bounds: outline.bounds().unwrap() };
    assert!(
        (nesting.margin() - 3.).abs() < f64::EPSILON,
        "fresh stock has no remnant alignment allowance"
    );
}
fn request() -> Request {
    Request {
        cutouts: Vec::new(),
        stock: rect(100., 50., 180., 100.),
        rectangular: true,
        items: vec![Item {
            contours: vec![
                rect(10., 20., 35., 20.),
                Contour {
                    layer: "Hole".into(),
                    curves: vec![Curve::Arc {
                        center: Point::new(20., 30.),
                        radius: 3.,
                        start_angle: 0.,
                        sweep: std::f64::consts::TAU,
                    }],
                },
            ],
            leads: Vec::new(),
            quantity: 6,
        }],
        settings: NestSettings {
            remnant_clearance: 0.,
            spacing: 4.,
            margin: 2.,
            rotation: NestRotation::HalfTurn,
        },
        machining_clearance: 0.,
        sheet_limit: SheetLimit { contours: 5000, curves: 100_000 },
        time_limit: Duration::from_millis(1500),
        seed: 11,
    }
}

/// A sheet is full at the preparation limit even with room to spare, so the
/// copies spread over more sheets; one sheet alone refuses them outright.
#[test]
fn copies_beyond_the_preparation_limit_start_a_new_sheet() {
    let mut input = request();
    input.items =
        vec![Item { contours: vec![rect(0., 0., 10., 10.)], leads: Vec::new(), quantity: 5 }];
    input.sheet_limit = SheetLimit { contours: 2, curves: 100_000 };
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    let counts: Vec<_> = sheets.iter().map(|s| s.layout.placements.len()).collect();
    assert_eq!(counts, [2, 2, 1]);
    assert!(nest(&input, &AtomicBool::new(false), |_, _| {}).is_err());
    input.sheet_limit = SheetLimit { contours: 5000, curves: 7 };
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(sheets.iter().all(|s| s.layout.placements.len() == 1), "4 lines per copy, 7 per sheet");
    input.sheet_limit = SheetLimit { contours: 5000, curves: 3 };
    assert!(
        openlaser_nest::nest_sheets(
            &input,
            &repeated(&input),
            &AtomicBool::new(false),
            |_, _| {},
            |_, _| {}
        )
        .is_err()
    );
}

/// Compaction starts from the first fit's own width, so identical
/// rectangles end at least as tight as the first fit packs them: two
/// columns at most on a sheet taller than five of them.
#[test]
fn compaction_never_loosens_the_first_fit() {
    let mut input = request();
    input.stock = rect(0., 0., 600., 400.);
    input.items =
        vec![Item { contours: vec![rect(0., 0., 120., 70.)], leads: Vec::new(), quantity: 8 }];
    input.settings = NestSettings {
        spacing: 3.,
        margin: 3.,
        remnant_clearance: 0.,
        rotation: NestRotation::Any,
    };
    input.time_limit = Duration::from_secs(2);
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    assert_eq!(sheets.len(), 1);
    let right = sheets[0]
        .layout
        .placements
        .iter()
        .map(|p| p.transform.contour(&input.items[0].contours[0]).bounds().unwrap().max.x)
        .fold(f64::MIN, f64::max);
    assert!(right <= 3. + 120. + 3. + 120. + 1., "the copies reach x = {right}");
}

/// A sheet whose parts stand in one column cannot compact past its widest
/// part; the search keeps the first fit instead of failing.
#[test]
fn a_single_column_sheet_keeps_its_first_fit() {
    let mut input = request();
    input.stock = rect(0., 0., 120., 80.);
    input.items = vec![
        Item { contours: vec![rect(0., 0., 40., 20.)], leads: Vec::new(), quantity: 1 },
        Item { contours: vec![rect(0., 0., 30., 30.)], leads: Vec::new(), quantity: 1 },
    ];
    input.settings = NestSettings {
        spacing: 3.,
        margin: 3.,
        remnant_clearance: 0.,
        rotation: NestRotation::Fixed,
    };
    input.time_limit = Duration::from_secs(2);
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    assert_eq!(sheets.iter().map(|s| s.layout.placements.len()).sum::<usize>(), 2);
}

/// A running search shows its sheets as they fill and compact, every copy
/// inside the stock and clear of the others, never more copies than asked.
#[test]
fn a_running_search_shows_each_sheet_as_it_stands() {
    let mut input = request();
    input.items = vec![
        Item { contours: vec![rect(0., 0., 20., 12.)], leads: Vec::new(), quantity: 28 },
        Item { contours: vec![rect(0., 0., 37., 23.)], leads: Vec::new(), quantity: 2 },
    ];
    input.time_limit = Duration::from_secs(3);
    let shown = std::sync::Mutex::new(Vec::new());
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |s, changed| {
            assert!(changed < s.len());
            shown.lock().unwrap().push((std::time::Instant::now(), s.to_vec()));
        },
    )
    .unwrap();
    let shown = shown.into_inner().unwrap();
    assert!(shown.len() > 1, "shown {} times", shown.len());
    for pair in shown.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= openlaser_nest::LIVE_INTERVAL);
    }
    let stock = input.stock.bounds().unwrap();
    for (_, sheets) in &shown {
        assert!(sheets.iter().map(|s| s.layout.placements.len()).sum::<usize>() <= 30);
        for sheet in sheets {
            let copies: Vec<_> = sheet
                .layout
                .placements
                .iter()
                .map(|p| p.transform.contour(&input.items[p.item].contours[0]).bounds().unwrap())
                .collect();
            for (i, a) in copies.iter().enumerate() {
                assert!(a.min.x >= stock.min.x - 1e-6 && a.max.x <= stock.max.x + 1e-6);
                assert!(a.min.y >= stock.min.y - 1e-6 && a.max.y <= stock.max.y + 1e-6);
                for b in &copies[i + 1..] {
                    let apart = a.max.x <= b.min.x + 1e-6
                        || b.max.x <= a.min.x + 1e-6
                        || a.max.y <= b.min.y + 1e-6
                        || b.max.y <= a.min.y + 1e-6;
                    assert!(apart, "shown copies overlap: {a:?} {b:?}");
                }
            }
        }
    }
    assert_eq!(sheets.iter().map(|s| s.layout.placements.len()).sum::<usize>(), 30);
}

#[test]
fn complete_rectangle_preserves_holes_arcs_and_grain() {
    let input = request();
    let original = input.items[0].contours.clone();
    let result = nest(&input, &AtomicBool::new(false), |_, _| {}).unwrap();
    assert_eq!(result.placements.len(), 6);
    assert!(result.coverage > 0. && result.coverage < 1.);
    for p in &result.placements {
        let [_, b, c, _, _, _] = p.transform.0;
        assert!(b.abs() < 1e-6 && c.abs() < 1e-6);
        assert!(matches!(p.transform.contour(&original[1]).curves[0], Curve::Arc { .. }));
        let moved: Vec<_> = original.iter().map(|c| p.transform.contour(c)).collect();
        openlaser_nest::check_inside(&input.stock, &moved, 2.).unwrap();
    }
    // Independent f64 distances for the rectangular outside edges, not the
    // optimizer's own collision result. Parallel grain makes them axis-aligned.
    for (i, a) in result.placements.iter().enumerate() {
        let a = a.transform.contour(&original[0]).bounds().unwrap();
        for b in &result.placements[i + 1..] {
            let b = b.transform.contour(&original[0]).bounds().unwrap();
            let dx = (a.min.x - b.max.x).max(b.min.x - a.max.x).max(0.);
            let dy = (a.min.y - b.max.y).max(b.min.y - a.max.y).max(0.);
            assert!(dx.hypot(dy) >= input.settings.spacing - 1e-6);
        }
    }
    assert_eq!(input.items[0].contours, original);
}

#[test]
fn concave_stock_is_used_as_an_outline() {
    let mut input = request();
    input.stock = shape(&[[0., 0.], [100., 0.], [100., 35.], [35., 35.], [35., 100.], [0., 100.]]);
    input.rectangular = false;
    input.items =
        vec![Item { contours: vec![rect(0., 0., 20., 20.)], leads: Vec::new(), quantity: 4 }];
    let result = nest(&input, &AtomicBool::new(false), |_, _| {}).unwrap();
    assert_eq!(result.placements.len(), 4);
    for p in result.placements {
        let bounds = p.transform.contour(&input.items[0].contours[0]).bounds().unwrap();
        assert!(bounds.max.x <= 35. || bounds.max.y <= 35.);
    }
}

#[test]
fn a_finished_layout_can_be_nested_again_with_individual_parts() {
    let mut input = request();
    input.items[0].quantity = 25;
    input.stock = rect(-100., -100., 1371., 971.);
    input.time_limit = Duration::from_secs(2);
    let first = nest(&input, &AtomicBool::new(false), |_, _| {}).unwrap();
    input.items = first
        .placements
        .iter()
        .map(|p| Item {
            contours: input.items[p.item].contours.iter().map(|c| p.transform.contour(c)).collect(),
            leads: Vec::new(),
            quantity: 1,
        })
        .collect();
    let before = input.items.iter().map(|i| i.contours.clone()).collect::<Vec<_>>();
    input.time_limit = Duration::from_millis(500);
    let second = nest(&input, &AtomicBool::new(false), |_, _| {}).unwrap();
    assert_eq!(second.placements.len(), 25);
    for p in &second.placements {
        assert!(p.transform.0[1].abs() < 1e-15);
        assert!(p.transform.0[2].abs() < 1e-15);
    }
    assert_eq!(input.items.iter().map(|i| i.contours.clone()).collect::<Vec<_>>(), before);
}

#[test]
fn impossible_and_cancelled_searches_return_no_partial_solution() {
    let mut input = request();
    input.stock = rect(0., 0., 5., 5.);
    input.time_limit = Duration::from_millis(20);
    assert!(
        nest(&input, &AtomicBool::new(false), |_, _| {})
            .unwrap_err()
            .message
            .contains("no complete layout")
    );
    assert!(
        nest(&request(), &AtomicBool::new(true), |_, _| {})
            .unwrap_err()
            .message
            .contains("cancelled")
    );
}

#[test]
fn quantities_cannot_overflow_and_containment_requires_a_valid_margin() {
    let mut input = request();
    input.items[0].quantity = usize::MAX;
    input.items.push(Item {
        contours: input.items[0].contours.clone(),
        leads: Vec::new(),
        quantity: 1,
    });
    assert!(
        nest(&input, &AtomicBool::new(false), |_, _| {})
            .unwrap_err()
            .to_string()
            .contains("1 and 500")
    );
    let stock = rect(0., 0., 100., 100.);
    let path = rect(10., 10., 10., 10.);
    let compiled = [[10., 10.], [20., 10.]];
    for margin in [f64::NAN, f64::INFINITY, -1.] {
        assert!(openlaser_nest::check_inside(&stock, std::slice::from_ref(&path), margin).is_err());
        assert!(openlaser_nest::check_polylines(&stock, [compiled.as_slice()], margin).is_err());
    }
}

/// Rows fill a sheet right to its margin. The controller's path strays a
/// hundredth of a millimetre from the drawn one and must still pass there.
#[test]
fn a_compiled_path_may_stray_a_little_from_a_part_at_the_margin() {
    let stock = rect(0., 0., 100., 100.);
    let compiled = |x: f64, margin: f64| {
        let line = [[x, 10.], [x, 90.]];
        openlaser_nest::check_polylines(&stock, [line.as_slice()], margin).is_ok()
    };
    for (margin, at) in [(4., 3.961), (0., 0.011)] {
        openlaser_nest::check_inside(&stock, &[rect(at, 10., 20., 80.)], margin).unwrap();
        assert!(compiled(at, margin) && compiled(at - 0.011, margin), "{margin}");
        assert!(!compiled(at - 0.05, margin), "{margin}");
    }
}

#[test]
fn concave_crossing_is_rejected_even_when_segment_ends_are_inside() {
    let stock = shape(&[[0., 0.], [100., 0.], [100., 30.], [30., 30.], [30., 100.], [0., 100.]]);
    let diagonal = Contour {
        layer: String::new(),
        curves: vec![Curve::Line { start: Point::new(15., 80.), end: Point::new(80., 15.) }],
    };
    assert!(openlaser_nest::check_inside(&stock, &[diagonal], 0.).is_err());
}

/// Earlier sheets fill first; a part too big for a remnant goes on the next
/// kind; counts are kept, and running out says how many parts fit.
#[test]
fn chosen_sheets_fill_in_order_within_their_counts() {
    let mut input = request();
    input.items = vec![
        Item { contours: vec![rect(0., 0., 70., 40.)], leads: Vec::new(), quantity: 1 },
        Item { contours: vec![rect(0., 0., 15., 15.)], leads: Vec::new(), quantity: 3 },
    ];
    input.settings.rotation = NestRotation::Fixed;
    input.settings.spacing = 1.;
    input.settings.margin = 1.;
    input.time_limit = Duration::from_secs(5);
    let remnant = Sheet {
        stock: rect(0., 0., 40., 40.),
        cutouts: Vec::new(),
        rectangular: true,
        margin: 1.,
        count: Some(1),
    };
    let full = Sheet {
        stock: rect(0., 0., 100., 60.),
        cutouts: Vec::new(),
        rectangular: true,
        margin: 1.,
        count: Some(1),
    };
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &[remnant.clone(), full.clone()],
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    let on = |kind: usize| {
        sheets.iter().filter(|s| s.sheet == kind).map(|s| s.layout.placements.len()).sum::<usize>()
    };
    // The large part cannot go on the remnant; the small ones fill it first.
    assert_eq!(on(0), 3);
    assert_eq!(on(1), 1);

    input.items[1].quantity = 40;
    let error = openlaser_nest::nest_sheets(
        &input,
        &[remnant, full],
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap_err();
    assert!(error.sheets_full, "{}", error.message);
}

/// Every copy's extent after its placement.
fn extents(sheet: &openlaser_nest::SheetSolution, item: &Item) -> Vec<[f64; 4]> {
    sheet
        .layout
        .placements
        .iter()
        .map(|p| {
            let b = item
                .contours
                .iter()
                .filter_map(|c| p.transform.contour(c).bounds())
                .reduce(openlaser_core::geometry::Bounds::union)
                .unwrap();
            [b.min.x, b.min.y, b.max.x, b.max.y]
        })
        .collect()
}

fn overlapping(boxes: &[[f64; 4]]) -> bool {
    let mut sorted = boxes.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
    sorted.iter().enumerate().any(|(i, a)| {
        sorted[i + 1..]
            .iter()
            .take_while(|b| b[0] < a[2] - 1e-9)
            .any(|b| b[1] < a[3] - 1e-9 && a[1] < b[3] - 1e-9)
    })
}

/// Thousands of small parts are laid out in a grid at once rather than
/// searched copy by copy; at zero spacing they touch edge to edge.
#[test]
fn thousands_of_copies_touch_in_a_grid_at_zero_spacing() {
    let mut input = request();
    input.stock = rect(0., 0., 1250., 625.);
    let item = Item { contours: vec![rect(30., 40., 20., 10.)], leads: Vec::new(), quantity: 3000 };
    input.items = vec![item.clone()];
    input.settings = NestSettings {
        remnant_clearance: 0.,
        spacing: 0.,
        margin: 5.,
        rotation: NestRotation::Fixed,
    };
    let started = std::time::Instant::now();
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    // 61 columns of 20 mm and 61 rows of 10 mm fit within the 5 mm margin.
    assert_eq!(sheets.len(), 1);
    let boxes = extents(&sheets[0], &item);
    assert_eq!(boxes.len(), 3000);
    assert!(!overlapping(&boxes));
    let touching = boxes
        .iter()
        .filter(|a| boxes.iter().any(|b| (b[0] - a[2]).abs() < 1e-9 && (b[1] - a[1]).abs() < 1e-9))
        .count();
    assert!(touching > 2500, "{touching} copies touch their right neighbour");
    // Within the margin, to a twentieth of a millimetre.
    let edge = 5. - 0.05;
    assert!(boxes.iter().all(|b| b[0] >= edge && b[1] >= edge));
    assert!(boxes.iter().all(|b| b[2] <= 1250. - edge && b[3] <= 625. - edge));
    // A part-filled sheet fills columns from its start.
    assert!(boxes.iter().all(|b| b[2] <= 5.1 + 50. * 20.), "3000 copies take 50 columns");
}

/// More copies than a sheet holds fill whole sheets with grids, and a
/// rest small enough for a search shares its sheet with the other parts.
#[test]
fn grids_fill_whole_sheets_and_the_rest_is_searched_with_other_parts() {
    let mut input = request();
    input.stock = rect(0., 0., 211., 111.);
    let small = Item { contours: vec![rect(0., 0., 20., 10.)], leads: Vec::new(), quantity: 190 };
    let other = Item { contours: vec![rect(0., 0., 30., 30.)], leads: Vec::new(), quantity: 1 };
    input.items = vec![small.clone(), other];
    input.settings = NestSettings {
        remnant_clearance: 0.,
        spacing: 2.,
        margin: 2.,
        rotation: NestRotation::Fixed,
    };
    input.time_limit = Duration::from_secs(5);
    let shown = std::sync::Mutex::new(0usize);
    let sheets = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |s, _| *shown.lock().unwrap() = s.len(),
    )
    .unwrap();
    assert!(*shown.lock().unwrap() >= 1);
    // Within the 2 mm margin, (207 + 2) / 22 = 9 columns and (107 + 2) / 12 = 9 rows.
    let counts: Vec<_> = sheets.iter().map(|s| s.layout.placements.len()).collect();
    assert_eq!(counts[..2], [81, 81]);
    let rest: Vec<_> = sheets[2..].iter().flat_map(|s| &s.layout.placements).collect();
    assert_eq!(rest.iter().filter(|p| p.item == 0).count(), 28);
    assert_eq!(rest.iter().filter(|p| p.item == 1).count(), 1);
    for sheet in &sheets[..2] {
        let boxes = extents(sheet, &small);
        assert!(!overlapping(&boxes));
    }
    // Two sheets only, and the rest finds none.
    let limited = Sheet { count: Some(2), ..repeated(&input).remove(0) };
    let error = openlaser_nest::nest_sheets(
        &input,
        &[limited],
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap_err();
    assert!(error.sheets_full, "{}", error.message);
}

/// Copies beyond what a search places need a sheet a grid fits on.
#[test]
fn many_copies_need_a_plain_rectangular_sheet() {
    let mut input = request();
    input.items =
        vec![Item { contours: vec![rect(0., 0., 5., 5.)], leads: Vec::new(), quantity: 600 }];
    input.rectangular = false;
    let error = openlaser_nest::nest_sheets(
        &input,
        &repeated(&input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap_err();
    assert!(error.message.contains("rectangular sheet"), "{}", error.message);
}

#[test]
fn a_zero_length_path_piece_is_checked_where_it_lies() {
    let stock = rect(0., 0., 100., 100.);
    let dot = |x: f64| Contour {
        layer: "Lead".into(),
        curves: vec![
            Curve::Line { start: Point::new(10., 10.), end: Point::new(x, 10.) },
            Curve::Line { start: Point::new(x, 10.), end: Point::new(x, 10.) },
        ],
    };
    openlaser_nest::check_region(&stock, &[], &[dot(20.)], 1.).unwrap();
    assert!(openlaser_nest::check_region(&stock, &[], &[dot(99.5)], 1.).is_err());
}

/// Points along a path, close enough to measure distances by.
fn trace(contour: &Contour) -> Vec<Point> {
    contour.curves.iter().flat_map(|c| (0..=24).map(|i| c.point(f64::from(i) / 24.))).collect()
}

fn to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0. {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0., 1.)
    } else {
        0.
    };
    p.distance(Point::new(a.x + t * dx, a.y + t * dy))
}

fn gap(a: &[Point], b: &[Point]) -> f64 {
    let one = |a: &[Point], b: &[Point]| {
        a.iter()
            .flat_map(|p| b.windows(2).map(|s| to_segment(*p, s[0], s[1])))
            .fold(f64::INFINITY, f64::min)
    };
    one(a, b).min(one(b, a))
}

/// Every copy on a sheet: its item, its outline and its leads.
fn laid(items: &[Item], sheet: &openlaser_nest::SheetSolution) -> Vec<(usize, Vec<Vec<Point>>)> {
    sheet
        .layout
        .placements
        .iter()
        .map(|p| {
            let item = &items[p.item];
            let paths = item.contours.iter().take(1).chain(&item.leads);
            (p.item, paths.map(|c| trace(&p.transform.contour(c))).collect())
        })
        .collect()
}

/// The least distance between any two copies, leads included, and how far
/// to the right they reach.
fn measured(copies: &[(usize, Vec<Vec<Point>>)]) -> (f64, f64) {
    let mut least = f64::INFINITY;
    for (i, (_, a)) in copies.iter().enumerate() {
        for (_, b) in &copies[i + 1..] {
            for a in a {
                for b in b {
                    least = least.min(gap(a, b));
                }
            }
        }
    }
    let end = copies.iter().flat_map(|(_, p)| p.iter().flatten()).map(|p| p.x).fold(0., f64::max);
    (least, end)
}

fn nested(input: &Request) -> Vec<openlaser_nest::SheetSolution> {
    openlaser_nest::nest_sheets(
        input,
        &repeated(input),
        &AtomicBool::new(false),
        |_, _| {},
        |_, _| {},
    )
    .unwrap()
}

fn dense(items: Vec<Item>, width: f64, height: f64, spacing: f64, margin: f64) -> Request {
    Request {
        stock: rect(0., 0., width, height),
        items,
        settings: NestSettings {
            remnant_clearance: 0.,
            spacing,
            margin,
            rotation: NestRotation::Any,
        },
        ..request()
    }
}

/// Room for a lead is kept where the lead lies, and nowhere else.
#[test]
fn copies_keep_the_set_spacing_and_a_lead_takes_room_only_where_it_lies() {
    let lead = Contour {
        layer: String::new(),
        curves: vec![Curve::Line { start: Point::new(46., 19.), end: Point::new(40., 19.) }],
    };
    let plate = Item { contours: vec![rect(0., 0., 40., 20.)], leads: vec![lead], quantity: 12 };
    let mut input = dense(vec![plate], 400., 92., 2., 3.);
    input.settings.rotation = NestRotation::Fixed;
    let sheets = nested(&input);
    assert_eq!(sheets.len(), 1);
    let copies = laid(&input.items, &sheets[0]);
    let (least, end) = measured(&copies);
    assert!((2.0 - 1e-6..2.3).contains(&least), "{least}");
    // Three columns of four rows: 3 + 3 * 46 + 2 * 2 with the last lead.
    assert!(end < 146., "{end}");
    let low = copies.iter().flat_map(|(_, p)| &p[0]).map(|p| p.x.min(p.y)).fold(9., f64::min);
    assert!((2.94..3.2).contains(&low), "the margin is kept, not {low}");
}

/// Free rotation lines parts up with the sheet, also one drawn or laid
/// crooked, and a last column turns where that saves sheet.
#[test]
fn copies_of_one_part_lie_straight_and_leave_the_offcut_whole() {
    let (sin, cos) = 0.7f64.to_radians().sin_cos();
    let crooked = Transform([cos, sin, -sin, cos, 30., 60.]);
    let plate = Item {
        contours: vec![crooked.contour(&rect(0., 0., 148., 78.))],
        leads: Vec::new(),
        quantity: 17,
    };
    let input = dense(vec![plate], 900., 410., 1., 2.);
    let begun = std::time::Instant::now();
    let sheets = nested(&input);
    assert!(begun.elapsed() < Duration::from_secs(1), "rows need no search");
    assert_eq!(sheets.len(), 1);
    let copies = laid(&input.items, &sheets[0]);
    for (_, paths) in &copies {
        for side in paths[0].windows(2).filter(|s| s[0].distance(s[1]) > 1.) {
            let slope = (side[1].x - side[0].x).abs().min((side[1].y - side[0].y).abs());
            assert!(slope < 1e-6, "{side:?}");
        }
    }
    let (least, end) = measured(&copies);
    assert!(least >= 1. - 1e-6, "{least}");
    // Three columns of five and two upright, not a fourth column of two.
    assert!(end < 2. + 3. * 149.2 + 78. + 1., "{end}");
    let beyond = copies.iter().filter(|(_, p)| p[0].iter().any(|q| q.x > 460.)).count();
    assert_eq!(beyond, 2, "the smaller block lies last");
}

/// Rows shifted to interlock hold more, but two copies in them would leave
/// the row between empty: they lie right above each other instead.
#[test]
fn a_few_copies_lie_together_in_the_corner() {
    let tee = [
        [0., 0.],
        [40., 0.],
        [40., 25.],
        [150., 25.],
        [150., 75.],
        [40., 75.],
        [40., 100.],
        [0., 100.],
    ];
    for rotation in [NestRotation::Fixed, NestRotation::HalfTurn] {
        let part = Item { contours: vec![shape(&tee)], leads: Vec::new(), quantity: 2 };
        let mut input = dense(vec![part], 800., 350., 1., 3.);
        input.settings.rotation = rotation;
        let sheets = nested(&input);
        let copies = laid(&input.items, &sheets[0]);
        let (least, end) = measured(&copies);
        assert!((1. - 1e-6..1.2).contains(&least), "{rotation:?} {least}");
        let ys = copies.iter().flat_map(|(_, p)| p[0].iter().map(|q| q.y));
        let (low, high) = ys.fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
        assert!(low < 3.2 && high < 3.2 + 201.2 && end < 153.3, "{rotation:?} {low} {high} {end}");
    }
}

/// Copies already on the sheet, each turned its own way, are still one part.
#[test]
fn copies_laid_out_before_nest_as_the_one_part_they_are() {
    let part = shape(&[[0., 0.], [60., 0.], [60., 20.], [20., 20.], [20., 50.], [0., 50.]]);
    let once = dense(
        vec![Item { contours: vec![part.clone()], leads: Vec::new(), quantity: 12 }],
        600.,
        300.,
        2.,
        3.,
    );
    let turned = (0..12)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * 0.5).sin_cos();
            let at = Transform([cos, sin, -sin, cos, 70. * f64::from(i), 400.]);
            Item { contours: vec![at.contour(&part)], leads: Vec::new(), quantity: 1 }
        })
        .collect();
    let again = Request { items: turned, ..once.clone() };
    let (first, second) = (nested(&once), nested(&again));
    let copies = laid(&again.items, &second[0]);
    let mut used: Vec<usize> = copies.iter().map(|(item, _)| *item).collect();
    used.sort_unstable();
    assert_eq!(used, (0..12).collect::<Vec<_>>());
    let (least, end) = measured(&copies);
    assert!(least >= 2. - 1e-6, "{least}");
    let (_, before) = measured(&laid(&once.items, &first[0]));
    assert!((end - before).abs() < 30., "{end} against {before}");
}

/// Outlines of arcs, curving in and out, are ordinary parts.
#[test]
fn an_outline_of_arcs_nests() {
    let petals = 10;
    let step = std::f64::consts::TAU / f64::from(petals * 2);
    let point = |i: u32| {
        let (sin, cos) = (step * f64::from(i)).sin_cos();
        Point::new(20. * cos, 20. * sin)
    };
    let radius = point(0).distance(point(1)) / 2.;
    let half_turn = std::f64::consts::PI;
    let curves = (0..petals * 2)
        .map(|i| {
            let (a, b) = (point(i), point(i + 1));
            let center = Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
            let start_angle = (a.y - center.y).atan2(a.x - center.x);
            let sweep = if i % 2 == 0 { half_turn } else { -half_turn };
            Curve::Arc { center, radius, start_angle, sweep }
        })
        .collect();
    let flower = Contour { layer: "Cut".into(), curves };
    let item = Item { contours: vec![flower], leads: Vec::new(), quantity: 15 };
    let input = dense(vec![item], 500., 300., 2., 5.);
    let sheets = nested(&input);
    let copies = laid(&input.items, &sheets[0]);
    assert_eq!(copies.len(), 15);
    assert!(measured(&copies).0 >= 2. - 0.02);
}

/// A few parts wanted several times each lie the same way, and copies fill
/// earlier sheets before a later one takes them.
#[test]
fn different_parts_keep_apart_and_lie_the_same_way() {
    let items = vec![
        Item { contours: vec![rect(0., 0., 120., 100.)], leads: Vec::new(), quantity: 1 },
        Item { contours: vec![rect(0., 0., 60., 44.)], leads: Vec::new(), quantity: 5 },
    ];
    let input = dense(items, 600., 350., 2., 3.);
    let sheets = nested(&input);
    assert_eq!(sheets.len(), 1);
    let copies = laid(&input.items, &sheets[0]);
    let (least, end) = measured(&copies);
    assert!(least >= 2. - 1e-3, "{least}");
    assert!(end < 240., "{end}");
    let level = |paths: &Vec<Vec<Point>>| {
        let xs = paths[0].iter().map(|p| p.x);
        xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min) > 50.
    };
    let small: Vec<bool> = copies.iter().filter(|(i, _)| *i == 1).map(|(_, p)| level(p)).collect();
    assert!(small.iter().all(|l| *l == small[0]), "{small:?}");
}

/// Letters grouped as one part nest as one rigid piece with nothing between
/// them, and a line drawn beyond an outline takes its own room only.
#[test]
fn grouped_shapes_nest_in_one_piece() {
    let word = Item {
        contours: vec![rect(0., 0., 8., 30.), rect(22., 0., 8., 30.), rect(10., 13., 10., 4.)],
        leads: Vec::new(),
        quantity: 4,
    };
    let line = Curve::Line { start: Point::new(6., 5.), end: Point::new(20., 5.) };
    let mark = Contour { layer: "Mark".into(), curves: vec![line] };
    let flag = Item { contours: vec![rect(0., 0., 6., 10.), mark], leads: Vec::new(), quantity: 3 };
    let input = dense(vec![word, flag], 300., 100., 2., 3.);
    let sheets = nested(&input);
    assert_eq!(sheets.len(), 1);
    let whole: Vec<(usize, Vec<Vec<Point>>)> = sheets[0]
        .layout
        .placements
        .iter()
        .map(|p| {
            let hull = if p.item == 0 { vec![rect(0., 0., 30., 30.)] } else { Vec::new() };
            let own = if p.item == 0 { &[][..] } else { &input.items[p.item].contours[..] };
            let paths = own.iter().chain(&hull).map(|c| trace(&p.transform.contour(c))).collect();
            (p.item, paths)
        })
        .collect();
    assert_eq!(whole.len(), 7);
    assert!(measured(&whole).0 >= 2. - 1e-3, "{}", measured(&whole).0);
}

/// What cannot be nested says which part it is, by its size.
#[test]
fn a_part_too_big_or_without_an_outline_is_named_by_its_size() {
    let fails = |item: Item| {
        let input = dense(vec![item], 100., 60., 2., 3.);
        let cancel = AtomicBool::new(false);
        let sheets = repeated(&input);
        openlaser_nest::nest_sheets(&input, &sheets, &cancel, |_, _| {}, |_, _| {}).unwrap_err()
    };
    let plate = Item { contours: vec![rect(0., 0., 90., 58.)], leads: Vec::new(), quantity: 1 };
    let error = fails(plate).message;
    assert!(error.contains("90 × 58 mm") && error.contains("sheets"), "{error}");
    let line = Curve::Line { start: Point::ORIGIN, end: Point::new(20., 5.) };
    let open = Contour { layer: "Cut".into(), curves: vec![line] };
    let error = fails(Item { contours: vec![open], leads: Vec::new(), quantity: 1 }).message;
    assert!(error.contains("20 × 5 mm") && error.contains("closed outline"), "{error}");
}
