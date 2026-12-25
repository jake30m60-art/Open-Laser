// SPDX-License-Identifier: GPL-3.0-or-later
//! A contour cut several times without stopping, paused and resumed over the
//! loopback controller: its rounds lie on one another, so where the head
//! stands does not say which of them it was in.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known simulator fixtures")]
mod common;

use common::{start, until};
use openlaser_controller::simulator::Control;
use openlaser_controller::state::ProgramState;
use openlaser_core::LaserMode;
use openlaser_core::features::Features;
use openlaser_server::coordinator::{NewRecipe, Shared, Values};
use openlaser_server::{connect, machine};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How far the head has gone with the beam on, millimetres.
fn measure(control: Control) -> (Arc<Mutex<f64>>, Arc<AtomicBool>) {
    let (cut, done) = (Arc::new(Mutex::new(0.)), Arc::new(AtomicBool::new(false)));
    let (length, over) = (cut.clone(), done.clone());
    std::thread::spawn(move || {
        let mut last: Option<[f64; 2]> = None;
        while !over.load(Ordering::Relaxed) {
            let view = control.view();
            let at = [view.position_mm[0], view.position_mm[1]];
            if view.pwm.iter().any(|p| p[1] > 0) {
                if let Some(from) = last {
                    *length.lock().unwrap() += (at[0] - from[0]).hypot(at[1] - from[1]);
                }
                last = Some(at);
            } else {
                last = None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    (cut, done)
}

/// A square of 20 mm, cut three times round, ready to start.
async fn ready(name: &str) -> (openlaser_controller::Simulator, Shared) {
    let (simulator, shared) = start(name).await;
    connect::connect(&shared).await.unwrap();
    {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="20mm"
            viewBox="0 0 20 20"><path d="M0 0H20V20H0Z"/></svg>"#;
        let mut c = shared.lock().await;
        let part = c.import_part("square.svg", svg).unwrap();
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
        let features = c.document().draft.unwrap().features.clone();
        c.set_features(Features { passes: Some(3), ..features }).unwrap();
    }
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed && d.machine.operation.is_none()).await;
    machine::calibrate(&shared).await.unwrap();
    until(&shared, 10, |d| d.calibration.current && d.machine.operation.is_none()).await;
    machine::prepare(&shared).await.unwrap();
    shared.lock().await.set_origin([300., 300.]).unwrap();
    machine::compile(&shared, false).await.unwrap();
    (simulator, shared)
}

#[tokio::test]
async fn a_pause_goes_on_in_the_round_it_stopped_in() {
    let (simulator, shared) = ready("pass-pause").await;
    let control = simulator.control();
    let (cut, over) = measure(control.clone());
    // In time with the machine, as the pause goes by where the head is seen.
    control.time_scale(1.);
    common::run(&shared).await.unwrap();
    let cut_so_far = || *cut.lock().unwrap();
    // Three rounds of 80 mm: one pause in the second, one in the third.
    for (after, round) in [(100., 1.), (190., 2.)] {
        until(&shared, 60, |_| cut_so_far() > after).await;
        machine::hold(&shared).await.unwrap();
        until(&shared, 20, |d| {
            d.machine.program.as_ref().is_some_and(|p| p.state == ProgramState::Held)
                && d.machine.operation.is_none()
                && d.recovery.as_ref().is_some_and(|r| r.selected.is_some() || r.problem.is_some())
        })
        .await;
        let doc = shared.lock().await.document();
        let recovery = doc.recovery.unwrap();
        assert!(doc.readiness.resume.ok, "{:?}, {:?}", doc.readiness.resume, recovery.problem);
        let at = recovery.last_pause.unwrap();
        let reached = at.fraction * recovery.steps[at.pass].length_mm;
        assert!(
            (reached - cut_so_far()).abs() < 15. && reached > 80. * round,
            "round {round}: the pause is put at {reached} mm, {} mm are cut",
            cut_so_far()
        );
        common::resume(&shared).await.unwrap();
    }
    until(&shared, 60, |d| {
        d.machine.program.as_ref().is_some_and(|p| p.state == ProgramState::Completed)
            && d.machine.operation.is_none()
    })
    .await;
    over.store(true, Ordering::Relaxed);
    let planned: f64 =
        shared.lock().await.document().recovery.unwrap().steps.iter().map(|s| s.length_mm).sum();
    assert!(planned > 235., "three rounds of 80 mm, not {planned} mm");
    assert!((cut_so_far() - planned).abs() < 15., "cut {} of {planned} mm", cut_so_far());
    openlaser_server::shutdown(&shared).await.unwrap();
}
