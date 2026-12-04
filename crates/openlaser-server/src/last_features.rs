// SPDX-License-Identifier: GPL-3.0-or-later

//! The machining the operator set last, kept apart from the library so a
//! new job starts from it even before any job was saved.

use openlaser_core::features::Features;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "last-features.json";

/// The last machining set on any job, and when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Last {
    /// Reusable machining: no picked places or layer choices.
    pub features: Features,
    /// Seconds since the epoch.
    pub at: u64,
}

/// The saved machining, if any could be read.
#[must_use]
pub fn open(root: &Path) -> Option<Last> {
    let bytes = std::fs::read(root.join(FILE)).ok()?;
    serde_json::from_slice(&bytes)
        .map_err(|error| tracing::warn!(%error, "last machining unreadable"))
        .ok()
}

/// Keeps `features` as the last machining set; failures only warn. Leads
/// switched off on one job keep the shape chosen before, so the next job
/// starts with it again: only choosing other leads replaces it.
pub fn save(root: &Path, features: &Features, previous: Option<&Last>) -> Last {
    let mut features = features.reusable();
    if features.leads.is_none() {
        features.leads = previous.and_then(|p| p.features.leads.clone());
    }
    let last = Last { features, at: openlaser_library::now() };
    match serde_json::to_vec_pretty(&last) {
        Ok(bytes) => {
            if let Err(error) = openlaser_library::atomic_write(&root.join(FILE), &bytes) {
                tracing::warn!(%error, "last machining not saved");
            }
        }
        Err(error) => tracing::warn!(%error, "last machining not saved"),
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_machining_is_kept_without_picked_places() {
        let root = std::env::temp_dir().join(format!("openlaser-last-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(open(&root).is_none());
        let mut features = Features::default();
        features.start.spots.push(openlaser_core::features::Spot { contour: 0, fraction: 0.5 });
        let saved = save(&root, &features, None);
        assert!(saved.features.start.spots.is_empty());
        assert_eq!(open(&root).unwrap(), saved);
        let leads: openlaser_core::features::Leads = serde_json::from_value(serde_json::json!({
            "side": "auto", "clearance": 1.3, "closed_only": true,
            "entry": {"shape": "line_arc", "length": 0.5, "radius": 1.0, "angle": 90.0},
            "exit": null, "overrides": []
        }))
        .unwrap();
        features.leads = Some(leads.clone());
        let chosen = save(&root, &features, Some(&saved));
        features.leads = None;
        assert_eq!(save(&root, &features, Some(&chosen)).features.leads, Some(leads));
        std::fs::remove_dir_all(root).ok();
    }
}
