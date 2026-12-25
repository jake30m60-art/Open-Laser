// SPDX-License-Identifier: GPL-3.0-or-later
//! Large format over the loopback controller: a panel longer than the Y
//! travel is cut in sections, the sheet pushed on and found again by the
//! crosses the section before engraved.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known simulator fixtures")]
mod common;

use common::{fixture, seed, until};
use openlaser_controller::Simulator;
use openlaser_core::LaserMode;
use openlaser_core::features::Features;
use openlaser_core::nesting::NestStock;
use openlaser_server::bindings::Files;
use openlaser_server::coordinator::{Config, NewRecipe, Shared, Values};
use openlaser_server::document::{Compiled, Document, DraftView, PathKind};
use openlaser_server::inventory::NewStock;
use openlaser_server::nesting::StockChoice;
use openlaser_server::placement::PlacementChange;
use openlaser_server::sections::{MarkPlace, SectionsChange, SectionsView};
use openlaser_server::{Coordinator, connect, machine};
use std::sync::Arc;

/// The panel, in millimetres: two sections long, narrow enough that the
/// ways between the crosses are short.
const WIDTH: f64 = 200.;
const LENGTH: f64 = 1300.;

/// Works a change out as the API does.
async fn change(shared: &Shared, change: SectionsChange) -> openlaser_server::Result<()> {
    shared.lock().await.change_sections(change)?;
    machine::prepare(shared).await
}

fn view(document: &Document) -> SectionsView {
    document.draft.as_ref().unwrap().sections.clone().expect("divided")
}

async fn sections(shared: &Shared) -> SectionsView {
    view(&shared.lock().await.document())
}

/// The simulator with a machine whose slow jog is fast: the ways to the
/// crosses are not what is tested.
fn quick(name: &str, simulator: &Simulator) -> Config {
    let mut config = common::config(name, simulator.config());
    let backup = std::fs::read_to_string(fixture("xml/harness-backup.xml")).unwrap();
    let quick = backup.replace("JogSlowSpeed='20'", "JogSlowSpeed='500'");
    assert_ne!(quick, backup);
    let file = config.data_dir.join("quick-backup.xml");
    std::fs::write(&file, quick).unwrap();
    config.files = Files { backup: Some(file) };
    config
}

/// Homed, with the panel open and a recipe chosen.
async fn ready(shared: &Shared, simulator: &Simulator) {
    seed(shared, simulator).await;
    simulator.control().time_scale(100.);
    connect::connect(shared).await.unwrap();
    machine::home(shared).await.unwrap();
    until(shared, 10, |d| d.machine.session.homed && d.machine.operation.is_none()).await;
}

async fn panel(name: &str) -> (Simulator, Shared) {
    panel_with(name, "").await
}

/// The panel with more shapes drawn beside it.
async fn panel_with(name: &str, more: &str) -> (Simulator, Shared) {
    let shapes = format!(
        r#"<path d="M0 0H{WIDTH}V{LENGTH}H0Z"/><circle cx="100" cy="100" r="20"/><circle cx="100" cy="1200" r="20"/>{more}"#
    );
    let (simulator, shared) = divided(name, LENGTH, &shapes).await;
    let draft = shared.lock().await.document().draft.unwrap();
    assert_eq!(view_count(draft.sections.as_ref()), 2, "{:?}", draft.error);
    (simulator, shared)
}

