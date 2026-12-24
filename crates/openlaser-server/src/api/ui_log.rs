// SPDX-License-Identifier: GPL-3.0-or-later

//! The operator log: what the screen showed and what was pressed on it,
//! written into the server log beside what the machine did, so a problem
//! in use can be followed afterwards. Only names of buttons, views and
//! messages arrive here, never what was typed into a field. Nothing leaves
//! this computer.

use super::{Reply, ok};
use crate::coordinator::Shared;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

pub(super) fn routes() -> Router<Shared> {
    Router::new().route("/api/ui-log", post(record))
}

/// The most events one report may carry; the screen sends every few
/// seconds, so more means something runs wild.
const MAX_EVENTS: usize = 100;
/// The longest text kept per event.
const MAX_TEXT: usize = 300;

/// One thing that happened on the screen.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UiEvent {
    /// Milliseconds since the page opened.
    at: u64,
    /// What kind: `view`, `press`, `message`, `error`, `ask`, `answer`, `crash`.
    kind: String,
    /// What it said or was called.
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    events: Vec<UiEvent>,
}

/// `text` on one line, without control characters, cut to `limit` characters.
fn clean(text: &str, limit: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    flat.chars().take(limit).collect()
}

async fn record(headers: HeaderMap, Json(report): Json<Report>) -> Reply {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    let client = clean(header("x-openlaser-client"), 12);
    let device = clean(header("x-openlaser-name"), 40);
    for event in report.events.iter().take(MAX_EVENTS) {
        tracing::info!(
            target: "openlaser::ui",
            %client,
            %device,
            at_ms = event.at,
            kind = %clean(&event.kind, 12),
            text = %clean(&event.text, MAX_TEXT),
            "screen"
        );
    }
    if report.events.len() > MAX_EVENTS {
        tracing::warn!(target: "openlaser::ui", %client, dropped = report.events.len() - MAX_EVENTS, "screen log report too long");
    }
    Ok(ok())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn texts_are_kept_on_one_short_line() {
        assert_eq!(clean("Fokus\n  auf\t-1 mm", 100), "Fokus auf -1 mm");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(clean("Düse ✓", 10), "Düse ✓");
    }
}
