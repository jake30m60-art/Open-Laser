// SPDX-License-Identifier: GPL-3.0-or-later

//! Bundled source preservation, distinct nozzle variants and editable setup.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "isolated material library fixtures")]
mod common;

use openlaser_core::LaserMode;
use openlaser_server::{Coordinator, coordinator::RecipeChange, machine};

/// Who tries OpenLaser without a machine has the practice machine file and
/// the bundled recipes: every one of them makes a job with it.
#[tokio::test]
async fn the_practice_machine_takes_every_bundled_recipe() {
    let mut config = common::config("practice-machine", openlaser_controller::Config::machine());
    // As the simulator in the release package is set up.
    config.co2_manual_focus = false;
    let shared = Coordinator::start(config).unwrap();
    let recipes = {
        let mut c = shared.lock().await;
        c.seed_defaults();
        let bytes = std::fs::read(common::fixture("dxf/minimal-line.dxf")).unwrap();
        let part = c.import_part("line.dxf", &bytes).unwrap();
        c.open_part(&part.id).unwrap();
        c.document().library.recipes.clone()
    };
    assert_eq!(recipes.len(), 60);
    for recipe in recipes {
        shared.lock().await.set_recipe(&recipe.id).unwrap();
        machine::compile(&shared, false)
            .await
            .unwrap_or_else(|e| panic!("{} {} mm: {e}", recipe.name, recipe.thickness_mm));
    }
    openlaser_server::shutdown(&shared).await.unwrap();
}

#[tokio::test]
async fn bundled_metals_preserve_source_values_and_setup_edits_survive_restart() {
    let shared = Coordinator::start(common::config(
        "bundled-metals",
        openlaser_controller::Config::machine(),
    ))
    .unwrap();
    let (config, edited_id, removed_id) = {
        let mut c = shared.lock().await;
        c.seed_defaults();
        let doc = c.document();
        let engraving = |r: &&openlaser_server::document::RecipeView| {
            r.attributes.get("OpenLaserProcess").is_some_and(|p| p == "engrave")
        };
        let metals: Vec<_> = doc
            .library
            .recipes
            .iter()
            .filter(|r| r.laser == LaserMode::Fiber && !engraving(r))
            .collect();
        assert_eq!(metals.len(), 50);
        // The CO2 sample, the metals and nine engraving starting recipes.
        assert_eq!(doc.library.recipes.len(), 60);
        assert_eq!(doc.library.recipes.iter().filter(engraving).count(), 9);
        for recipe in &metals {
            assert!(recipe.photo.is_none(), "bundled recipes use the default material artwork");
            assert!(recipe.attributes.contains_key("OpenLaserNozzleDiameter"));
            assert!(recipe.attributes.contains_key("OpenLaserNozzleType"));
            assert!(recipe.attributes.contains_key("OpenLaserManualFocus"));
            let saved = c.library.recipe(&recipe.id).unwrap();
            let original = std::fs::read(
                c.config.data_dir.join("originals").join(saved.source_sha256.as_ref().unwrap()),
            )
            .unwrap();
            let source = openlaser_xml::layer_file::parse(&original).unwrap();
            for (key, value) in &source.attributes {
                let kept = recipe.attributes.get(key);
                // Air and nitrogen pressures written in MPa arrive in bar.
                let in_bar = key.contains("Pressure")
                    && value.parse::<f64>().is_ok_and(|v| v > 0. && v < 2.)
                    && kept
                        .and_then(|k| k.parse::<f64>().ok())
                        .zip(value.parse::<f64>().ok())
                        .is_some_and(|(k, v)| (k - v * 10.).abs() < 1e-9);
                assert!(kept == Some(value) || in_bar, "{}: {key}", recipe.name);
            }
        }
        let variants: Vec<_> = metals
            .iter()
            .filter(|r| {
                r.name == "Stainless Steel"
                    && (r.thickness_mm - 3.).abs() < f64::EPSILON
                    && r.gas == "N2"
            })
            .collect();
        assert_eq!(variants.len(), 2, "both nozzle variants remain selectable");
        let chosen =
            variants.iter().find(|r| r.attributes["OpenLaserNozzleDiameter"] == "2.0").unwrap();
        assert_eq!(chosen.attributes["OpenLaserManualFocus"], "-5");
        assert_eq!(chosen.attributes["CutFocusPos"], "0");
        let id = chosen.id.clone();
        let removed = metals.iter().find(|r| r.id != id).unwrap().id.clone();
        c.update_recipe(
            &id,
            RecipeChange {
                attributes: [
                    ("OpenLaserNozzleDiameter".into(), "1.5".into()),
                    ("OpenLaserNozzleType".into(), "double".into()),
                    ("OpenLaserManualFocus".into(), "-4".into()),
                ]
                .into(),
                ..RecipeChange::default()
            },
        )
        .unwrap();
        c.remove_recipe(&removed).unwrap();
        c.seed_defaults();
        // One metal removed stays removed; the engraving recipes stay too.
        assert_eq!(c.document().library.recipes.len(), 59);
        (c.config.clone(), id, removed)
    };
    openlaser_server::shutdown(&shared).await.unwrap();
    let reopened = Coordinator::start(config).unwrap();
    {
        let mut c = reopened.lock().await;
        c.seed_defaults();
        let doc = c.document();
        let edited = doc.library.recipes.iter().find(|r| r.id == edited_id).unwrap();
        assert_eq!(edited.attributes["OpenLaserNozzleDiameter"], "1.5");
        assert_eq!(edited.attributes["OpenLaserNozzleType"], "double");
        assert_eq!(edited.attributes["OpenLaserManualFocus"], "-4");
        assert_eq!(edited.attributes["CutFocusPos"], "0");
        assert!(!doc.library.recipes.iter().any(|r| r.id == removed_id));
        // CO2 blows the air its files name, also after a restart: on these
        // machines the valve fiber cuts with may hold nitrogen, or nothing.
        let co2: Vec<_> =
            doc.library.recipes.iter().filter(|r| r.laser == LaserMode::Co2).collect();
        assert_eq!(co2.len(), 5);
        assert!(co2.iter().all(|r| r.attributes["CutGasType"] == "3"));
    }
    openlaser_server::shutdown(&reopened).await.unwrap();
}