/// These shapes on a drawing as wide as the panel and `length` long, divided.
async fn divided(name: &str, length: f64, shapes: &str) -> (Simulator, Shared) {
    let simulator = Simulator::start().await.unwrap();
    let shared = Coordinator::start(quick(name, &simulator)).unwrap();
    ready(&shared, &simulator).await;
    {
        let mut c = shared.lock().await;
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}mm" height="{length}mm" viewBox="0 0 {WIDTH} {length}">{shapes}</svg>"#
        );
        let part = c.import_part("panel.svg", svg.as_bytes()).unwrap();
        let recipe = c
            .add_recipe(&NewRecipe {
                name: "Steel".into(),
                laser: LaserMode::Fiber,
                thickness_mm: 1.,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        c.open_part(&part.id).unwrap();
        c.set_recipe(&recipe.id).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    change(&shared, SectionsChange::On {}).await.unwrap();
    (simulator, shared)
}

fn view_count(sections: Option<&SectionsView>) -> usize {
    sections.map_or(0, |s| s.sections.len())
}

/// Lays the panel's front-left corner near the machine's and cuts the first
/// section. Nothing but the run itself is asked for: the next section is
/// prepared by itself.
async fn first_section(shared: &Shared) {
    let extent = shared.lock().await.document().bindings.unwrap().extent;
    shared.lock().await.set_origin([extent[0][0] + 40., extent[1][0] + 10.]).unwrap();
    machine::compile(shared, false).await.unwrap();
    common::run(shared).await.unwrap();
    cut(shared, 1).await;
}

/// Waits until `done` sections are cut and what follows is worked out.
async fn cut(shared: &Shared, done: usize) {
    until(shared, 60, |d| {
        d.machine.operation.is_none()
            && d.draft.as_ref().is_some_and(|draft| {
                draft.error.is_none()
                    && draft.sections.as_ref().is_some_and(|s| s.done == done)
                    && view_count(draft.sections.as_ref()) > 1
            })
    })
    .await;
}

/// Stands the head on a point and takes it as a cross.
async fn find(shared: &Shared, mark: usize, at: [f64; 2]) {
    machine::go_xy(shared, at).await.unwrap();
    stands(shared, at).await;
    change(shared, SectionsChange::Found { mark }).await.unwrap();
}

async fn stands(shared: &Shared, at: [f64; 2]) {
    until(shared, 30, |d| {
        d.machine.operation.is_none()
            && d.machine.feedback.as_ref().is_some_and(|f| {
                f.stationary && (f.position_mm[0] - at[0]).hypot(f.position_mm[1] - at[1]) < 0.02
            })
    })
    .await;
}

/// Every cut point of the compiled section in machine coordinates.
async fn cut_points(shared: &Shared) -> Vec<[f64; 2]> {
    let draft = shared.lock().await.document().draft.unwrap();
    let zero = draft.sheet_offset.unwrap();
    let compiled = draft.compiled.clone().unwrap();
    compiled
        .moves
        .iter()
        .filter(|m| !matches!(m.kind, PathKind::Travel))
        .flat_map(|m| m.points.iter().map(move |p| [p[0] + zero[0], p[1] + zero[1]]))
        .collect()
}

#[tokio::test]
async fn a_long_panel_is_cut_in_sections_found_by_their_crosses() {
    let (_simulator, shared) = panel("sections").await;
    let crosses = sections(&shared).await.sections[0].marks.unwrap();
    let mark = sections(&shared).await.mark.unwrap();
    assert_eq!(mark.attributes["CutHeight"], "1", "low, for a fine line");
    first_section(&shared).await;

    // Nothing runs before the sheet is found, and nothing else places it.
    machine::compile(&shared, false).await.unwrap();
    let refused = common::run(&shared).await.unwrap_err().to_string();
    assert!(refused.contains("both crosses"), "{refused}");
    assert!(shared.lock().await.set_origin([50., 50.]).is_err());
    let now = sections(&shared).await;
    assert_eq!((now.active, now.done, now.aligned), (1, 1, false));
    assert!(now.push.unwrap() > 300., "{:?}", now.push);

    // The sheet lies 3 mm off and turned by 0.4°.
    let targets = now.targets.unwrap();
    let turn = 0.4f64.to_radians();
    let lies = |p: [f64; 2]| {
        let from = [p[0] - targets[0][0], p[1] - targets[0][1]];
        [
            targets[0][0] + 3. + turn.cos() * from[0] - turn.sin() * from[1],
            targets[0][1] - 2. + turn.sin() * from[0] + turn.cos() * from[1],
        ]
    };
    // First a wrong second cross: refused, and nothing is aligned.
    find(&shared, 0, lies(targets[0])).await;
    let wrong = lies(targets[1]);
    find(&shared, 1, [wrong[0] - 4., wrong[1]]).await;
    let now = sections(&shared).await;
    assert!(!now.aligned && now.found == [false; 2]);
    let message = shared.lock().await.document().message.unwrap();
    assert!(message.error && message.text.contains("nearer together"), "{}", message.text);
    find(&shared, 0, lies(targets[0])).await;
    find(&shared, 1, lies(targets[1])).await;
    let now = sections(&shared).await;
    assert!(now.aligned && now.distance_off.unwrap().abs() < 0.05, "{:?}", now.distance_off);
    for (found, real) in now.targets.unwrap().iter().zip(targets.map(lies)) {
        assert!((found[0] - real[0]).hypot(found[1] - real[1]) < 0.05, "{found:?} {real:?}");
    }

    // The far corner of the panel is cut where it lies on the turned sheet.
    machine::compile(&shared, false).await.unwrap();
    let from = [0. - crosses[0][0], LENGTH - crosses[0][1]];
    let corner = lies([targets[0][0] + from[0], targets[0][1] + from[1]]);
    let nearest = cut_points(&shared)
        .await
        .iter()
        .map(|p| (p[0] - corner[0]).hypot(p[1] - corner[1]))
        .fold(f64::INFINITY, f64::min);
    assert!(nearest < 0.5, "the panel's corner is {nearest} mm off");
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    let again = common::run(&shared).await.unwrap_err().to_string();
    assert!(again.contains("every section"), "{again}");

    // A new sheet starts over.
    change(&shared, SectionsChange::Restart {}).await.unwrap();
    let now = sections(&shared).await;
    assert_eq!((now.active, now.done, now.started, now.own_boundaries), (0, 0, false, false));
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// A sheet from the rack: it is pushed on with its job, comes off the rack
/// once, with the last section, and is recorded then as one sheet that lacks
/// what every section cut. Its time and pierces are those of all sections.
#[tokio::test]
async fn a_sheet_cut_in_sections_is_one_sheet() {
    let beside = r#"<path d="M210 1170H240V1200H210Z"/>"#;
    let (_simulator, shared) = panel_with("sections-sheet", beside).await;
    let rack = {
        let mut c = shared.lock().await;
        let new = NewStock {
            material: "Steel".into(),
            thickness_mm: 1.,
            laser: LaserMode::Fiber,
            width_mm: 330.,
            height_mm: 1360.,
            quantity: 2,
            folder: None,
        };
        let rack = c.add_stock(new).unwrap();
        c.set_stock(StockChoice::Rectangle { width: 330., height: 1360., min: None }).unwrap();
        rack
    };
    machine::prepare(&shared).await.unwrap();
    let on_rack = |c: &Coordinator| c.inventory.iter().find(|i| i.id == rack).unwrap().quantity;
    // Where the sheet's corner lies about the drawing.
    let corner = |draft: &DraftView| {
        let (at, zero) = (draft.sheet_corner.unwrap(), draft.sheet_offset.unwrap());
        [at[0] - zero[0], at[1] - zero[1]]
    };
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3;

    let extent = shared.lock().await.document().bindings.unwrap().extent;
    shared.lock().await.set_origin([extent[0][0] + 40., extent[1][0] + 10.]).unwrap();
    machine::compile(&shared, false).await.unwrap();
    let draft = shared.lock().await.document().draft.unwrap();
    assert!(near(corner(&draft), [-40., -10.]), "{:?}", corner(&draft));
    let [left, right] = draft.sections.as_ref().unwrap().sections[0].marks.unwrap();
    assert!(left[0] > -40. && right[0] < 290., "on the sheet: {left:?} {right:?}");
    let first = draft.compiled.clone().unwrap();
    let whole = first.whole.clone().unwrap();
    change(&shared, SectionsChange::Show { section: 1 }).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    let last = shared.lock().await.document().draft.unwrap().compiled.clone().unwrap();
    assert!((whole.seconds - first.seconds - last.seconds).abs() < 1e-6, "{whole:?}");
    assert_eq!(whole.usage.pierces, first.usage.pierces + last.usage.pierces);
    assert!((last.whole.as_ref().unwrap().seconds - whole.seconds).abs() < 1e-6);
    change(&shared, SectionsChange::Show { section: 0 }).await.unwrap();

    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 1).await;
    let c = shared.lock().await;
    let document = c.document();
    assert!(document.completed_sheet.is_none(), "the sheet is not done with yet");
    assert_eq!(on_rack(&c), 2);
    assert!(near(corner(document.draft.as_ref().unwrap()), [-40., -10.]), "pushed on with the job");
    drop(c);

    // It lies a little off and turned; the cut still keeps to it.
    let targets = sections(&shared).await.targets.unwrap();
    find(&shared, 0, [targets[0][0] + 2., targets[0][1] - 1.]).await;
    find(&shared, 1, [targets[1][0] + 2., targets[1][1] + 0.5]).await;
    assert!(sections(&shared).await.aligned);
    machine::compile(&shared, false).await.unwrap();
    let draft = shared.lock().await.document().draft.unwrap();
    assert!(near(corner(&draft), [-40., -10.]), "{:?} {:?}", corner(&draft), draft.error);
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    let c = shared.lock().await;
    assert_eq!(on_rack(&c), 1, "one sheet, not one for each section");
    let sheet = c.sheet_view(&c.document().completed_sheet.unwrap()).unwrap();
    assert_eq!((sheet.bounds.width(), sheet.bounds.height()), (330., 1360.));
    assert_eq!(sheet.cutouts.len(), 2, "the panel, and the part only the first section cut");
    drop(c);

    // The work lies on the next sheet as it did on this one.
    change(&shared, SectionsChange::Restart {}).await.unwrap();
    let draft = shared.lock().await.document().draft.unwrap();
    let Some(NestStock::Rectangle { bounds }) = draft.nesting.as_ref().map(|n| &n.stock) else {
        panic!("{:?}", draft.nesting)
    };
    assert!(near(bounds.min.into(), [-40., -10.]) && draft.sheet_corner.is_none());
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// The head drives to a cross and lights it; the light stays on while the
/// head is moved by hand, and is off before the section is cut.
#[tokio::test]
async fn the_head_lights_the_cross_it_drives_to() {
    let (_simulator, shared) = panel("sections-light").await;
    assert!(machine::go_cross(&shared, 0).await.is_err(), "no cross to find yet");
    first_section(&shared).await;
    let expected = sections(&shared).await.targets.unwrap();
    for (mark, by) in [(0, 12.), (1, 0.4)] {
        let target = sections(&shared).await.targets.unwrap()[mark];
        machine::go_cross(&shared, mark).await.unwrap();
        stands(&shared, target).await;
        until(&shared, 5, |d| d.machine.light).await;
        machine::go_xy(&shared, [target[0] + by, target[1]]).await.unwrap();
        stands(&shared, [target[0] + by, target[1]]).await;
        assert!(shared.lock().await.document().machine.light, "a move by hand keeps it on");
        change(&shared, SectionsChange::Found { mark }).await.unwrap();
        if mark == 0 {
            // The other cross is looked for as far off as the first one was.
            let now = sections(&shared).await.targets.unwrap()[1];
            let off = [now[0] - expected[1][0], now[1] - expected[1][1]];
            assert!((off[0] - 12.).abs() < 0.03 && off[1].abs() < 0.03, "{off:?}");
        }
    }
    assert!(sections(&shared).await.aligned);
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    assert!(!shared.lock().await.document().machine.light);
    cut(&shared, 2).await;
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// A sheet cut in part is still under way after a restart, and while it has
/// not been moved the section before can be cut again.
#[tokio::test]
async fn progress_survives_a_restart_and_a_section_can_be_taken_up_again() {
    let simulator = Simulator::start().await.unwrap();
    let (_simulator, shared) = panel("sections-restart").await;
    change(&shared, SectionsChange::Boundaries { at: Some(vec![700.]) }).await.unwrap();
    first_section(&shared).await;
    let before = sections(&shared).await;
    let data = shared.lock().await.config.data_dir.clone();
    openlaser_server::shutdown(&shared).await.unwrap();
    drop(shared);

    let mut config = quick("sections-restarted", &simulator);
    config.data_dir = data;
    let shared = Coordinator::start(config).unwrap();
    ready(&shared, &simulator).await;
    machine::prepare(&shared).await.unwrap();
    let now = sections(&shared).await;
    assert_eq!((now.active, now.done, now.started), (1, 1, true));
    assert_eq!(now.targets, before.targets);
    assert_eq!(now.sections[0].marks, before.sections[0].marks);

    assert!(now.can_go_back);
    change(&shared, SectionsChange::Back {}).await.unwrap();
    let now = sections(&shared).await;
    assert_eq!((now.active, now.done, now.blocked), (0, 0, None));
    let origin = shared.lock().await.document().draft.unwrap().origin.unwrap();
    let extent = shared.lock().await.document().bindings.unwrap().extent;
    let first = [extent[0][0] + 40., extent[1][0] + 10.];
    assert!((origin[0] - first[0]).hypot(origin[1] - first[1]) < 1e-6, "{origin:?}");
    // The division stays as it was cut, and so does the origin.
    assert!(change(&shared, SectionsChange::Boundaries { at: None }).await.is_err());
    assert!(shared.lock().await.set_origin([50., 50.]).is_err());
    // Taken as cut again by hand, the next one is up.
    change(&shared, SectionsChange::Cut {}).await.unwrap();
    assert_eq!(sections(&shared).await.targets, before.targets);
    // A new sheet is divided where the boundary was put by hand.
    change(&shared, SectionsChange::Restart {}).await.unwrap();
    let now = sections(&shared).await;
    assert!(now.own_boundaries && !now.own_marks && !now.started);
    assert!((now.sections[0].to - 700.).abs() < 1e-9, "{}", now.sections[0].to);
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Changes the job's machining and prepares it anew.
async fn machining(shared: &Shared, edit: impl FnOnce(&mut Features)) {
    {
        let mut c = shared.lock().await;
        let mut features = c.document().draft.unwrap().features.clone();
        edit(&mut features);
        c.set_features(features).unwrap();
    }
    machine::prepare(shared).await.unwrap();
}

async fn compiled(shared: &Shared) -> Arc<Compiled> {
    machine::compile(shared, false).await.unwrap();
    shared.lock().await.document().draft.unwrap().compiled.clone().unwrap()
}

/// Finds both crosses of a sheet that lies `off` from where it was expected.
async fn align(shared: &Shared, off: [f64; 2]) {
    let targets = sections(shared).await.targets.unwrap();
    for (mark, at) in targets.into_iter().enumerate() {
        find(shared, mark, [at[0] + off[0], at[1] + off[1]]).await;
    }
    assert!(sections(shared).await.aligned);
}

async fn done(shared: &Shared) -> (usize, usize) {
    let now = sections(shared).await;
    (now.active, now.done)
}

/// Several passes go through the sheet in every section; its crosses are
/// engraved once, as they would burn wide otherwise.
#[tokio::test]
async fn several_passes_cut_every_section_and_engrave_the_crosses_once() {
    let (_simulator, shared) = panel("sections-passes").await;
    // The strokes of the crosses run first; the head goes over them once.
    let strokes = |c: &Compiled| {
        let short = |points: &[[f64; 2]]| {
            let [first, .., last] = points else { return false };
            ((first[0] - last[0]).hypot(first[1] - last[1]) - 10.).abs() < 0.1
        };
        c.moves.iter().filter(|m| m.kind == PathKind::Cut && short(&m.points)).count()
    };
    let once = compiled(&shared).await;
    assert_eq!(strokes(&once), 4, "two crosses of two strokes");
    machining(&shared, |features| features.passes = Some(3)).await;
    let thrice = compiled(&shared).await;
    assert_eq!(strokes(&thrice), 4, "engraved once");
    assert_eq!(thrice.pierces.len(), once.pierces.len(), "later passes run in the kerf");
    let (single, triple) = (once.usage.cut.0, thrice.usage.cut.0);
    let engraved = 40.;
    let more = (triple - engraved) - 3. * (single - engraved);
    assert!(more.abs() < 1., "{single} mm, then {triple} mm");
    let whole = |c: &Compiled| c.whole.as_ref().unwrap().usage.cut.0 - engraved;
    assert!((whole(&thrice) - 3. * whole(&once)).abs() < 1.);

    first_section(&shared).await;
    align(&shared, [1., -2.]).await;
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// A small series at a stop on the table: every sheet begins at the same
/// place, is pushed on a little differently, and comes off the rack once.
#[tokio::test]
async fn sheet_after_sheet_begins_at_the_same_stop() {
    const SHEETS: u32 = 3;
    let (_simulator, shared) = panel("sections-series").await;
    let rack = {
        let mut c = shared.lock().await;
        let new = NewStock {
            material: "Steel".into(),
            thickness_mm: 1.,
            laser: LaserMode::Fiber,
            width_mm: 330.,
            height_mm: 1360.,
            quantity: SHEETS,
            folder: None,
        };
        let rack = c.add_stock(new).unwrap();
        c.set_stock(StockChoice::Rectangle { width: 330., height: 1360., min: None }).unwrap();
        rack
    };
    machine::prepare(&shared).await.unwrap();
    let extent = shared.lock().await.document().bindings.unwrap().extent;
    let stop = [extent[0][0] + 45., extent[1][0] + 12.];
    shared.lock().await.change_placement(PlacementChange::Fixed { origin: stop }).unwrap();
    machine::prepare(&shared).await.unwrap();
    for sheet in 0..SHEETS {
        assert_eq!(done(&shared).await, (0, 0));
        let origin = shared.lock().await.document().draft.unwrap().origin.unwrap();
        assert!((origin[0] - stop[0]).hypot(origin[1] - stop[1]) < 1e-6, "{sheet}: {origin:?}");
        machine::compile(&shared, false).await.unwrap();
        common::run(&shared).await.unwrap();
        cut(&shared, 1).await;
        let by = f64::from(sheet);
        align(&shared, [by - 1., 3. - 2. * by]).await;
        // The far corner is cut where it lies on this sheet.
        let draft = shared.lock().await.document().draft.unwrap();
        let zero = draft.sheet_offset.unwrap();
        machine::compile(&shared, false).await.unwrap();
        let nearest = cut_points(&shared)
            .await
            .iter()
            .map(|p| (p[0] - zero[0]).hypot(p[1] - zero[1] - LENGTH))
            .fold(f64::INFINITY, f64::min);
        assert!(nearest < 0.5, "{sheet}: the panel's corner is {nearest} mm off");
        common::run(&shared).await.unwrap();
        cut(&shared, 2).await;
        let left = shared.lock().await.inventory.iter().find(|i| i.id == rack).unwrap().quantity;
        assert_eq!(left, SHEETS - 1 - sheet, "one sheet each");
        change(&shared, SectionsChange::Restart {}).await.unwrap();
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// A section that is paused goes on and then counts; one that is stopped
/// does not, and is cut again where its sheet was found.
#[tokio::test]
async fn a_paused_section_goes_on_and_a_stopped_one_is_cut_again() {
    let (simulator, shared) = panel("sections-pause").await;
    let control = simulator.control();
    let extent = shared.lock().await.document().bindings.unwrap().extent;
    shared.lock().await.set_origin([extent[0][0] + 40., extent[1][0] + 10.]).unwrap();
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    common::well_into_a_cut(&control).await;
    machine::hold(&shared).await.unwrap();
    until(&shared, 10, |d| d.can_resume && d.machine.operation.is_none()).await;
    assert_eq!(done(&shared).await, (0, 0));
    for refused in [SectionsChange::Cut {}, SectionsChange::Restart {}, SectionsChange::Off {}] {
        assert!(change(&shared, refused).await.is_err(), "the paused run goes first");
    }
    control.time_scale(100.);
    common::resume(&shared).await.unwrap();
    cut(&shared, 1).await;

    align(&shared, [0., 4.]).await;
    let found = sections(&shared).await.targets;
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    common::well_into_a_cut(&control).await;
    machine::stop(&shared).await.unwrap();
    control.time_scale(100.);
    until(&shared, 20, |d| d.recovery.is_none() && d.machine.operation.is_none()).await;
    let now = sections(&shared).await;
    assert_eq!((now.done, now.aligned, now.blocked), (1, true, None));
    assert_eq!(now.targets, found, "the sheet still lies there");
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Neither a dry run nor framing counts as cutting the section.
#[tokio::test]
async fn dry_runs_and_frames_do_not_cut_a_section() {
    let (_simulator, shared) = panel("sections-dry").await;
    let settled = |d: &Document| {
        d.machine.operation.is_none()
            && d.machine
                .program
                .as_ref()
                .is_some_and(|p| p.state == openlaser_controller::state::ProgramState::Completed)
    };
    let try_out = async |shared: &Shared| {
        machine::compile(shared, true).await.unwrap();
        common::run(shared).await.unwrap();
        until(shared, 60, settled).await;
        machine::compile(shared, false).await.unwrap();
        machine::frame(shared).await.unwrap();
        until(shared, 60, settled).await;
    };
    let extent = shared.lock().await.document().bindings.unwrap().extent;
    shared.lock().await.set_origin([extent[0][0] + 40., extent[1][0] + 10.]).unwrap();
    try_out(&shared).await;
    assert_eq!(done(&shared).await, (0, 0));
    assert!(!sections(&shared).await.started, "nothing of the sheet is cut");
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 1).await;
    align(&shared, [0., 0.]).await;
    try_out(&shared).await;
    let now = sections(&shared).await;
    assert_eq!((now.done, now.aligned), (1, true));
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// While the sheet has not moved, the section cut last is cut again: all of
/// it, or only a contour that did not come through.
#[tokio::test]
async fn a_section_is_cut_again_where_it_lay() {
    let (_simulator, shared) = panel("sections-again").await;
    first_section(&shared).await;
    let expected = sections(&shared).await.targets;
    change(&shared, SectionsChange::Back {}).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    common::run(&shared).await.unwrap();
    cut(&shared, 1).await;
    assert_eq!(sections(&shared).await.targets, expected);

    // Only the hole of the first section: it is cut where it lies, and the
    // section stays up until it is said to be cut.
    change(&shared, SectionsChange::Back {}).await.unwrap();
    let whole = sections(&shared).await;
    machining(&shared, |features| features.only_contours = Some(vec![1])).await;
    let other = sections(&shared).await;
    assert_eq!(other.sections[0].marks, whole.sections[0].marks);
    assert_eq!(other.sections[1].to.to_bits(), whole.sections[1].to.to_bits());
    let blocked = other.blocked.unwrap();
    assert!(blocked.contains("Cut everything"), "the other hole is farther on: {blocked}");
    machining(&shared, |features| features.only_contours = Some(vec![2])).await;
    assert_eq!(sections(&shared).await.blocked, None);
    let compiled = compiled(&shared).await;
    assert!(compiled.usage.cut.0 < 200., "the hole, not the panel: {} mm", compiled.usage.cut.0);
    common::run(&shared).await.unwrap();
    until(&shared, 60, |d| {
        d.machine.operation.is_none()
            && d.message.as_ref().is_some_and(|m| m.text.contains("Only the selection"))
    })
    .await;
    assert_eq!(done(&shared).await, (0, 0));
    machining(&shared, |features| features.only_contours = None).await;
    change(&shared, SectionsChange::Cut {}).await.unwrap();
    assert_eq!(sections(&shared).await.targets, expected);

    // The last one too, with the sheet still found.
    align(&shared, [2., 1.]).await;
    let found = sections(&shared).await.targets;
    for _ in 0..2 {
        machine::compile(&shared, false).await.unwrap();
        common::run(&shared).await.unwrap();
        cut(&shared, 2).await;
        change(&shared, SectionsChange::Back {}).await.unwrap();
        let now = sections(&shared).await;
        assert_eq!((now.active, now.done, now.aligned), (1, 1, true));
        assert_eq!(now.targets, found);
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Parts far apart leave a section without cuts between them. It still
/// engraves its crosses, as the one after it is found by them.
#[tokio::test]
async fn a_section_without_cuts_engraves_its_crosses() {
    let far = r#"<path d="M20 20H180V60H20Z"/><path d="M20 1840H180V1880H20Z"/>"#;
    let (_simulator, shared) = divided("sections-empty", 1900., far).await;
    let cuts: Vec<_> = sections(&shared).await.sections.iter().map(|s| s.cuts).collect();
    assert_eq!(cuts, [1, 0, 1]);
    first_section(&shared).await;
    align(&shared, [1., 0.]).await;
    let now = sections(&shared).await;
    assert_eq!((now.active, now.blocked), (1, None));
    let crosses = compiled(&shared).await;
    assert_eq!(crosses.pierces.len(), 4, "two crosses of two strokes");
    common::run(&shared).await.unwrap();
    cut(&shared, 2).await;
    align(&shared, [-1., 2.]).await;
    assert!(compiled(&shared).await.usage.cut.0 > 150.);
    common::run(&shared).await.unwrap();
    cut(&shared, 3).await;
    openlaser_server::shutdown(&shared).await.unwrap();
}

/// Cutting only a selection does not count as the section.
#[tokio::test]
async fn a_selection_does_not_finish_the_section() {
    let (_simulator, shared) = panel("sections-selection").await;
    // A selection too long for the table is divided as the whole panel is.
    let divided = |view: &SectionsView| -> Vec<_> {
        view.sections.iter().map(|s| (s.from, s.to, s.marks)).collect()
    };
    let whole = sections(&shared).await;
    machining(&shared, |features| features.only_contours = Some(vec![0])).await;
    let outline = sections(&shared).await;
    assert_eq!(divided(&outline), divided(&whole));
    assert_eq!(outline.sections.iter().map(|s| s.cuts).sum::<usize>(), 2, "without the holes");
    machining(&shared, |features| features.only_contours = Some(vec![1])).await;
    // The hole alone needs one section only, so nothing is held up.
    let now = sections(&shared).await;
    assert_eq!((now.sections.len(), now.blocked), (1, None));
    change(&shared, SectionsChange::Off {}).await.unwrap();
    openlaser_server::shutdown(&shared).await.unwrap();
}

#[tokio::test]
async fn the_division_can_be_set_by_hand_and_undone() {
    let (_simulator, shared) = panel("sections-hand").await;
    change(&shared, SectionsChange::Boundaries { at: Some(vec![700.]) }).await.unwrap();
    let now = sections(&shared).await;
    assert!((now.sections[0].to - 700.).abs() < 1e-9 && now.own_boundaries);
    // Longer than this the head would not reach the crosses past it.
    let longest = now.longest;
    change(&shared, SectionsChange::Boundaries { at: Some(vec![longest]) }).await.unwrap();
    assert_eq!(sections(&shared).await.blocked, None);
    change(&shared, SectionsChange::Boundaries { at: Some(vec![700.]) }).await.unwrap();
    for wrong in [vec![-5.], vec![2000.], vec![100.], vec![longest + 1.], vec![700., 600.]] {
        assert!(change(&shared, SectionsChange::Boundaries { at: Some(wrong) }).await.is_err());
    }
    let values = [("CutSpeed".to_owned(), "60".to_owned()), ("CutHeight".into(), "0.8".into())];
    change(&shared, SectionsChange::Values { values: values.into() }).await.unwrap();
    assert_eq!(sections(&shared).await.mark.unwrap().attributes["CutHeight"], "0.8");
    let odd = [("LaserOnDelay".to_owned(), "1".to_owned())];
    assert!(change(&shared, SectionsChange::Values { values: odd.into() }).await.is_err());
    let [left, right] = now.sections[0].marks.unwrap();
    assert_eq!(left[1].to_bits(), right[1].to_bits(), "both on one line along X");
    let place = MarkPlace { boundary: 0, mark: 0, to: [50., 730.] };
    change(&shared, SectionsChange::Mark { at: Some(place) }).await.unwrap();
    // The other one comes along to the same height and stays beside the panel.
    assert_eq!(sections(&shared).await.sections[0].marks, Some([[50., 730.], [right[0], 730.]]));
    let far = MarkPlace { boundary: 0, mark: 0, to: [50., 830.] };
    assert!(change(&shared, SectionsChange::Mark { at: Some(far) }).await.is_err());
    // Moving one boundary leaves the crosses put at another where they are,
    // and the section that is shown up.
    let boundaries = |at: [f64; 2]| SectionsChange::Boundaries { at: Some(at.into()) };
    change(&shared, boundaries([500., 900.])).await.unwrap();
    let place = MarkPlace { boundary: 0, mark: 0, to: [50., 530.] };
    change(&shared, SectionsChange::Mark { at: Some(place) }).await.unwrap();
    change(&shared, SectionsChange::Show { section: 1 }).await.unwrap();
    let before = sections(&shared).await;
    change(&shared, boundaries([500., 950.])).await.unwrap();
    let after = sections(&shared).await;
    assert_eq!((after.active, after.own_marks), (1, true));
    assert_eq!(after.sections[0].marks, before.sections[0].marks);
    let [left, right] = after.sections[1].marks.unwrap();
    assert!(left[1] > 950. && left[1].to_bits() == right[1].to_bits(), "{left:?} {right:?}");
    change(&shared, boundaries([480., 950.])).await.unwrap();
    let moved = sections(&shared).await;
    assert!(moved.sections[0].marks.unwrap()[0][1] < 530.);
    assert_eq!(moved.sections[1].marks, after.sections[1].marks);
    change(&shared, SectionsChange::Boundaries { at: Some(vec![700.]) }).await.unwrap();
    assert!(!sections(&shared).await.own_marks, "another division places all of them anew");
    let long =
        SectionsChange::Settings { max_length: 5000., overlap: 1., edge: 20., mark_size: 10. };
    assert!(change(&shared, long).await.is_err());
    change(&shared, SectionsChange::Show { section: 1 }).await.unwrap();
    machine::compile(&shared, false).await.unwrap();
    let refused = common::run(&shared).await.unwrap_err().to_string();
    assert!(refused.contains("cut next"), "{refused}");
    change(&shared, SectionsChange::Off {}).await.unwrap();
    assert!(shared.lock().await.document().draft.unwrap().sections.is_none());
    shared.lock().await.undo().unwrap();
    machine::prepare(&shared).await.unwrap();
    assert_eq!(sections(&shared).await.sections.len(), 2, "Undo brings it back");
    // Lying across, it is turned to lie along.
    change(&shared, SectionsChange::Turn {}).await.unwrap();
    let bounds = |d: &Document| d.draft.as_ref().unwrap().preview.as_ref().unwrap().bounds.unwrap();
    let across = bounds(&shared.lock().await.document());
    assert!((across.width() - LENGTH).abs() < 1e-3 && (across.height() - WIDTH).abs() < 1e-3);
    assert!(across.min.x.abs() < 1e-3 && across.min.y.abs() < 1e-3, "its corner stays");
    assert_eq!(sections(&shared).await.sections.len(), 1, "short enough for one section now");
    openlaser_server::shutdown(&shared).await.unwrap();
}
