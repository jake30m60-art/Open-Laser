// SPDX-License-Identifier: GPL-3.0-or-later
//! Cutting calibration coupons: staged as a job, one layer and recipe per
//! test cut, the outline last.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "simulator fixtures")]
mod common;

use common::{start, until};
use openlaser_core::LaserMode;
use openlaser_library::preflight::{Check, CheckAction};
use openlaser_server::coordinator::{NewRecipe, RecipeChange, Values};
use openlaser_server::cut_calibration::{CutCoupon, CutCouponKind, OUTLINE_LAYER};
use openlaser_server::resume::RecoveryChange;
use openlaser_server::{connect, machine};

#[tokio::test]
async fn both_coupons_compile_with_a_recipe_per_cut() {
    let (_sim, shared) = start("cut-coupon").await;
    let recipe = {
        let mut c = shared.lock().await;
        let recipe = c
            .add_recipe(&NewRecipe {
                name: "Stahl".into(),
                laser: LaserMode::Fiber,
                thickness_mm: 3.,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        c.update_recipe(
            &recipe.id,
            RecipeChange {
                attributes: [
                    ("CutSpeed".into(), "70".into()),
                    ("CutPower".into(), "80".into()),
                    ("CutPeakCurrent".into(), "100".into()),
                ]
                .into(),
                ..Default::default()
            },
        )
        .unwrap();
        recipe.id
    };
    connect::connect(&shared).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed).await;
    for kind in [CutCouponKind::Rings, CutCouponKind::Base] {
        shared
            .lock()
            .await
            .cut_coupon(CutCoupon { recipe: recipe.clone(), kind, changes: None })
            .unwrap();
        machine::prepare(&shared).await.unwrap();
        let draft = shared.lock().await.document().draft.unwrap();
        assert!(draft.error.is_none(), "{kind:?}: {:?}", draft.error);
        let preview = draft.preview.as_ref().unwrap();
        let layers: std::collections::BTreeSet<&str> =
            preview.contours.iter().map(|c| c.layer.as_str()).collect();
        assert_eq!(layers.len(), 26, "{kind:?}: 25 cuts and the outline");
        assert!(layers.contains(OUTLINE_LAYER));
        machine::compile(&shared, false).await.unwrap();
        let compiled = shared.lock().await.document().draft.unwrap().compiled.clone().unwrap();
        assert_eq!(compiled.plan.len(), 26, "{kind:?}: every cut once, the outline last");
        assert_eq!(compiled.pierces.len(), 26);
        // Cut as laid out: ring size by ring size (or strip by strip), the
        // outline last.
        let order: Vec<usize> = compiled.plan.iter().map(|p| p.instances[0].source).collect();
        assert_eq!(order, (0..26).collect::<Vec<_>>(), "{kind:?}");
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Paused on a ring, Fn+Start's skip leaves out that ring and every ring
/// with no more duty and energy, and the resumed job cuts none of them.
#[tokio::test]
async fn a_paused_ring_skips_itself_and_every_weaker_ring() {
    use std::time::Duration;
    let (simulator, shared) = start("cut-coupon-skip").await;
    simulator.control().time_scale(4.);
    let recipe = {
        let mut c = shared.lock().await;
        let recipe = c
            .add_recipe(&NewRecipe {
                name: "Stahl".into(),
                laser: LaserMode::Fiber,
                thickness_mm: 3.,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        recipe.id
    };
    shared
        .lock()
        .await
        .cut_coupon(CutCoupon { recipe, kind: CutCouponKind::Rings, changes: None })
        .unwrap();
    machine::prepare(&shared).await.unwrap();
    shared.lock().await.set_origin([100., 100.]).unwrap();
    connect::connect(&shared).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed).await;
    common::run(&shared).await.unwrap();
    until(&shared, 20, |d| d.machine.feedback.as_ref().is_some_and(|f| f.fifo.activity == 1)).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    machine::hold(&shared).await.unwrap();
    until(&shared, 10, |d| d.can_resume && d.machine.operation.is_none()).await;
    let skipped = shared.lock().await.skip_coupon_cells().unwrap();
    assert!(skipped > 0);
    let run = shared.lock().await.cut_run().unwrap();
    assert_eq!(run.skipped.len(), skipped);
    // Skipped on the screen, a ring counts in the evaluation too, and
    // bringing all back clears it.
    let change = |change| {
        let shared = shared.clone();
        async move {
            let mut c = shared.lock().await;
            let revision = c.document().recovery.unwrap().revision;
            c.change_recovery(revision, change).unwrap();
            c.cut_run().unwrap().skipped
        }
    };
    assert_eq!(change(RecoveryChange::IncludeAll).await, Vec::<usize>::new());
    assert_eq!(change(RecoveryChange::LastPause).await, Vec::<usize>::new());
    let on_screen = change(RecoveryChange::Skip).await;
    assert_eq!(on_screen, [run.skipped[0]]);
    assert_eq!(change(RecoveryChange::IncludeAll).await, Vec::<usize>::new());
    change(RecoveryChange::LastPause).await;
    assert_eq!(shared.lock().await.skip_coupon_cells().unwrap(), skipped);
    // The ring paused on condemns only rings with no more duty and no more
    // energy: never a faster ring of its own set, which runs at more duty.
    let first = run.skipped[0];
    let expected =
        openlaser_server::cut_calibration::dominated(CutCouponKind::Rings, &run.cells, first);
    assert_eq!(run.skipped, expected.iter().copied().collect::<Vec<_>>());
    let failed = &run.cells[first];
    for &i in &expected {
        assert!(run.cells[i].duty <= failed.duty + 1e-9, "{i} has more duty");
    }
    if first + 5 < 25 {
        assert!(!expected.contains(&(first + 5)), "the next faster ring of its set stays");
    }
    // A second Fn+Start at the same pause skips nothing more.
    assert_eq!(shared.lock().await.skip_coupon_cells().unwrap(), 0);
    assert_eq!(shared.lock().await.cut_run().unwrap().skipped.len(), skipped);
    let id = shared.lock().await.document().execution.unwrap().id;
    common::resume(&shared).await.unwrap();
    until(&shared, 20, |d| d.execution.as_ref().is_some_and(|e| e.id != id)).await;
    let resumed = shared.lock().await.document().execution.unwrap();
    let cut: Vec<usize> = resumed.compiled.plan.iter().map(|p| p.instances[0].source).collect();
    assert!(cut.iter().all(|s| !expected.contains(s)), "{cut:?} cuts a skipped ring");
    assert_eq!(cut.last(), Some(&25), "the outline still comes last");
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Every pierce and cleaning coupon compiles: thin and thick plate, every
/// strategy (with an added preheating stage, a single stage, gliding), and
/// both cleaning tests.
#[tokio::test]
async fn every_pierce_and_cleaning_coupon_compiles() {
    let (_sim, shared) = start("pierce-coupon").await;
    let mut ids = Vec::new();
    for (name, thickness) in [("Stainless Steel", 2.), ("Stainless Steel", 12.)] {
        let mut c = shared.lock().await;
        let recipe = c
            .add_recipe(&NewRecipe {
                name: name.into(),
                laser: LaserMode::Fiber,
                thickness_mm: thickness,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        let attributes = [
            ("CutSpeed", "40"),
            ("ManuType", "4"),
            ("EnableSmoothPierce", "0"),
            ("CleanResidue_Enable", "0"),
            ("CleanResidue_WorkH", "8"),
            ("CleanResidue_Power", "20"),
            ("CleanResidue_WorkR", "2"),
            ("CleanResidue_SpiralTimes", "2"),
            ("CleanResidue_GasType", "5"),
            ("CleanResidue_GasP", "5"),
            ("CleanResidue_Freq", "5000"),
            ("CleanResidue_PeakCurrent", "50"),
            ("CleanResidue_WorkV", "10"),
            ("CleanResidue_WorkFocus", "0"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .chain((0..3).flat_map(|i| {
            [
                (format!("DrillHeight{i}"), format!("{}", 2 + 3 * i)),
                (format!("DrillPower{i}"), "60".to_owned()),
                (format!("DrillFreq{i}"), "1000".to_owned()),
                (format!("BeforeLaserOffDelay{i}"), "200".to_owned()),
                (format!("GradualTime{i}"), "300".to_owned()),
                (format!("EnableGradualDrill{i}"), "0".to_owned()),
                (format!("DrillGasType{i}"), "5".to_owned()),
                (format!("DrillGasPressure{i}"), "5".to_owned()),
                (format!("DrillPeakCurrent{i}"), "100".to_owned()),
                (format!("AfterLaserOffDelay{i}"), "100".to_owned()),
            ]
        }))
        .collect();
        c.update_recipe(&recipe.id, RecipeChange { attributes, ..Default::default() }).unwrap();
        ids.push(recipe.id);
    }
    connect::connect(&shared).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed).await;
    for (i, id) in ids.iter().enumerate() {
        for kind in [CutCouponKind::Pierce, CutCouponKind::Cleaning, CutCouponKind::CleaningSpiral]
        {
            shared
                .lock()
                .await
                .cut_coupon(CutCoupon { recipe: id.clone(), kind, changes: None })
                .unwrap();
            let title = shared.lock().await.cut_run().unwrap().title;
            if kind == CutCouponKind::Pierce {
                assert_eq!(title, if i == 0 { "Pierce test" } else { "Pierce test, thick plate" });
            }
            machine::prepare(&shared).await.unwrap();
            let draft = shared.lock().await.document().draft.unwrap();
            assert!(draft.error.is_none(), "{title}: {:?}", draft.error);
            machine::compile(&shared, false).await.unwrap();
            let compiled = shared.lock().await.document().draft.unwrap().compiled.clone().unwrap();
            assert_eq!(compiled.plan.len(), 26, "{title}");
        }
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// A staged-pierce stainless recipe with cleaning values, for the
/// calibration run: every test applies to it.
async fn staged_pierce_recipe(
    shared: &openlaser_server::coordinator::Shared,
) -> openlaser_library::Id {
    let mut c = shared.lock().await;
    let recipe = c
        .add_recipe(&NewRecipe {
            name: "Stainless Steel".into(),
            laser: LaserMode::Fiber,
            thickness_mm: 2.,
            values: Values::Bank(1),
            gas: None,
        })
        .unwrap();
    let attributes = [
        ("CutSpeed", "40"),
        ("ManuType", "4"),
        ("EnableSmoothPierce", "0"),
        ("CleanResidue_Enable", "0"),
        ("CleanResidue_WorkH", "8"),
        ("CleanResidue_Power", "20"),
        ("CleanResidue_WorkR", "2"),
        ("CleanResidue_SpiralTimes", "2"),
        ("CleanResidue_GasType", "5"),
        ("CleanResidue_GasP", "5"),
        ("CleanResidue_Freq", "5000"),
        ("CleanResidue_PeakCurrent", "50"),
        ("CleanResidue_WorkV", "10"),
        ("CleanResidue_WorkFocus", "0"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .chain((0..3).flat_map(|i| {
        [
            (format!("DrillHeight{i}"), format!("{}", 2 + 3 * i)),
            (format!("DrillPower{i}"), "60".to_owned()),
            (format!("DrillFreq{i}"), "1000".to_owned()),
            (format!("BeforeLaserOffDelay{i}"), "200".to_owned()),
            (format!("GradualTime{i}"), "300".to_owned()),
            (format!("EnableGradualDrill{i}"), "0".to_owned()),
            (format!("DrillGasType{i}"), "5".to_owned()),
            (format!("DrillGasPressure{i}"), "5".to_owned()),
            (format!("DrillPeakCurrent{i}"), "100".to_owned()),
            (format!("AfterLaserOffDelay{i}"), "100".to_owned()),
        ]
    }))
    .collect();
    c.update_recipe(&recipe.id, RecipeChange { attributes, ..Default::default() }).unwrap();
    recipe.id
}

/// A calibration run takes the recipe through the chosen tests in order;
/// the first result taken over makes a calibrated copy, later ones go into
/// it, and the original stays as it was. Cancelled, a copy with results
/// stays; a run with none leaves no copy.
#[tokio::test]
async fn a_calibration_run_fills_a_copy_and_marks_it() {
    use openlaser_server::cut_calibration::{CALIBRATED, CalibrationStart, CalibrationStep};
    let (_sim, shared) = start("calibration-run").await;
    let source = staged_pierce_recipe(&shared).await;
    let original = shared
        .lock()
        .await
        .document()
        .library
        .recipes
        .iter()
        .find(|r| r.id == source)
        .unwrap()
        .attributes
        .clone();
    let count = || async { shared.lock().await.document().library.recipes.len() };
    let before = count().await;
    shared
        .lock()
        .await
        .start_calibration(&CalibrationStart { recipe: source.clone(), steps: None })
        .unwrap();
    let run = shared.lock().await.calibration_run().unwrap();
    assert_eq!((run.copy.clone(), run.working.clone()), (None, source.clone()));
    assert_eq!(shared.lock().await.document().calibration_run, Some(run.clone()));
    assert_eq!(
        run.steps,
        [
            CutCouponKind::Focus,
            CutCouponKind::Base,
            CutCouponKind::Pierce,
            CutCouponKind::Cleaning,
            CutCouponKind::CleaningSpiral,
            CutCouponKind::Rings
        ]
    );
    assert_eq!(shared.lock().await.calibration_choices(&source).unwrap(), run.steps);
    let mut copy_id = None;
    for step in 0..run.steps.len() {
        let staged = shared.lock().await.cut_run().unwrap();
        let working = copy_id.clone().unwrap_or_else(|| source.clone());
        assert_eq!((staged.recipe.clone(), staged.kind), (working, run.steps[step]));
        let changes = if step == 0 {
            [("CutPower".to_owned(), "77".to_owned())].into()
        } else if matches!(run.steps[step], CutCouponKind::Pierce | CutCouponKind::Cleaning) {
            // What the second cut tried.
            staged.cells[1].changes.clone()
        } else {
            std::collections::BTreeMap::default()
        };
        let more = shared.lock().await.next_calibration_step(CalibrationStep { changes }).unwrap();
        assert_eq!(more, step + 1 < run.steps.len());
        if more {
            // The copy the last result went into still makes a program.
            machine::prepare(&shared).await.unwrap();
            let error = shared.lock().await.document().draft.as_ref().unwrap().error.clone();
            assert_eq!(error, None, "after {:?}", run.steps[step]);
            copy_id = shared.lock().await.calibration_run().unwrap().copy;
            assert!(copy_id.is_some(), "the first result makes the copy");
        }
    }
    assert!(shared.lock().await.calibration_run().is_none());
    let recipes = shared.lock().await.document().library.recipes.clone();
    let copy = recipes.iter().find(|r| Some(&r.id) == copy_id.as_ref()).unwrap();
    assert_eq!(copy.attributes["CutPower"], "77");
    assert!(copy.attributes.contains_key(CALIBRATED));
    assert_eq!(recipes.iter().find(|r| r.id == source).unwrap().attributes, original);
    assert_eq!(count().await, before + 1);
    {
        // Copied for another thickness, its values were not cut there.
        let mut c = shared.lock().await;
        let id = copy_id.clone().unwrap();
        let thicker = c.duplicate_recipe(&id, copy.thickness_mm + 1.).unwrap();
        assert!(!thicker.attributes.contains_key(CALIBRATED));
        assert_eq!(thicker.attributes["CutPower"], "77");
        c.remove_recipe(&thicker.id).unwrap();
    }

    // Only the ring test, cancelled before a result: no copy.
    let rings =
        CalibrationStart { recipe: source.clone(), steps: Some(vec![CutCouponKind::Rings]) };
    shared.lock().await.start_calibration(&rings).unwrap();
    assert_eq!(shared.lock().await.calibration_run().unwrap().steps, [CutCouponKind::Rings]);
    shared.lock().await.cancel_calibration().unwrap();
    assert_eq!(count().await, before + 1);
    // With a result taken over and then cancelled, the copy stays.
    let two = CalibrationStart {
        recipe: source.clone(),
        steps: Some(vec![CutCouponKind::Rings, CutCouponKind::Base]),
    };
    shared.lock().await.start_calibration(&two).unwrap();
    assert_eq!(
        shared.lock().await.calibration_run().unwrap().steps,
        [CutCouponKind::Base, CutCouponKind::Rings],
        "in the run's order"
    );
    let changes = [("CutPower".to_owned(), "80".to_owned())].into();
    assert!(shared.lock().await.next_calibration_step(CalibrationStep { changes }).unwrap());
    shared.lock().await.cancel_calibration().unwrap();
    assert_eq!(count().await, before + 2);
    let none = CalibrationStart { recipe: source.clone(), steps: Some(Vec::new()) };
    assert!(shared.lock().await.start_calibration(&none).is_err());
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// The head is parked to set the focus between two columns. The next one is
/// cut beside the first all the same, not where the head was parked.
#[tokio::test]
async fn a_focus_test_stays_where_its_first_column_was_cut() {
    use openlaser_controller::state::ProgramState;
    let (simulator, shared) = start("cut-coupon-focus-parked").await;
    simulator.control().time_scale(8.);
    let recipe = {
        let mut c = shared.lock().await;
        c.add_recipe(&NewRecipe {
            name: "Edelstahl".into(),
            laser: LaserMode::Fiber,
            thickness_mm: 3.,
            values: Values::Bank(1),
            gas: None,
        })
        .unwrap()
        .id
    };
    shared
        .lock()
        .await
        .cut_coupon(CutCoupon { recipe, kind: CutCouponKind::Focus, changes: None })
        .unwrap();
    connect::connect(&shared).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed && d.machine.operation.is_none()).await;
    {
        let mut c = shared.lock().await;
        let mut defaults = c.preflight.clone();
        defaults.postflight.fiber.steps = vec![Check {
            text: "Park the head".into(),
            action: Some(CheckAction::MoveXy { x: 600., y: 500. }),
            auto_check: true,
        }];
        c.save_preflight_preferences(defaults).unwrap();
    }
    let mut origins = Vec::new();
    for (column, park) in [[120., 80.], [600., 500.]].into_iter().enumerate() {
        if column == 0 {
            machine::go_xy(&shared, park).await.unwrap();
        } else {
            let review = openlaser_server::postflight::review(&shared).await.unwrap();
            openlaser_server::postflight::action(&shared, &review.notice.id, 0).await.unwrap();
        }
        until(&shared, 60, |d| {
            d.machine.operation.is_none()
                && d.machine.feedback.as_ref().is_some_and(|f| {
                    f.stationary
                        && (f.position_mm[0] - park[0]).abs() < 0.01
                        && (f.position_mm[1] - park[1]).abs() < 0.01
                })
        })
        .await;
        openlaser_server::placement::prepare(&shared).await.unwrap();
        machine::compile(&shared, false).await.unwrap();
        origins.push(shared.lock().await.document().draft.unwrap().origin.unwrap());
        common::run(&shared).await.unwrap();
        until(&shared, 60, |d| {
            d.machine.program.as_ref().is_some_and(|p| p.state == ProgramState::Completed)
                && d.message
                    .as_ref()
                    .is_some_and(|m| m.text.contains(&format!("column {} of 5 next", column + 2)))
        })
        .await;
    }
    for origin in &origins {
        assert!(
            (origin[0] - 120.).abs() < 0.02 && (origin[1] - 80.).abs() < 0.02,
            "every column from the first one's origin: {origins:?}"
        );
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// The focus test cuts one column per start, the focus to set named before
/// each, the outline with the last; then nothing is left to cut.
#[tokio::test]
async fn the_focus_test_cuts_one_column_per_start() {
    use openlaser_controller::state::ProgramState;
    let (simulator, shared) = start("cut-coupon-focus").await;
    simulator.control().time_scale(8.);
    let recipe = {
        let mut c = shared.lock().await;
        let recipe = c
            .add_recipe(&NewRecipe {
                name: "Edelstahl".into(),
                laser: LaserMode::Fiber,
                thickness_mm: 3.,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        c.update_recipe(
            &recipe.id,
            RecipeChange {
                attributes: [
                    ("CutHeight".into(), "1".into()),
                    ("OpenLaserManualFocus".into(), "-1".into()),
                ]
                .into(),
                ..Default::default()
            },
        )
        .unwrap();
        recipe.id
    };
    shared
        .lock()
        .await
        .cut_coupon(CutCoupon { recipe, kind: CutCouponKind::Focus, changes: None })
        .unwrap();
    let run = shared.lock().await.cut_run().unwrap();
    let focus = run.focus.clone().unwrap();
    assert_eq!(focus.values, [-3., -2., -1., 0., 1.]);
    assert_eq!(run.cells[0].changes["CutHeight"], "0.6");
    assert_eq!(run.cells[24].changes["CutHeight"], "1.4");
    assert_eq!(run.cells[1].changes["OpenLaserManualFocus"], "-2");
    let message = |c: &openlaser_server::coordinator::Coordinator| {
        c.document().message.map(|m| m.text).unwrap_or_default()
    };
    assert!(message(&*shared.lock().await).contains("column 1 of 5 next. Set the focus to -3 mm"));
    machine::prepare(&shared).await.unwrap();
    shared.lock().await.set_origin([100., 100.]).unwrap();
    connect::connect(&shared).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed).await;
    let mut cut = Vec::new();
    for column in 0..5 {
        machine::compile(&shared, false).await.unwrap();
        let compiled = shared.lock().await.document().draft.unwrap().compiled.clone().unwrap();
        let sources: Vec<usize> = compiled.plan.iter().map(|p| p.instances[0].source).collect();
        let mut expected: Vec<usize> = (0..5).map(|row| row * 5 + column).collect();
        if column == 4 {
            expected.push(25);
        }
        assert_eq!(sources, expected, "column {column}");
        cut.extend(sources);
        common::run(&shared).await.unwrap();
        let next = if column < 4 {
            format!("column {} of 5 next", column + 2)
        } else {
            "all columns cut".into()
        };
        until(&shared, 60, |d| {
            d.machine.program.as_ref().is_some_and(|p| p.state == ProgramState::Completed)
                && d.message.as_ref().is_some_and(|m| m.text.contains(&next))
        })
        .await;
        let progress = shared.lock().await.cut_run().unwrap().focus.unwrap();
        assert_eq!(progress.column, column + 1);
        let text = message(&*shared.lock().await);
        assert!(text.contains(&next), "{text}");
    }
    cut.sort_unstable();
    assert_eq!(cut, (0..26).collect::<Vec<_>>(), "every strip once, the outline once");
    let left = match machine::compile(&shared, false).await {
        Ok(()) => shared
            .lock()
            .await
            .document()
            .draft
            .unwrap()
            .compiled
            .as_ref()
            .map_or(0, |c| c.plan.len()),
        Err(_) => 0,
    };
    assert_eq!(left, 0, "nothing is left to cut");
    assert!(common::run(&shared).await.is_err(), "a further start cuts nothing again");
    openlaser_server::shutdown(&shared).await.unwrap();
}
