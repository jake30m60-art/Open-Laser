// SPDX-License-Identifier: GPL-3.0-or-later
//! Layers with their own recipes: cuts on the job's material, the recipe a
//! mark among other layers asks for, shapes moved and layers renamed, a
//! marked layer prepared bare under its own recipe, the order dragged, and
//! all of it saved.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known offline fixtures")]
mod common;

use common::start;
use openlaser_core::LaserMode;
use openlaser_core::features::{Features, Kerf, LayerMode, Side};
use openlaser_core::geometry::{Contour, Curve, Drawing, Point};
use openlaser_core::units::Millimeters;
use openlaser_server::coordinator::{NewRecipe, RecipeChange, Values};
use openlaser_server::layers::LayerChange;
use openlaser_server::machine;

fn rect(layer: &str, corner: [f64; 2], size: [f64; 2]) -> Contour {
    let [x, y] = corner;
    let [width, height] = size;
    let points = [[x, y], [x + width, y], [x + width, y + height], [x, y + height]];
    Contour {
        layer: layer.into(),
        curves: (0..4)
            .map(|i| Curve::Line { start: points[i].into(), end: points[(i + 1) % 4].into() })
            .collect(),
    }
}

#[tokio::test]
async fn cuts_run_on_the_material_and_a_mark_runs_bare_under_its_own_recipe_in_order() {
    let (_sim, shared) = start("layers").await;
    let bend = Contour {
        layer: "Bend".into(),
        curves: vec![Curve::Line { start: Point::new(10., 30.), end: Point::new(90., 30.) }],
    };
    let drawing = Drawing {
        contours: vec![
            rect("Cut", [0., 0.], [100., 60.]),
            bend,
            rect("Cut", [40., 40.], [10., 10.]),
        ],
    };
    let (etch, job_steel) = {
        let mut c = shared.lock().await;
        let part = c.library.add_part("bracket.dxf", b"layered fixture", drawing).unwrap();
        let recipe = |name: &str, values| NewRecipe {
            name: name.into(),
            laser: LaserMode::Fiber,
            thickness_mm: 2.,
            values,
            gas: None,
        };
        let steel = c.add_recipe(&recipe("Steel", Values::Bank(1))).unwrap();
        // An engraving recipe: the cutting one with the beam turned down.
        let etch = c.add_recipe(&recipe("Etch", Values::Recipe(steel.id.clone()))).unwrap();
        let lower = RecipeChange {
            attributes: [("CutPeakCurrent".to_owned(), "9".to_owned())].into(),
            ..RecipeChange::default()
        };
        c.update_recipe(&etch.id, lower).unwrap();
        c.open_part(&part.id).unwrap();
        c.set_recipe(&steel.id).unwrap();
        let kerf = Kerf { width: Millimeters(0.4), side: Side::Auto };
        c.set_features(Features { kerf: Some(kerf), ..Features::default() }).unwrap();
        (etch.id, steel)
    };
    // Two cuts run on the job's material without asking.
    machine::prepare(&shared).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    // A mark would be cut through on the material's recipe, so it asks.
    shared
        .lock()
        .await
        .change_layers(LayerChange::Mode { layer: "Bend".into(), mode: LayerMode::Mark })
        .unwrap();
    machine::prepare(&shared).await.unwrap();
    let refused = machine::compile(&shared, false).await.unwrap_err().to_string();
    assert!(refused.contains("Bend") && !refused.contains("Cut"), "{refused}");

    {
        let mut c = shared.lock().await;
        // The small square goes to its own layer, named twice over.
        c.change_layers(LayerChange::Assign { contours: vec![2], layer: "Holes".into() }).unwrap();
        c.change_layers(LayerChange::Rename { from: "Holes".into(), to: "Slots".into() }).unwrap();
        let names: Vec<_> =
            c.document().draft.unwrap().layers.iter().map(|l| l.name.clone()).collect();
        assert_eq!(names, ["Bend", "Cut", "Slots"], "a new layer after those already listed");
        c.change_layers(LayerChange::Output { layer: "Slots".into(), on: false }).unwrap();
        c.change_layers(LayerChange::Recipe { layer: "Bend".into(), recipe: Some(etch) }).unwrap();
        let layers = c.document().draft.unwrap().layers.clone();
        assert!(layers.iter().all(|l| l.chosen));
        let bend = layers.iter().find(|l| l.name == "Bend").unwrap();
        assert_eq!(bend.recipe.as_ref().unwrap().name, "Etch");
        assert_eq!(bend.mode, LayerMode::Mark);
        assert!(!layers.iter().find(|l| l.name == "Slots").unwrap().output);
        // Dragged: the cut first, the mark after it.
        let order = vec!["Cut".to_owned(), "Slots".to_owned(), "Bend".to_owned()];
        c.change_layers(LayerChange::Order { layers: order }).unwrap();
        let names: Vec<_> =
            c.document().draft.unwrap().layers.iter().map(|l| l.name.clone()).collect();
        assert_eq!(names, ["Cut", "Slots", "Bend"]);
        let order = vec!["Bend".to_owned(), "Cut".to_owned(), "Slots".to_owned()];
        c.change_layers(LayerChange::Order { layers: order }).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    let c = shared.lock().await;
    let draft = c.draft.as_ref().unwrap();
    let preview = draft.preview.as_ref().unwrap();
    let order: Vec<_> = preview.contours.iter().map(|c| c.layer.as_str()).collect();
    assert_eq!(order, ["Bend", "Cut"], "in the layers' order, the slot not at all");
    let compiled = draft.compiled.as_ref().unwrap();
    let passes = &compiled.job.passes;
    assert_ne!(passes[0].settings, compiled.job.settings, "the bend runs under Etch");
    assert_eq!(passes.last().unwrap().settings, compiled.job.settings);
    // Bare: the bend line keeps its drawn ends, where kerf would move them.
    let bend = &preview.contours[0];
    let ends = bend
        .paths
        .iter()
        .flat_map(|p| p.points.iter())
        .fold((f64::MAX, f64::MIN), |(lo, hi), point| (lo.min(point[0]), hi.max(point[0])));
    assert!((ends.0 - 10.).abs() < 1e-6 && (ends.1 - 90.).abs() < 1e-6, "{ends:?}");
    drop(c);

    // A saved job keeps the layers, and opens with them again.
    let mut c = shared.lock().await;
    let saved = c.save_job("Layered bracket").unwrap();
    let job = c.library.job(&saved.id).unwrap().clone();
    assert_eq!(job.layers.len(), 1, "only the mark's recipe is a choice");
    assert_eq!(job.features.layers.len(), 3);
    assert_eq!(job.recipe.name, job_steel.name);
    assert_eq!(job.features.layer_edits.len(), 1);
    c.open_job(&saved.id).unwrap();
    assert!(c.document().draft.unwrap().layers.iter().all(|l| l.chosen));
}

/// The job's passes are for getting through: a fold engraved beside the cuts
/// is engraved once.
#[tokio::test]
async fn several_passes_cut_through_and_engrave_a_fold_once() {
    let (_sim, shared) = start("layers-passes").await;
    let drawing = Drawing {
        contours: vec![
            rect("Cut", [0., 0.], [100., 60.]),
            line("Bend", [10., 30.], [90., 30.]),
            line("Cut", [30., 70.], [70., 70.]),
        ],
    };
    {
        let mut c = shared.lock().await;
        let part = c.library.add_part("fold.dxf", b"fold fixture", drawing).unwrap();
        let recipe = |name: &str, values| NewRecipe {
            name: name.into(),
            laser: LaserMode::Fiber,
            thickness_mm: 2.,
            values,
            gas: None,
        };
        let steel = c.add_recipe(&recipe("Steel", Values::Bank(1))).unwrap();
        let etch = c.add_recipe(&recipe("Etch", Values::Recipe(steel.id.clone()))).unwrap();
        let lower = RecipeChange {
            attributes: [("CutPeakCurrent".to_owned(), "9".to_owned())].into(),
            ..RecipeChange::default()
        };
        c.update_recipe(&etch.id, lower).unwrap();
        c.open_part(&part.id).unwrap();
        c.set_recipe(&steel.id).unwrap();
        c.change_layers(LayerChange::Mode { layer: "Bend".into(), mode: LayerMode::Mark }).unwrap();
        c.change_layers(LayerChange::Recipe { layer: "Bend".into(), recipe: Some(etch.id) })
            .unwrap();
    }
    for passes in [1u8, 3] {
        let features = {
            let c = shared.lock().await;
            let now = c.document().draft.unwrap().features.clone();
            Features { passes: Some(passes), ..now }
        };
        shared.lock().await.set_features(features).unwrap();
        machine::prepare(&shared).await.unwrap();
        machine::compile(&shared, false).await.unwrap();
        let c = shared.lock().await;
        let compiled = c.draft.as_ref().unwrap().compiled.as_ref().unwrap();
        let folds = compiled.job.passes.iter().filter(|p| p.settings != compiled.job.settings);
        assert_eq!(folds.count(), 1, "{passes} passes");
        // The outline and the line, each as many times as there are passes.
        let (cut, expected) =
            (compiled.view.usage.cut.0, f64::from(passes).mul_add(320. + 40., 80.));
        assert!((cut - expected).abs() < 10., "{passes} passes: {cut} mm, not {expected} mm");
    }
}

/// Three passes chosen for one material are not cut into another one.
#[tokio::test]
async fn another_material_is_cut_once_again() {
    let (_sim, shared) = start("layers-passes-material").await;
    let mut c = shared.lock().await;
    let drawing = Drawing { contours: vec![rect("Cut", [0., 0.], [100., 60.])] };
    let part = c.library.add_part("plate.dxf", b"plate fixture", drawing).unwrap();
    let mut recipe = |name: &str, thickness_mm| {
        c.add_recipe(&NewRecipe {
            name: name.into(),
            laser: LaserMode::Fiber,
            thickness_mm,
            values: Values::Bank(1),
            gas: None,
        })
        .unwrap()
        .id
    };
    let steel = recipe("Steel", 2.);
    let calibrated = recipe("Steel calibrated", 2.);
    let [thicker, brass] = [recipe("Steel", 4.), recipe("Brass", 2.)];
    c.open_part(&part.id).unwrap();
    // Chosen before the material, they hold for the first one.
    let three = |c: &mut openlaser_server::coordinator::Coordinator| {
        let now = c.document().draft.unwrap().features.clone();
        c.set_features(Features { passes: Some(3), ..now }).unwrap();
    };
    three(&mut c);
    for (id, passes) in [
        (&steel, Some(3)),
        (&calibrated, Some(3)),
        (&steel, Some(3)),
        (&thicker, None),
        (&brass, None),
    ] {
        c.set_recipe(id).unwrap();
        assert_eq!(c.document().draft.unwrap().features.passes, passes);
    }
    three(&mut c);
    c.set_recipe(&steel).unwrap();
    assert_eq!(c.document().draft.unwrap().features.passes, None);
    c.undo().unwrap();
    assert_eq!(c.document().draft.unwrap().features.passes, Some(3), "undo brings them back");
}

fn line(layer: &str, from: [f64; 2], to: [f64; 2]) -> Contour {
    Contour {
        layer: layer.into(),
        curves: vec![Curve::Line { start: from.into(), end: to.into() }],
    }
}

/// A plate as drawing programs export it: the holes, the outline in two
/// pieces, a fold and writing, each on a layer of its own.
fn exported() -> Drawing {
    let mut outline = rect("SCHNITT_AUSSEN", [0., 0.], [100., 60.]);
    let last = outline.curves.pop().unwrap();
    Drawing {
        contours: vec![
            rect("SCHNITT_INNEN", [10., 10.], [10., 10.]),
            outline,
            Contour { layer: "0".into(), curves: vec![last] },
            line("BEND", [50., 0.], [50., 60.]),
            rect("GRAVUR_TEXT", [70., 10.], [10., 10.]),
        ],
    }
}

fn names(c: &openlaser_server::coordinator::Coordinator) -> Vec<String> {
    let mut names: Vec<String> =
        c.document().draft.unwrap().layers.iter().map(|l| l.name.clone()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn plain_cuts_start_on_one_layer_and_folds_and_engraving_stay_apart() {
    let (_sim, shared) = start("joined-layers").await;
    let mut c = shared.lock().await;
    let part = c.library.add_part("plate.dxf", b"exported", exported()).unwrap();
    c.open_part(&part.id).unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT"]);
    let layers = c.document().draft.unwrap().layers.clone();
    let cut = layers.iter().find(|l| l.name == "Cut").unwrap();
    assert_eq!(cut.joined, ["0", "SCHNITT_AUSSEN", "SCHNITT_INNEN"]);
    assert_eq!(cut.contours, 3);
    assert!(layers.iter().all(|l| !l.joinable), "there is nothing left to put together");

    // The drawing's own layers can be had back, and put together again.
    c.change_layers(LayerChange::Split {}).unwrap();
    assert_eq!(names(&c), ["0", "BEND", "GRAVUR_TEXT", "SCHNITT_AUSSEN", "SCHNITT_INNEN"]);
    let joinable: Vec<_> = c
        .document()
        .draft
        .unwrap()
        .layers
        .iter()
        .filter(|l| l.joinable)
        .map(|l| l.name.clone())
        .collect();
    assert_eq!(joinable.len(), 3, "{joinable:?}");
    assert!(c.change_layers(LayerChange::Split {}).is_err());
    c.undo().unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT"]);
    c.redo().unwrap();
    c.change_layers(LayerChange::Join {}).unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT"]);
    assert!(c.change_layers(LayerChange::Join {}).is_err());
}

#[tokio::test]
async fn a_part_added_later_joins_the_cuts_unless_the_layers_were_taken_apart() {
    let (_sim, shared) = start("joined-later").await;
    let mut c = shared.lock().await;
    let plain = Drawing { contours: vec![rect("0", [0., 0.], [30., 30.])] };
    let other = Drawing {
        contours: vec![
            rect("OUTER_PROFILES", [0., 0.], [40., 40.]),
            rect("INTERIOR_PROFILES", [10., 10.], [5., 5.]),
        ],
    };
    let plain = c.library.add_part("plain.dxf", b"plain", plain).unwrap().id;
    let plate = c.library.add_part("plate.dxf", b"exported", exported()).unwrap().id;
    let other = c.library.add_part("other.dxf", b"other", other).unwrap().id;
    c.open_part(&plain).unwrap();
    assert_eq!(names(&c), ["0"], "one layer needs no putting together");
    c.add_parts(std::slice::from_ref(&plate)).unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT"], "the first part's cut goes there too");
    c.undo().unwrap();
    assert_eq!(names(&c), ["0"]);
    c.redo().unwrap();

    c.change_layers(LayerChange::Split {}).unwrap();
    c.add_parts(std::slice::from_ref(&other)).unwrap();
    assert_eq!(
        names(&c),
        ["0", "BEND", "Cut", "GRAVUR_TEXT", "SCHNITT_AUSSEN", "SCHNITT_INNEN"],
        "what was taken apart stays apart"
    );
}

#[tokio::test]
async fn an_edited_part_keeps_its_cuts_on_one_layer() {
    let (_sim, shared) = start("joined-edited").await;
    let mut c = shared.lock().await;
    let old = c.library.add_part("plate.dxf", b"exported", exported()).unwrap().id;
    let mut drawing = exported();
    drawing.contours.push(rect("SCHNITT_INNEN", [30., 30.], [8., 8.]));
    let new = c.library.add_part("plate2.dxf", b"edited", drawing).unwrap().id;
    c.open_part(&old).unwrap();
    c.replace_draft_part(&old, &new).unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT"]);
    // A layer the operator runs differently is theirs, and stays so.
    c.change_layers(LayerChange::Split {}).unwrap();
    c.change_layers(LayerChange::Output { layer: "SCHNITT_INNEN".into(), on: false }).unwrap();
    c.change_layers(LayerChange::Join {}).unwrap();
    assert_eq!(names(&c), ["BEND", "Cut", "GRAVUR_TEXT", "SCHNITT_INNEN"]);
    assert_eq!(c.document().draft.unwrap().features.skip_layers, ["SCHNITT_INNEN"]);
}

/// Deleted from one copy, a contour stays deleted there when the part comes
/// back from the sketch; the other copy keeps it, and gets what is new too.
#[tokio::test]
async fn what_was_deleted_stays_deleted_when_the_part_is_edited() {
    let (_sim, shared) = start("deleted-edited").await;
    let mut c = shared.lock().await;
    let old = c.library.add_part("plate.dxf", b"exported", exported()).unwrap().id;
    let mut drawing = exported();
    let count = drawing.contours.len();
    drawing.contours.push(rect("SCHNITT_INNEN", [30., 30.], [8., 8.]));
    let new = c.library.add_part("plate2.dxf", b"edited", drawing).unwrap().id;
    c.open_part(&old).unwrap();
    c.remove(&[1]).unwrap();
    c.replace_draft_part(&old, &new).unwrap();
    let placed = c.document().draft.unwrap().placed.clone();
    assert_eq!(placed.len(), count, "one gone, one new");
    assert!(placed.iter().all(|p| p.source != 1));
    assert!(placed.iter().any(|p| p.source == count));
}

/// The drawing without what was deleted already is no step of its own: one
/// Undo brings the deleted contour back, with the drawing that has it.
#[tokio::test]
async fn a_drawing_without_what_was_deleted_adds_no_undo_step() {
    let (_sim, shared) = start("deleted-trimmed").await;
    let mut c = shared.lock().await;
    let old = c.library.add_part("plate.dxf", b"exported", exported()).unwrap().id;
    let mut drawing = exported();
    let count = drawing.contours.len();
    drawing.contours.remove(1);
    let new = c.library.add_part("plate2.dxf", b"trimmed", drawing).unwrap().id;
    c.open_part(&old).unwrap();
    c.remove(&[1]).unwrap();
    let past = c.document().draft.unwrap().past;
    c.replace_draft_part(&old, &new).unwrap();
    let draft = c.document().draft.unwrap();
    assert_eq!((draft.past, draft.placed.len(), &draft.parts[0].id), (past, count - 1, &new));
    c.undo().unwrap();
    let draft = c.document().draft.unwrap();
    assert_eq!((draft.placed.len(), &draft.parts[0].id), (count, &old));
}

/// Bend lines that cross the outline, as sheet-metal programs draw them,
/// are engraved from the start: they neither cut the part apart nor make
/// its outline ambiguous. A layer the operator set to cut stays a cut.
#[tokio::test]
async fn bend_lines_across_an_outline_open_as_engraving() {
    let (_sim, shared) = start("bend-lines").await;
    let mut c = shared.lock().await;
    let drawing = Drawing {
        contours: vec![
            rect("OUTER_PROFILES", [0., 0.], [100., 60.]),
            rect("BEND_EXTENT", [-5., 10.], [110., 40.]),
            line("BEND", [-1., 8.], [101., 8.]),
        ],
    };
    let part = c.library.add_part("deckel.dxf", b"deckel", drawing).unwrap();
    c.open_part(&part.id).unwrap();
    let draft = c.document().draft.unwrap();
    let mode = |name: &str| draft.layers.iter().find(|l| l.name == name).unwrap().mode;
    assert_eq!(mode("BEND"), LayerMode::Mark);
    assert_eq!(mode("BEND_EXTENT"), LayerMode::Mark);
    assert_eq!(mode("OUTER_PROFILES"), LayerMode::Cut);
    assert!(!draft.error.as_deref().unwrap_or_default().contains("ambiguous"), "{:?}", draft.error);
}
