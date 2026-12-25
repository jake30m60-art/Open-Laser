// SPDX-License-Identifier: GPL-3.0-or-later
//! An open door with the door alarm set to running only, as Mlaser offers
//! it: homing, moving and following work, the laser does not fire.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "known simulator fixtures")]
mod common;

use common::{config, fixture, scratch, seed, until};
use openlaser_controller::Simulator;
use openlaser_core::LaserMode;
use openlaser_server::bindings::Files;
use openlaser_server::coordinator::{NewRecipe, Values};
use openlaser_server::{Coordinator, connect, machine};

#[tokio::test]
async fn an_open_door_stops_only_the_laser() {
    // The fixture's door on input 4, armed while running only.
    let xml = std::fs::read_to_string(fixture("xml/harness-backup.xml")).unwrap();
    let xml = xml.replace("AlarmDIStr='Door#4#1#0,", "AlarmDIStr='Door#4#1#1,");
    let backup = scratch("door-backup").join("backup.xml");
    std::fs::write(&backup, xml).unwrap();
    let simulator = Simulator::start().await.unwrap();
    let mut configuration = config("door", simulator.config());
    configuration.files = Files { backup: Some(backup) };
    let shared = Coordinator::start(configuration).unwrap();
    seed(&shared, &simulator).await;
    // Door open: the active-low input low.
    simulator.control().input(4, Some(false));
    connect::connect(&shared).await.unwrap();
    machine::home(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.session.homed && d.machine.operation.is_none()).await;
    machine::follow(&shared, None).await.unwrap();
    machine::raise_head(&shared).await.unwrap();
    until(&shared, 10, |d| d.machine.operation.is_none()).await;

    // A frame of a prepared job runs with the door open; it never fires.
    {
        let bytes = std::fs::read(fixture("dxf/plate-with-holes.dxf")).unwrap();
        let mut c = shared.lock().await;
        let part = c.import_part("plate.dxf", &bytes).unwrap();
        let recipe = c
            .add_recipe(&NewRecipe {
                name: "Steel".into(),
                laser: LaserMode::Fiber,
                thickness_mm: 2.,
                values: Values::Bank(1),
                gas: None,
            })
            .unwrap();
        c.open_part(&part.id).unwrap();
        c.set_recipe(&recipe.id).unwrap();
    }
    machine::prepare(&shared).await.unwrap();
    shared.lock().await.set_origin([100., 100.]).unwrap();
    common::calibrate(&shared).await;
    machine::compile(&shared, false).await.unwrap();
    machine::frame(&shared).await.unwrap();
    until(&shared, 20, |d| d.message.as_ref().is_some_and(|m| m.text == "Frame finished")).await;
    assert!(shared.lock().await.document().machine.alarms.is_empty());

    let error = machine::pulse(&shared, 100, 10).await.unwrap_err().to_string();
    assert!(error.contains("door"), "{error}");
    let error = machine::run(&shared).await.unwrap_err().to_string();
    assert!(error.contains("door"), "{error}");
    let readiness = shared.lock().await.document().readiness.clone();
    assert!(!readiness.run.ok);
    assert!(readiness.home.ok, "{:?}", readiness.home);

    // Door shut: the laser's gate no longer names it.
    simulator.control().input(4, Some(true));
    until(&shared, 10, |d| d.readiness.run.reason.as_deref().is_none_or(|r| !r.contains("door")))
        .await;
}
