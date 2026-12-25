// SPDX-License-Identifier: GPL-3.0-or-later

//! The HTTP API.
//!
//! Every command is a `POST` with a JSON body, or the raw bytes of a file,
//! and answers `{ok: true}` or `{error: "..."}`. Long operations answer as
//! soon as they are started; their progress is in the state. The state is
//! served whole at `/api/state` and pushed as server-sent events from
//! `/api/events`, where the library, draft, bindings and files sections
//! are sent only when they change.

use crate::connect::{self, RouteChange};
use crate::coordinator::{ItemChange, NewRecipe, RecipeChange, RecipeImport, Shared};
use crate::machine;
use crate::ui::{self, UiDir};
use crate::{
    Error,
    document::{Document, RepairView},
};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};

pub(crate) mod browser;
mod gas;
mod machine_actions;
mod ui_log;
use openlaser_core::features::Features;
use openlaser_core::geometry::{Contour, Drawing, Transform};
use openlaser_library::Id;
use openlaser_prep::mend::{Mended, mend};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// The router with embedded assets, or `ui_dir` for development builds.
#[allow(clippy::too_many_lines, reason = "the route table is one list")]
pub fn router(shared: Shared, ui_dir: std::path::PathBuf, cad_dir: std::path::PathBuf) -> Router {
    Router::new()
        .merge(crate::alignment::routes())
        .route("/api/state", get(state))
        .route(
            "/api/fonts",
            get(fonts).post(import_font).layer(DefaultBodyLimit::max(openlaser_svg::MAX_BYTES)),
        )
        .route("/api/fonts/system", get(system_fonts).post(import_system_font))
        .route("/api/text/preview", post(preview_text))
        .route("/api/parts/text", post(import_text))
        .route("/api/library/history", get(edit_history))
        .route("/api/library/history/{action}", post(undo_saved))
        .route("/api/jobs/{id}/duplicate", post(duplicate_job))
        .route("/api/events", get(events))
        .route("/api/alarms/history", get(alarm_history))
        .route("/api/preflight", get(preflight_review))
        .route(
            "/api/preflight/preferences",
            get(preflight_preferences).post(save_preflight_preferences),
        )
        .route("/api/preflight/action", post(preflight_action))
        .route("/api/touch", post(save_touch))
        .route("/api/sheet-sizes", post(save_sheet_sizes))
        .route("/api/postflight", get(postflight_review))
        .route("/api/postflight/action", post(postflight_action))
        .route("/api/postflight/dismiss", post(dismiss_postflight))
        .route("/api/sheets", get(sheet_history))
        .route("/api/sheets/{id}", get(sheet_view).post(save_remnant))
        .route("/api/sheets/{id}/folder", post(set_remnant_folder))
        .route("/api/stock", post(add_stock))
        .route("/api/stock/{id}", post(change_stock).delete(remove_stock))
        .route("/api/jobs/{id}/cut-sheet", post(report_cut_sheet))
        .route("/api/parts", post(import_part))
        .route("/api/parts/image", post(import_image))
        .route("/api/parts/{id}/image", get(part_image))
        .route("/api/parts/review", post(review_part))
        .route("/api/parts/{id}", post(update_part).delete(remove_part))
        .route("/api/parts/{id}/drawing", get(part_drawing))
        .route("/api/parts/{id}/dxf", get(part_dxf))
        .route("/api/parts/{id}/sketch-source", get(part_sketch_source))
        .route("/api/sketches", get(list_sketches))
        .route("/api/sketches/removed", get(removed_sketches))
        .route("/api/sketches/{id}", get(get_sketch).post(save_sketch).delete(remove_sketch))
        .route("/api/sketches/{id}/restore", post(restore_sketch))
        .route("/api/sketches/{id}/folder", post(sketch_folder))
        .route("/api/draft/part/{id}/bridged", get(bridged_part_drawing))
        .route("/api/parts/{id}/sketch", post(save_part_sketch))
        .route("/api/draft/replace-part", post(replace_draft_part))
        .route("/api/parts/{id}/duplicate", post(duplicate_part))
        .route("/api/parts/{id}/repair", post(repair_part))
        .route("/api/drawings/repair", post(repair_drawing))
        .route("/api/folders", post(add_folder))
        .route("/api/folders/{id}", post(update_folder).delete(remove_folder))
        .route("/api/recipes", post(add_recipe))
        .route("/api/recipes/import", post(import_recipe))
        .route("/api/recipes/import/preview", post(preview_recipe))
        .route("/api/recipes/{id}", post(update_recipe).delete(remove_recipe))
        .route("/api/recipes/{id}/photo", post(set_photo))
        .route("/api/recipes/{id}/duplicate", post(duplicate_recipe))
        .route("/api/photos/{sha256}", get(photo))
        .route("/api/machine/files", post(import_machine_file))
        .route("/api/machine/settings", get(machine_settings).post(save_machine_settings))
        .route("/api/machine/correction", get(correction_view).post(correction_save))
        .route("/api/machine/correction/coupon", post(correction_coupon))
        .route("/api/machine/scan-offsets", get(scan_offsets_view).post(scan_offsets_save))
        .route("/api/machine/scan-offsets/coupon", post(scan_offsets_coupon))
        .route("/api/machine/cut-coupon", get(cut_run).post(cut_coupon))
        .route("/api/calibration", get(calibration))
        .route("/api/calibration/start", post(start_calibration))
        .route("/api/calibration/steps/{id}", get(calibration_choices))
        .route("/api/calibration/next", post(next_calibration))
        .route("/api/calibration/repeat", post(repeat_calibration))
        .route("/api/calibration/cancel", post(cancel_calibration))
        .route("/api/draft/manual-cut", post(manual_cut))
        .route("/api/machine/settings/read", post(read_machine_settings))
        .route("/api/machine/settings/write", post(write_machine_settings))
        .route("/api/machine/soft", get(download_soft).post(import_soft))
        .route("/api/backup", get(download_backup))
        .route("/api/machine/route", post(set_route))
        .route("/api/jobs/{id}", post(update_job).delete(remove_job))
        .route("/api/draft/part/{id}", post(open_part))
        .route("/api/draft/parts", post(open_parts))
        .route("/api/draft/parts/add", post(add_parts))
        .route("/api/drafts", get(pending_drafts))
        .route("/api/drafts/{key}", post(open_retained).delete(discard_draft))
        .route("/api/draft/merge", get(merge_review).post(resolve_merge))
        .route("/api/draft/job/{id}", post(open_job))
        .route("/api/draft/recipe/{id}", post(set_recipe))
        .route("/api/draft/features", post(set_features))
        .route("/api/draft/bridges/remove", post(remove_bridge))
        .route("/api/draft/layers", post(change_layers))
        .route("/api/draft/preflight", post(set_preflight))
        .route("/api/draft/copy/{id}", post(copy_features))
        .route("/api/draft/transform", post(transform))
        .route("/api/draft/add", post(add))
        .route("/api/draft/stock", post(set_stock))
        .route("/api/draft/sheet/{index}", post(select_sheet))
        .route("/api/draft/nest/{id}/sheet/{index}", get(nest_sheet))
        .route("/api/draft/nest", post(nest_start))
        .route("/api/draft/nest/{id}", get(nest_status).delete(nest_cancel))
        .route("/api/draft/nest/{id}/apply", post(nest_apply))
        .route("/api/draft", delete(close_draft))
        .route("/api/draft/remove", post(remove))
        .route("/api/draft/group", post(group))
        .route("/api/draft/ungroup", post(ungroup))
        .route("/api/draft/undo", post(undo))
        .route("/api/draft/redo", post(redo))
        .route("/api/recovery", post(recovery_change))
        .route("/api/recovery/program", get(recovery_program))
        .route("/api/draft/moves", get(draft_moves))
        .route("/api/recovery/prepare", post(recovery_prepare))
        .route("/api/recovery/move", post(recovery_move))
        .route("/api/draft/pick", post(pick))
        .route("/api/draft/preview", post(preview_features))
        .route("/api/draft/origin", post(set_origin))
        .route("/api/draft/placement", post(set_placement))
        .route("/api/draft/placement/prepare", post(prepare_placement))
        .route("/api/draft/anchor", post(set_anchor))
        .route("/api/draft/origin-point", post(set_origin_point))
        .route("/api/draft/sheet-origin", post(set_sheet_origin))
        .route("/api/sheet-cuts/clear", post(clear_sheet_cuts))
        .route("/api/draft/sections", post(change_sections))
        .route("/api/draft/compile", post(compile))
        .route("/api/draft/save", post(save_job))
        .merge(machine_actions::routes())
        .merge(gas::routes())
        .merge(ui_log::routes())
        .layer(DefaultBodyLimit::max(UPLOAD_LIMIT))
        .with_state(shared)
        .fallback(ui::serve)
        .with_state(UiDir(ui_dir))
        .merge(
            Router::new()
                .route("/solidcraft/{*path}", get(crate::cad::serve))
                .with_state(crate::cad::CadDir(cad_dir)),
        )
        .layer(axum::middleware::from_fn(browser::guard))
}

/// The largest upload accepted: a machine backup or a sample cut photo.
const UPLOAD_LIMIT: usize = 16 * 1024 * 1024;

/// An API failure as a response.
pub struct Failure(Error);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let status = match self.0 {
            Error::Request(_) => StatusCode::BAD_REQUEST,
            Error::Refused(_) => StatusCode::CONFLICT,
            Error::Missing(_) => StatusCode::NOT_FOUND,
        };
        (status, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self(error)
    }
}

type Reply = std::result::Result<Json<Value>, Failure>;

fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

async fn state(State(shared): State<Shared>) -> Json<Value> {
    Json(full(&shared.lock().await.document()))
}

async fn machine_settings(
    State(shared): State<Shared>,
) -> std::result::Result<Json<crate::parameter_settings::View>, Failure> {
    Ok(Json(crate::parameter_settings::view(&shared).await?))
}

async fn save_machine_settings(
    State(shared): State<Shared>,
    Json(change): Json<crate::parameter_settings::Change>,
) -> Reply {
    crate::parameter_settings::save(&shared, change).await?;
    Ok(ok())
}

async fn read_machine_settings(State(shared): State<Shared>) -> Reply {
    machine::parameters(&shared, false, None).await?;
    Ok(ok())
}

#[derive(Deserialize)]
struct SettingsWrite {
    expected: String,
}

async fn write_machine_settings(
    State(shared): State<Shared>,
    Json(change): Json<SettingsWrite>,
) -> Reply {
    machine::parameters(&shared, true, Some(&change.expected)).await?;
    Ok(ok())
}

/// The shortest time between two events to one screen.
const EVENT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

async fn events(
    State(shared): State<Shared>,
) -> Sse<impl tokio_stream::Stream<Item = std::result::Result<Event, std::convert::Infallible>>> {
    use tokio_stream::StreamExt as _;
    let documents = shared.lock().await.subscribe();
    // The big sections go out only when their revision moved.
    // The first event carries every section, whatever the revisions say,
    // so a page that reconnects after a restart starts from the truth.
    let mut sent = None;
    let closed = tokio_stream::wrappers::WatchStream::new(shared.closing.subscribe())
        .filter(|closed| *closed)
        .map(|_| None);
    // At most 20 events a second: a streaming program changes the machine's
    // state well over a hundred times a second, and each event makes every
    // screen rebuild. The watch keeps only the newest document, so a pause
    // merges what changed in between and the latest state always follows.
    let stream = tokio_stream::wrappers::WatchStream::new(documents)
        .throttle(EVENT_INTERVAL)
        .map(Some)
        .merge(closed)
        .take_while(Option::is_some)
        .filter_map(|document| document)
        .map(move |document| {
            let patch = crate::document::Patch { document: &document, previous: sent };
            let event = match Event::default().json_data(patch) {
                Ok(event) => {
                    sent = Some(document.revisions);
                    event
                }
                Err(error) => {
                    tracing::error!(%error, "state serialization");
                    Event::default().event("error").data("state serialization failed")
                }
            };
            Ok(event)
        });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn full(document: &Document) -> Value {
    serde_json::to_value(document).unwrap_or(Value::Null)
}

// Library -----------------------------------------------------------------------

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct FileImport {
    name: String,
    expected: Option<String>,
}

/// A drawing file to import, and how.
#[derive(Deserialize)]
struct PartImport {
    name: String,
    /// JSON [`crate::imports::ImportOptions`].
    options: Option<String>,
}

/// Parses an uploaded drawing off the lock.
async fn parse_part(
    shared: &Shared,
    request: &PartImport,
    body: axum::body::Bytes,
) -> Result<crate::imports::Import, Error> {
    let options = crate::imports::options(request.options.as_deref())?;
    let name = request.name.clone();
    let fonts = shared.lock().await.fonts.fonts.clone();
    tokio::task::spawn_blocking(move || crate::imports::part(&name, &body, &fonts, &options))
        .await
        .map_err(|e| Error::Refused(format!("import task: {e}")))?
}

async fn import_part(
    State(shared): State<Shared>,
    Query(request): Query<PartImport>,
    body: axum::body::Bytes,
) -> Reply {
    let import = parse_part(&shared, &request, body.clone()).await?;
    crate::imports::require_geometry(&import)?;
    let warnings = import.notices();
    let part = shared.lock().await.import_drawing(&request.name, &body, import)?;
    Ok(Json(json!({ "ok": true, "id": part.id, "warnings": warnings })))
}

#[derive(Deserialize)]
struct ImageImport {
    name: String,
    /// Pixels across and down.
    width: u32,
    height: u32,
    /// Millimetres across and down.
    width_mm: f64,
    height_mm: f64,
}

/// Imports an image to engrave. The body is its gray pixels, row by row
/// from the top, as the browser decoded the file.
async fn import_image(
    State(shared): State<Shared>,
    Query(request): Query<ImageImport>,
    body: axum::body::Bytes,
) -> Reply {
    let size = [request.width_mm, request.height_mm];
    if !size.iter().all(|v| v.is_finite() && (0.1..=5000.).contains(v)) {
        return Err(Error::Request("an image is 0.1 to 5000 mm on each side".into()).into());
    }
    let mut c = shared.lock().await;
    let part = c
        .library
        .add_image_part(&request.name, &body, (request.width, request.height), body.to_vec(), size)
        .map_err(Error::from)?;
    c.library_changed();
    Ok(Json(json!({ "ok": true, "id": part.id })))
}

/// A part's image as a gray bitmap, for the canvas.
async fn part_image(State(shared): State<Shared>, Path(id): Path<String>) -> Response {
    let result =
        shared.lock().await.library.part(&Id::from(id.as_str())).map_err(Error::from).and_then(
            |part| {
                part.image
                    .as_ref()
                    .map(|image| image.raster.bitmap())
                    .ok_or_else(|| Error::Missing("the part has no image".into()))
            },
        );
    match result {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/bmp")], bytes).into_response(),
        Err(error) => Failure(error).into_response(),
    }
}

/// What importing a file would make, without keeping it.
async fn review_part(
    State(shared): State<Shared>,
    Query(request): Query<PartImport>,
    body: axum::body::Bytes,
) -> Reply {
    let import = parse_part(&shared, &request, body).await?;
    let bed = shared
        .lock()
        .await
        .extent()
        .map(|[x, y]| [x[1] - x[0], y[1] - y[0]])
        .filter(|[w, h]| *w > 0. && *h > 0.);
    let name = request.name.clone();
    let review = tokio::task::spawn_blocking(move || crate::imports::review(&name, &import, bed))
        .await
        .map_err(|e| Error::Refused(format!("import task: {e}")))?;
    Ok(Json(serde_json::to_value(review).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn fonts(State(shared): State<Shared>) -> Reply {
    Ok(Json(json!({ "fonts": shared.lock().await.fonts.fonts.faces() })))
}

/// The fonts installed on this computer, to take into OpenLaser by name.
async fn system_fonts() -> Reply {
    let fonts = tokio::task::spawn_blocking(|| crate::font_store::system_fonts().to_vec())
        .await
        .map_err(|e| Error::Refused(format!("font list task: {e}")))?;
    Ok(Json(json!({ "fonts": fonts })))
}

#[derive(Deserialize)]
struct SystemFontChoice {
    file: String,
}

/// Imports an installed font as if its file were uploaded.
async fn import_system_font(
    State(shared): State<Shared>,
    Json(choice): Json<SystemFontChoice>,
) -> Reply {
    let file = choice.file;
    let bytes = tokio::task::spawn_blocking(move || {
        if !crate::font_store::system_fonts().iter().any(|f| f.file == file) {
            return Err(Error::Request("that font is not installed on this computer".into()));
        }
        std::fs::read(&file)
            .map(|b| (file, b))
            .map_err(|e| Error::Refused(format!("read font: {e}")))
    })
    .await
    .map_err(|e| Error::Refused(format!("font task: {e}")))??;
    let (name, body) = bytes;
    let name = std::path::Path::new(&name)
        .file_name()
        .map_or_else(|| "font.ttf".into(), |n| n.to_string_lossy().into_owned());
    import_font(State(shared), Query(Named { name }), axum::body::Bytes::from(body)).await
}

async fn import_font(
    State(shared): State<Shared>,
    Query(named): Query<Named>,
    body: axum::body::Bytes,
) -> Reply {
    // A disconnected browser must not abandon a durable font commit before
    // publishing it, or let a competing upload overwrite its saved index.
    let (faces, existing) = tokio::spawn(async move {
        let _upload = shared.font_import.lock().await;
        let store = shared.lock().await.fonts.clone();
        let (store, faces, existing) =
            tokio::task::spawn_blocking(move || store.import(&named.name, &body))
                .await
                .map_err(|e| Error::Refused(format!("font import task: {e}")))??;
        shared.lock().await.fonts = store;
        Ok::<_, Error>((faces, existing))
    })
    .await
    .map_err(|e| Error::Refused(format!("font import task: {e}")))??;
    Ok(Json(json!({ "ok": true, "fonts": faces, "existing": existing })))
}

#[derive(Deserialize)]
struct TextInput {
    #[serde(flatten)]
    text: openlaser_svg::Text,
    font: Option<String>,
}

impl TextInput {
    fn svg(&self, fonts: &openlaser_svg::Fonts) -> openlaser_svg::Result<String> {
        self.font
            .as_deref()
            .map_or_else(|| self.text.svg(), |id| self.text.svg_with_font(fonts.face(id)?))
    }
}

async fn preview_text(State(shared): State<Shared>, Json(text): Json<TextInput>) -> Reply {
    let fonts = shared.lock().await.fonts.fonts.clone();
    let imported = tokio::task::spawn_blocking(move || {
        openlaser_svg::import_with_fonts(text.svg(&fonts)?.as_bytes(), &fonts)
    })
    .await
    .map_err(|e| Error::Refused(format!("text task: {e}")))?
    .map_err(|e| Error::Request(e.to_string()))?;
    let bounds =
        imported.drawing.bounds().ok_or_else(|| Error::Request("text has no outlines".into()))?;
    Ok(Json(json!({
        "outline": crate::draft::outline(&imported.drawing, 128),
        "width": bounds.width(), "height": bounds.height(),
        "contours": imported.drawing.contours.len(), "warnings": imported.warnings
    })))
}

#[derive(Deserialize)]
struct NewText {
    name: String,
    text: TextInput,
}

async fn import_text(State(shared): State<Shared>, Json(request): Json<NewText>) -> Reply {
    let fonts = shared.lock().await.fonts.fonts.clone();
    let (source, imported) = tokio::task::spawn_blocking(move || {
        let source = request.text.svg(&fonts)?;
        let imported = openlaser_svg::import_with_fonts(source.as_bytes(), &fonts)?;
        Ok::<_, openlaser_svg::Error>((source, imported))
    })
    .await
    .map_err(|e| Error::Refused(format!("text task: {e}")))?
    .map_err(|e| Error::Request(e.to_string()))?;
    let warnings = imported.warnings.clone();
    let part = shared.lock().await.import_drawing(
        &format!("{}.svg", request.name),
        source.as_bytes(),
        crate::imports::Import {
            drawing: imported.drawing,
            warnings: imported.warnings,
            ..crate::imports::Import::default()
        },
    )?;
    Ok(Json(json!({ "ok": true, "id": part.id, "warnings": warnings })))
}

async fn update_part(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<ItemChange>,
) -> Reply {
    shared.lock().await.update_part(&Id::from(id.as_str()), change)?;
    Ok(ok())
}

#[derive(Deserialize)]
struct Thickness {
    thickness_mm: f64,
}

async fn duplicate_recipe(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<Thickness>,
) -> Reply {
    let copy = shared.lock().await.duplicate_recipe(&Id::from(id.as_str()), body.thickness_mm)?;
    Ok(Json(json!({ "ok": true, "id": copy.id })))
}

async fn duplicate_part(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let copy = shared.lock().await.duplicate_part(&Id::from(id.as_str()))?;
    Ok(Json(json!({ "ok": true, "id": copy.id })))
}

/// Original source curves for editing, never flattened preview or compensated cuts.
async fn part_drawing(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let c = shared.lock().await;
    let part = c.library.part(&Id::from(id.as_str())).map_err(Error::from)?;
    Ok(Json(json!({ "name": part.name, "drawing": part.drawing, "sketch": part.sketch })))
}

/// A part's drawing as a clean DXF: its lines and arcs as LINE, ARC and
/// CIRCLE entities on their layers, in millimetres.
async fn part_dxf(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let c = shared.lock().await;
    let part = c.library.part(&Id::from(id.as_str())).map_err(Error::from)?;
    Ok(Json(json!({ "name": part.name, "dxf": openlaser_dxf::write(&part.drawing) })))
}

/// A part's curves as its DXF file draws them, ellipses and splines kept,
/// for the sketch editor. None when the part is not a DXF as imported:
/// a repaired or otherwise changed part edits as its drawing.
async fn part_sketch_source(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let (bytes, drawing) = {
        let c = shared.lock().await;
        let part = c.library.part(&Id::from(id.as_str())).map_err(Error::from)?;
        let dxf = std::path::Path::new(&part.file_name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dxf"));
        if !dxf || part.sketch.is_some() {
            return Ok(Json(json!({ "curves": null })));
        }
        let Ok(bytes) = c.library.original(&part.sha256) else {
            return Ok(Json(json!({ "curves": null })));
        };
        (bytes, part.drawing.clone())
    };
    let curves = tokio::task::spawn_blocking(move || {
        let options = openlaser_dxf::Options::default();
        let raw = openlaser_dxf::import_with(&bytes, &options).ok()?.drawing;
        let as_drawn = raw == *drawing;
        if !as_drawn && crate::imports::cleaned(&raw).is_none_or(|c| c.drawing != *drawing) {
            return None;
        }
        let curves = openlaser_dxf::sketch_with(&bytes, &options).ok()?.curves;
        // A file cleaned on import edits as its clean drawing, not as its
        // short lines, unless it draws curves only the file has exactly.
        let exact = curves.iter().any(|(_, primitive)| {
            matches!(
                primitive,
                openlaser_dxf::Primitive::Ellipse { .. } | openlaser_dxf::Primitive::Spline { .. }
            )
        });
        (as_drawn || exact).then_some(curves)
    })
    .await
    .map_err(|e| Error::Refused(format!("sketch source task: {e}")))?;
    let p = |p: openlaser_core::geometry::Point| [p.x, p.y];
    let curves = curves.map(|curves| {
        curves
            .into_iter()
            .map(|(layer, primitive)| match primitive {
                openlaser_dxf::Primitive::Line { start, end }
                | openlaser_dxf::Primitive::Arc(openlaser_core::geometry::Curve::Line { start, end }) => {
                    json!({ "layer": layer, "kind": "line", "start": p(start), "end": p(end) })
                }
                openlaser_dxf::Primitive::Arc(openlaser_core::geometry::Curve::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep,
                }) => json!({ "layer": layer, "kind": "arc", "center": p(center), "radius": radius, "start_angle": start_angle, "sweep": sweep }),
                openlaser_dxf::Primitive::Ellipse { center, major, minor_radius, start, end } => {
                    json!({ "layer": layer, "kind": "ellipse", "center": p(center), "major": p(major), "minor_radius": minor_radius, "start": start, "end": end })
                }
                openlaser_dxf::Primitive::Spline { degree, knots, poles, weights } => {
                    json!({ "layer": layer, "kind": "spline", "degree": degree, "knots": knots, "poles": poles.into_iter().map(p).collect::<Vec<_>>(), "weights": weights })
                }
            })
            .collect::<Vec<_>>()
    });
    Ok(Json(json!({ "curves": curves })))
}

async fn list_sketches(State(shared): State<Shared>) -> Reply {
    Ok(Json(json!({ "sketches": shared.lock().await.sketches.list() })))
}

async fn removed_sketches(State(shared): State<Shared>) -> Reply {
    Ok(Json(json!({ "sketches": shared.lock().await.sketches.removed() })))
}

async fn get_sketch(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    Ok(Json(json!({ "sketch": shared.lock().await.sketches.get(&id)? })))
}

/// Saves a sketch. Sketches are drawings, not machine actions, so any
/// screen may keep its own; the id ties a save to the sketch it edits.
async fn save_sketch(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(mut document): Json<crate::sketch_store::SketchDocument>,
) -> Reply {
    document.id = id;
    let saved = shared.lock().await.sketches.save(document)?;
    Ok(Json(json!({ "ok": true, "updated": saved.updated })))
}

#[derive(Deserialize)]
struct SketchFolder {
    folder: Option<String>,
}

async fn sketch_folder(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<SketchFolder>,
) -> Reply {
    let c = shared.lock().await;
    if let Some(folder) = &change.folder
        && !c.library.folders().iter().any(|f| f.id.to_string() == *folder)
    {
        return Err(Error::Request("that folder is not in the library".into()).into());
    }
    let saved = c.sketches.set_folder(&id, change.folder)?;
    Ok(Json(json!({ "ok": true, "updated": saved.updated })))
}

async fn remove_sketch(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.sketches.remove(&id)?;
    Ok(ok())
}

async fn restore_sketch(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    Ok(Json(json!({ "sketch": shared.lock().await.sketches.restore(&id)? })))
}

/// The part with the open job's bridges cut into it, for the sketch; null
/// when no bridge lies on it alone.
async fn bridged_part_drawing(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let c = shared.lock().await;
    let draft = c.draft.as_ref().ok_or_else(|| Error::Refused("open a part first".into()))?;
    let drawing = draft.bridged_part(&Id::from(id.as_str()))?;
    Ok(Json(json!({ "drawing": drawing })))
}

/// Retain editable sketch geometry, constraints and dimensions with the part.
async fn save_part_sketch(
    State(shared): State<Shared>,
    Path(id): Path<Id>,
    Json(sketch): Json<Value>,
) -> Reply {
    if !["points", "entities", "constraints"]
        .iter()
        .all(|key| sketch.get(key).is_some_and(Value::is_array))
        || sketch.get("next").and_then(Value::as_u64).is_none()
    {
        return Err(Error::Request("invalid sketch document".into()).into());
    }
    let mut c = shared.lock().await;
    c.library.update_part(&id, |part| part.sketch = Some(sketch)).map_err(Error::from)?;
    c.library_changed();
    Ok(ok())
}
#[derive(Deserialize)]
struct ReplacePart {
    old: Id,
    new: Id,
}
async fn replace_draft_part(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<ReplacePart>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.replace_draft_part(&request.old, &request.new)?;
        Ok(json!({"ok":true}))
    })
    .await
}

/// How to repair a drawing.
#[derive(Clone, Copy, Deserialize)]
struct RepairOptions {
    /// Millimetres; zero leaves the lines as drawn, absent takes what suits
    /// the drawing.
    smoothing: Option<f64>,
    /// Whether wide gaps are closed too.
    #[serde(default)]
    wide: bool,
}

#[derive(Deserialize)]
struct RepairDrawing {
    contours: Vec<Contour>,
    /// Those that are one exact curve, such as a spline, written as lines.
    #[serde(default)]
    exact: Vec<usize>,
    #[serde(flatten)]
    options: RepairOptions,
}

#[derive(Deserialize)]
struct RepairPart {
    #[serde(flatten)]
    options: RepairOptions,
    /// The name of the part to keep the result as; absent only shows it.
    name: Option<String>,
}

/// Repairs off the coordinator lock; only saving the result takes it again.
async fn mended(
    drawing: Arc<Drawing>,
    RepairOptions { smoothing, wide }: RepairOptions,
    exact: Vec<usize>,
) -> Result<Mended, Error> {
    tokio::task::spawn_blocking(move || {
        let options = openlaser_prep::mend::Options { smoothing, wide, exact };
        mend(&drawing, &options).map_err(Error::from)
    })
    .await
    .map_err(|error| Error::Refused(format!("repair task: {error}")))?
}

/// What repairing the lines of a sketch does; the sketch takes it over itself.
async fn repair_drawing(Json(request): Json<RepairDrawing>) -> Reply {
    let drawing = Arc::new(Drawing { contours: request.contours });
    let view = RepairView::from(mended(drawing, request.options, request.exact).await?);
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn repair_part(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(request): Json<RepairPart>,
) -> Reply {
    let id = Id::from(id.as_str());
    let drawing = shared.lock().await.library.part(&id).map_err(Error::from)?.drawing.clone();
    let result = mended(drawing, request.options, Vec::new()).await?;
    let view = match request.name {
        Some(name) => shared.lock().await.repaired_part(&id, result, &name)?,
        None => result.into(),
    };
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn remove_part(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.remove_part(&Id::from(id.as_str()))?;
    Ok(ok())
}

#[derive(Deserialize)]
struct NewFolder {
    name: String,
    parent: Option<Id>,
}

async fn add_folder(State(shared): State<Shared>, Json(new): Json<NewFolder>) -> Reply {
    let id = shared.lock().await.add_folder(&new.name, new.parent)?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

async fn update_folder(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<ItemChange>,
) -> Reply {
    shared.lock().await.update_folder(&Id::from(id.as_str()), change)?;
    Ok(ok())
}

async fn remove_folder(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.remove_folder(&Id::from(id.as_str()))?;
    Ok(ok())
}

async fn add_recipe(State(shared): State<Shared>, Json(new): Json<NewRecipe>) -> Reply {
    let recipe = shared.lock().await.add_recipe(&new)?;
    Ok(Json(json!({ "ok": true, "id": recipe.id })))
}

async fn update_recipe(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<RecipeChange>,
) -> Reply {
    let taken = shared.lock().await.update_recipe(&Id::from(id.as_str()), change)?;
    // An edit to the open job's recipe marks it for preparation; rebuild it
    // now rather than at the next draft edit.
    crate::machine::refresh(&shared).await;
    Ok(Json(json!({ "ok": true, "in_job": taken })))
}

async fn remove_recipe(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.remove_recipe(&Id::from(id.as_str()))?;
    Ok(ok())
}

async fn import_recipe(
    State(shared): State<Shared>,
    Query(options): Query<RecipeImport>,
    body: axum::body::Bytes,
) -> Reply {
    let (recipe, existing) = shared.lock().await.import_recipe_as(&options, &body)?;
    Ok(Json(json!({ "ok": true, "id": recipe.id, "existing": existing })))
}

async fn preview_recipe(
    State(shared): State<Shared>,
    Query(named): Query<Named>,
    body: axum::body::Bytes,
) -> Reply {
    let preview = shared.lock().await.preview_recipe(&named.name, &body)?;
    Ok(Json(json!({ "ok": true, "preview": preview })))
}

async fn set_photo(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    body: axum::body::Bytes,
) -> Reply {
    shared.lock().await.set_photo(&Id::from(id.as_str()), &body)?;
    Ok(ok())
}

async fn photo(State(shared): State<Shared>, Path(sha256): Path<String>) -> Response {
    match shared.lock().await.photo(&sha256) {
        Ok((media_type, bytes)) => (
            [
                (header::CONTENT_TYPE, media_type),
                (header::CACHE_CONTROL, "max-age=31536000, immutable"),
            ],
            bytes,
        )
            .into_response(),
        Err(error) => Failure(error).into_response(),
    }
}

async fn import_machine_file(
    State(shared): State<Shared>,
    Query(named): Query<FileImport>,
    body: axum::body::Bytes,
) -> Reply {
    machine::import_file_reviewed(&shared, &named.name, &body, named.expected.as_deref()).await?;
    Ok(ok())
}

async fn update_job(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<ItemChange>,
) -> Reply {
    shared.lock().await.update_job(&Id::from(id.as_str()), change)?;
    Ok(ok())
}

async fn remove_job(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.remove_job(&Id::from(id.as_str()))?;
    Ok(ok())
}

// Draft ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct Revision {
    revision: u64,
}

/// A mutation and its preparation own the same revision. The response contains
/// that revision's view, so clients can continue editing without waiting for SSE.
async fn edit(
    shared: &Shared,
    revision: Option<u64>,
    change: impl FnOnce(&mut crate::coordinator::Coordinator) -> crate::Result<Value>,
) -> Reply {
    let (fields, input, revision) = {
        let mut coordinator = shared.lock().await;
        if let Some(revision) = revision {
            coordinator.check_draft(revision)?;
        }
        let fields = change(&mut coordinator)?;
        coordinator.queue_draft();
        (fields, coordinator.preparation()?, coordinator.document().draft_revision)
    };
    let target = shared.clone();
    // Once the edit is accepted, its save and preparation have one lifetime.
    // Dropping the HTTP response cannot leave the working copy busy forever.
    let document = tokio::spawn(async move {
        crate::workspace::flush(&target).await?;
        machine::work_out(&target, input, revision).await?;
        Ok::<_, Error>(target.lock().await.document())
    })
    .await
    .map_err(|error| Error::Refused(format!("edit task: {error}")))??;
    let mut reply = json!({
        "ok": true, "draft": document.draft, "draft_revision": document.draft_revision
    });
    if let (Some(reply), Some(fields)) = (reply.as_object_mut(), fields.as_object()) {
        reply.extend(fields.clone());
    }
    Ok(Json(reply))
}

async fn open_part(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    edit(&shared, None, |c| {
        c.open_part(&Id::from(id.as_str()))?;
        Ok(Value::Null)
    })
    .await
}

/// Library parts, in the order a job cuts them.
#[derive(Deserialize)]
struct PartList {
    parts: Vec<Id>,
}

async fn open_parts(State(shared): State<Shared>, Json(list): Json<PartList>) -> Reply {
    edit(&shared, None, |c| {
        c.open_parts(&list.parts)?;
        Ok(Value::Null)
    })
    .await
}

async fn add_parts(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(list): Json<PartList>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.add_parts(&list.parts)?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
struct OpenJob {
    /// As it was saved, with edits not saved one Undo away.
    #[serde(default)]
    saved: bool,
}

async fn open_job(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Query(open): Query<OpenJob>,
) -> Reply {
    edit(&shared, None, |c| {
        let id = Id::from(id.as_str());
        if open.saved {
            return Ok(json!({ "edited": c.open_saved_job(&id)? }));
        }
        c.open_job(&id)?;
        Ok(Value::Null)
    })
    .await
}

async fn set_recipe(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Query(v): Query<Revision>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_recipe(&Id::from(id.as_str()))?;
        Ok(Value::Null)
    })
    .await
}

async fn set_features(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(features): Json<Features>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_features(features)?;
        Ok(Value::Null)
    })
    .await
}

/// Which bridge to remove, from 0.
#[derive(serde::Deserialize)]
struct BridgeIndex {
    index: usize,
}

async fn remove_bridge(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(which): Json<BridgeIndex>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| Ok(json!({ "dropped": c.remove_bridge(which.index)? })))
        .await
}

async fn change_layers(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(change): Json<crate::layers::LayerChange>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.change_layers(change)?;
        Ok(Value::Null)
    })
    .await
}

async fn copy_features(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Query(v): Query<Revision>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.copy_features(&Id::from(id.as_str()))?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
struct TransformRequest {
    contours: Vec<usize>,
    /// Applied after what the contours have; absent puts them back.
    matrix: Option<Transform>,
}

async fn transform(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<TransformRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.transform(&request.contours, request.matrix)?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
struct AddRequest {
    #[serde(default)]
    grouping: openlaser_core::grouping::Grouping,
    /// Locations index the contours in this paste, not the existing sheet.
    #[serde(default)]
    lead_overrides: Vec<openlaser_core::features::LeadOverride>,
    /// Copied selections with their own machining; contours index this paste.
    #[serde(default)]
    contour_machining: Vec<openlaser_core::features::ContourMachining>,
    /// Drawing contours, each with where it goes.
    contours: Vec<Added>,
}

#[derive(Deserialize)]
struct Added {
    source: usize,
    transform: Transform,
}

/// Answers with the new contours' indices.
async fn add(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<AddRequest>,
) -> Reply {
    let contours: Vec<_> = request.contours.into_iter().map(|c| (c.source, c.transform)).collect();
    edit(&shared, Some(v.revision), |c| {
        Ok(json!({ "contours": c.add_pasted(
            &contours,
            &request.lead_overrides,
            &request.grouping,
            &request.contour_machining,
        )? }))
    })
    .await
}

#[derive(Deserialize)]
struct RemoveRequest {
    contours: Vec<usize>,
}

async fn group(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<RemoveRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_grouped(&request.contours, true)?;
        Ok(Value::Null)
    })
    .await
}

async fn ungroup(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<RemoveRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_grouped(&request.contours, false)?;
        Ok(Value::Null)
    })
    .await
}

async fn remove(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<RemoveRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.remove(&request.contours)?;
        Ok(Value::Null)
    })
    .await
}

async fn close_draft(State(shared): State<Shared>, Query(v): Query<Revision>) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.close_draft()?;
        Ok(Value::Null)
    })
    .await
}

/// How many edits to go back or forward: one unless it says so.
#[derive(Deserialize)]
struct Steps {
    #[serde(default = "Steps::one")]
    steps: u32,
}

impl Steps {
    const fn one() -> u32 {
        1
    }
}

async fn undo(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    many: Option<Json<Steps>>,
) -> Reply {
    step(&shared, v.revision, true, many).await
}

async fn redo(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    many: Option<Json<Steps>>,
) -> Reply {
    step(&shared, v.revision, false, many).await
}

async fn step(shared: &Shared, revision: u64, back: bool, many: Option<Json<Steps>>) -> Reply {
    let count = many.map_or(1, |Json(many)| many.steps);
    edit(shared, Some(revision), |c| {
        c.steps(back, count)?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
struct PickRequest {
    /// Where the tap landed, in drawing coordinates.
    point: [f64; 2],
    /// How far a contour may be from it, in millimetres.
    tolerance: f64,
    #[serde(default)]
    bridging: bool,
    #[serde(default)]
    features: Option<Features>,
}

/// Answers the pick against exactly the displayed geometry.
async fn pick(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<PickRequest>,
) -> Reply {
    let coordinator = shared.lock().await;
    coordinator.check_draft(v.revision)?;
    let picked = coordinator.pick_staged(
        request.point,
        request.tolerance,
        request.bridging,
        request.features,
    )?;
    Ok(Json(json!({ "ok": true, "pick": picked, "revision": v.revision })))
}

/// Pure preview for a staged canvas edit; no history or active draft is written.
async fn preview_features(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(features): Json<Features>,
) -> Reply {
    let (drawing, mut draft) = {
        let c = shared.lock().await;
        c.check_draft(v.revision)?;
        let d = c.draft.as_ref().ok_or_else(|| Error::Refused("open a part first".into()))?;
        (d.drawing()?.clone(), d.clone())
    };
    draft.current.features = features;
    let draft = tokio::task::spawn_blocking(move || {
        draft.prepare(&drawing);
        draft
    })
    .await
    .map_err(|e| Error::Refused(e.to_string()))?;
    let error = draft
        .preview
        .as_ref()
        .and_then(|p| {
            p.warnings.iter().find_map(|w| w.strip_prefix("Partial preview: ").map(str::to_owned))
        })
        .or(draft.error);
    Ok(Json(json!({ "preview": draft.preview, "error": error, "revision": v.revision })))
}

#[derive(Deserialize)]
struct OriginRequest {
    /// Machine coordinates; absent uses the stationary head.
    origin: Option<[f64; 2]>,
    /// Optional anchor chosen together with the origin.
    anchor: Option<openlaser_library::Anchor>,
}

#[derive(Deserialize)]
struct AnchorRequest {
    anchor: openlaser_library::Anchor,
}

async fn set_anchor(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<AnchorRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_anchor(request.anchor)?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
struct OriginPointRequest {
    point: Option<[f64; 2]>,
}

#[derive(Deserialize)]
struct SheetOriginRequest {
    /// Machine XY; absent, the head.
    #[serde(default)]
    at: Option<[f64; 2]>,
    /// Back to the bed minimum.
    #[serde(default)]
    clear: bool,
    /// The sheet's measured angle, degrees counter-clockwise.
    #[serde(default)]
    angle_deg: Option<f64>,
}

async fn set_sheet_origin(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<SheetOriginRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_sheet_corner(request.at, request.clear, request.angle_deg)?;
        Ok(Value::Null)
    })
    .await
}

async fn change_sections(
    State(shared): State<Shared>,
    Json(change): Json<crate::sections::SectionsChange>,
) -> Reply {
    edit(&shared, None, |c| {
        c.change_sections(change)?;
        Ok(json!({}))
    })
    .await
}

async fn clear_sheet_cuts(State(shared): State<Shared>) -> Reply {
    shared.lock().await.set_sheet_cuts(Vec::new());
    Ok(Json(json!({ "ok": true })))
}

async fn set_origin_point(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<OriginPointRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_origin_point(request.point)?;
        Ok(Value::Null)
    })
    .await
}

async fn set_origin(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<OriginRequest>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        match request.origin {
            Some(origin) => c.set_origin_at(origin, request.anchor)?,
            None => c.origin_here_at(request.anchor)?,
        }
        Ok(Value::Null)
    })
    .await
}

async fn set_placement(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(change): Json<crate::placement::PlacementChange>,
) -> Reply {
    let work = shared.clone();
    tokio::spawn(async move { crate::placement::change(&work, change, v.revision).await })
        .await
        .map_err(|error| Error::Refused(format!("positioning task: {error}")))??;
    let doc = shared.lock().await.document();
    Ok(Json(json!({ "ok": true, "draft": doc.draft, "draft_revision": doc.draft_revision })))
}

async fn prepare_placement(State(shared): State<Shared>, Query(v): Query<Revision>) -> Reply {
    let work = shared.clone();
    tokio::spawn(async move { crate::placement::prepare_revision(&work, Some(v.revision)).await })
        .await
        .map_err(|error| Error::Refused(format!("positioning task: {error}")))??;
    let doc = shared.lock().await.document();
    Ok(Json(json!({ "ok": true, "draft": doc.draft, "draft_revision": doc.draft_revision })))
}

#[derive(Deserialize, Default)]
struct CompileRequest {
    #[serde(default)]
    dry_run: bool,
}

async fn compile(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<CompileRequest>,
) -> Reply {
    machine::compile_revision(&shared, request.dry_run, v.revision).await?;
    let doc = shared.lock().await.document();
    Ok(Json(json!({ "ok": true, "draft": doc.draft, "draft_revision": doc.draft_revision })))
}

#[derive(Deserialize)]
struct SaveJob {
    name: String,
    /// As a new job, leaving the one it was opened from as saved.
    #[serde(default)]
    copy: bool,
    /// Over this job instead of the one it was opened from.
    over: Option<Id>,
}

async fn save_job(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(save): Json<SaveJob>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        let saved = if save.copy || save.over.is_some() {
            c.save_job_as(&save.name, save.over.as_ref())?
        } else {
            c.save_job(&save.name)?
        };
        Ok(json!({ "id": saved.id }))
    })
    .await
}

async fn set_stock(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(choice): Json<crate::nesting::StockChoice>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_stock(choice)?;
        Ok(Value::Null)
    })
    .await
}

async fn nest_start(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<crate::nesting::NestRequest>,
) -> Reply {
    Ok(Json(
        serde_json::to_value(crate::nesting::start(&shared, v.revision, request).await?)
            .map_err(|e| Error::Refused(e.to_string()))?,
    ))
}

/// The live arrangement a caller already has.
#[derive(Deserialize)]
struct LiveSince {
    since: Option<u64>,
}

async fn nest_status(
    State(shared): State<Shared>,
    Path(id): Path<u64>,
    Query(known): Query<LiveSince>,
) -> Reply {
    let mut view = crate::nesting::status(&shared, id).await?;
    if known.since.is_some_and(|since| since >= view.live_serial) {
        view.live = None;
    }
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn nest_cancel(State(shared): State<Shared>, Path(id): Path<u64>) -> Reply {
    crate::nesting::cancel(&shared, id).await?;
    Ok(ok())
}

async fn nest_apply(State(shared): State<Shared>, Path(id): Path<u64>) -> Reply {
    crate::nesting::apply(&shared, id).await?;
    let document = shared.lock().await.document();
    Ok(Json(json!({ "ok":true,"draft":document.draft,"draft_revision":document.draft_revision })))
}

// Machine -------------------------------------------------------------------------

async fn set_route(State(shared): State<Shared>, Json(change): Json<RouteChange>) -> Reply {
    connect::set_route(&shared, change).await?;
    Ok(ok())
}

// Operator checks and read-only history -----------------------------------------

#[derive(Deserialize)]
struct HistoryQuery {
    before: Option<String>,
}

async fn alarm_history(State(shared): State<Shared>, Query(query): Query<HistoryQuery>) -> Reply {
    let history = shared.lock().await.history.clone();
    Ok(Json(
        serde_json::to_value(history.page(query.before).await?)
            .map_err(|e| Error::Refused(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct PreflightQuery {
    intent: crate::preflight::PreflightIntent,
}

async fn preflight_review(
    State(shared): State<Shared>,
    Query(query): Query<PreflightQuery>,
) -> Reply {
    let review = crate::preflight::review(&shared, query.intent).await?;
    Ok(Json(serde_json::to_value(review).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn preflight_preferences(
    State(shared): State<Shared>,
) -> Json<crate::preflight::PreflightPreferences> {
    Json(shared.lock().await.preflight.clone())
}

async fn save_preflight_preferences(
    State(shared): State<Shared>,
    Json(preferences): Json<crate::preflight::PreflightPreferences>,
) -> Reply {
    shared.lock().await.save_preflight_preferences(preferences)?;
    Ok(ok())
}

/// New hold times for every screen, from the ones the caller last read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TouchChange {
    hold: crate::touch::HoldTimes,
    expected: crate::touch::HoldTimes,
}

async fn save_touch(State(shared): State<Shared>, Json(change): Json<TouchChange>) -> Reply {
    shared.lock().await.save_hold_times(change.hold, change.expected)?;
    Ok(ok())
}

/// The saved sheet sizes for every screen, from the list the caller last read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetSizesChange {
    sizes: Vec<crate::sheet_sizes::SheetSize>,
    expected: Vec<crate::sheet_sizes::SheetSize>,
}

async fn save_sheet_sizes(
    State(shared): State<Shared>,
    Json(change): Json<SheetSizesChange>,
) -> Reply {
    shared.lock().await.save_sheet_sizes(change.sizes, &change.expected)?;
    Ok(ok())
}

async fn set_preflight(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(policy): Json<openlaser_library::preflight::JobPreflight>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.set_preflight(policy)?;
        Ok(Value::Null)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreflightAction {
    token: String,
    step: usize,
}

async fn preflight_action(
    State(shared): State<Shared>,
    Json(action): Json<PreflightAction>,
) -> Reply {
    crate::preflight::action(&shared, &action.token, action.step).await?;
    Ok(ok())
}

async fn postflight_review(
    State(shared): State<Shared>,
) -> Json<Option<crate::postflight::PostflightReview>> {
    Json(crate::postflight::review(&shared).await)
}

async fn postflight_action(
    State(shared): State<Shared>,
    Json(action): Json<PreflightAction>,
) -> Reply {
    crate::postflight::action(&shared, &action.token, action.step).await?;
    Ok(ok())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PostflightDismiss {
    token: String,
}

async fn dismiss_postflight(
    State(shared): State<Shared>,
    Json(request): Json<PostflightDismiss>,
) -> Reply {
    crate::postflight::dismiss(&shared, &request.token).await?;
    Ok(ok())
}

async fn import_soft(
    State(shared): State<Shared>,
    Query(named): Query<FileImport>,
    body: axum::body::Bytes,
) -> Reply {
    machine::import_soft_reviewed(&shared, &named.name, &body, named.expected.as_deref()).await?;
    Ok(ok())
}

async fn download_soft(State(shared): State<Shared>) -> std::result::Result<Response, Failure> {
    let bytes = shared
        .lock()
        .await
        .soft
        .bytes()
        .ok_or_else(|| Error::Missing("no Soft INI imported".into()))?
        .to_vec();
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CONTENT_DISPOSITION, "attachment; filename=ipAdd.ini"),
        ],
        bytes,
    )
        .into_response())
}

/// Everything the operator made, as one ZIP to keep somewhere else.
async fn download_backup(State(shared): State<Shared>) -> std::result::Result<Response, Failure> {
    let (data_dir, machine_files) = {
        let c = shared.lock().await;
        (c.data_dir().to_path_buf(), c.backup_sources())
    };
    let bytes =
        tokio::task::spawn_blocking(move || crate::backup::archive(&data_dir, &machine_files))
            .await
            .map_err(|e| Error::Refused(format!("backup task: {e}")))?
            .map_err(|e| Error::Refused(format!("backup: {e}")))?;
    let name = crate::backup::file_name(std::time::SystemTime::now());
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename={name}")),
        ],
        bytes,
    )
        .into_response())
}

async fn edit_history(
    State(shared): State<Shared>,
) -> std::result::Result<Json<openlaser_library::history::EditHistory>, Failure> {
    Ok(Json(shared.lock().await.library.edit_history().map_err(Error::from)?))
}

async fn undo_saved(
    State(shared): State<Shared>,
    Path(action): Path<String>,
    Json(v): Json<Revision>,
) -> Reply {
    if !matches!(action.as_str(), "undo" | "redo") {
        return Err(Error::Request("unknown history action".into()).into());
    }
    shared.lock().await.undo_saved(action == "undo", v.revision)?;
    Ok(ok())
}

async fn duplicate_job(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let copy = shared.lock().await.duplicate_job(&Id::from(id.as_str()))?;
    Ok(Json(json!({ "ok": true, "id": copy.id })))
}

async fn pending_drafts(
    State(shared): State<Shared>,
) -> std::result::Result<Json<Vec<crate::workspace::PendingDraft>>, Failure> {
    Ok(Json(shared.lock().await.pending_drafts()?))
}
async fn discard_draft(State(shared): State<Shared>, Path(key): Path<String>) -> Reply {
    crate::workspace::discard(&shared, &key).await?;
    edit(&shared, None, |_| Ok(Value::Null)).await
}

async fn open_retained(State(shared): State<Shared>, Path(key): Path<String>) -> Reply {
    edit(&shared, None, |c| {
        c.open_retained(&key)?;
        Ok(Value::Null)
    })
    .await
}
#[derive(Deserialize)]
struct MergeName {
    name: Option<String>,
}
async fn merge_review(
    State(shared): State<Shared>,
    Query(q): Query<MergeName>,
) -> std::result::Result<Json<crate::workspace::MergeReview>, Failure> {
    Ok(Json(shared.lock().await.merge_review(q.name.as_deref())?))
}
#[derive(Deserialize)]
struct MergeChoices {
    token: String,
    name: Option<String>,
    choices: std::collections::BTreeMap<String, bool>,
}
async fn resolve_merge(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(r): Json<MergeChoices>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        Ok(json!({ "name": c.resolve_merge(&r.token, r.name.as_deref(), &r.choices)? }))
    })
    .await
}

async fn recovery_change(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(change): Json<crate::resume::RecoveryChange>,
) -> Reply {
    shared.lock().await.change_recovery(v.revision, change)?;
    Ok(Json(json!({ "ok": true })))
}
/// The compiled draft's moves, which the pushed draft leaves out.
async fn draft_moves(State(shared): State<Shared>, Query(v): Query<Revision>) -> Reply {
    let compiled = {
        let c = shared.lock().await;
        c.check_draft(v.revision)?;
        c.draft
            .as_ref()
            .and_then(|draft| draft.compiled.as_ref())
            .map(|compiled| compiled.view.clone())
            .ok_or_else(|| Error::Refused("the draft is not compiled".into()))?
    };
    Ok(Json(json!({ "moves": compiled.moves })))
}

async fn recovery_program(State(shared): State<Shared>) -> Reply {
    let c = shared.lock().await;
    let recovery = c.recovery.as_ref().ok_or_else(|| Error::Refused("no retained job".into()))?;
    Ok(Json(json!({ "execution": recovery.execution })))
}
#[derive(Deserialize)]
struct RecoveryPrepare {
    clearance: bool,
}
async fn recovery_prepare(
    State(shared): State<Shared>,
    Query(v): Query<Revision>,
    Json(request): Json<RecoveryPrepare>,
) -> Reply {
    shared.lock().await.prepare_recovery(v.revision, request.clearance)?;
    Ok(Json(json!({ "ok": true })))
}
async fn recovery_move(State(shared): State<Shared>, Query(v): Query<Revision>) -> Reply {
    machine::move_restart(&shared, v.revision).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CorrectionMode {
    mode: openlaser_core::LaserMode,
}

async fn correction_view(
    State(shared): State<Shared>,
    Query(query): Query<CorrectionMode>,
) -> Reply {
    let view = shared.lock().await.correction_view(query.mode)?;
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn correction_save(
    State(shared): State<Shared>,
    Json(change): Json<crate::correction::CorrectionChange>,
) -> Reply {
    shared.lock().await.save_correction(change)?;
    Ok(ok())
}

async fn scan_offsets_view(
    State(shared): State<Shared>,
    Query(query): Query<CorrectionMode>,
) -> Reply {
    let view = shared.lock().await.scan_offsets_view(query.mode)?;
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}

async fn scan_offsets_save(
    State(shared): State<Shared>,
    Json(change): Json<crate::scan_offsets::ScanOffsetsChange>,
) -> Reply {
    shared.lock().await.save_scan_offsets(change)?;
    Ok(ok())
}

async fn manual_cut(
    State(shared): State<Shared>,
    Json(cut): Json<crate::manual_cut::ManualCut>,
) -> Reply {
    edit(&shared, None, |c| {
        c.manual_cut(cut)?;
        Ok(Value::Null)
    })
    .await
}

async fn scan_offsets_coupon(
    State(shared): State<Shared>,
    Json(coupon): Json<crate::scan_offsets::ScanCoupon>,
) -> Reply {
    edit(&shared, None, |c| {
        c.scan_offset_coupon(coupon)?;
        Ok(Value::Null)
    })
    .await
}

async fn calibration(
    State(shared): State<Shared>,
) -> Json<Option<crate::cut_calibration::CalibrationRunView>> {
    Json(shared.lock().await.calibration_run())
}

async fn calibration_choices(State(shared): State<Shared>, Path(id): Path<Id>) -> Reply {
    let choices = shared.lock().await.calibration_choices(&id)?;
    Ok(Json(serde_json::to_value(choices).map_err(|e| Error::Request(e.to_string()))?))
}

async fn start_calibration(
    State(shared): State<Shared>,
    Json(start): Json<crate::cut_calibration::CalibrationStart>,
) -> Reply {
    edit(&shared, None, |c| {
        c.start_calibration(&start)?;
        Ok(Value::Null)
    })
    .await
}

async fn repeat_calibration(
    State(shared): State<Shared>,
    Json(step): Json<crate::cut_calibration::CalibrationStep>,
) -> Reply {
    edit(&shared, None, |c| {
        c.repeat_calibration_step(step)?;
        Ok(serde_json::json!({ "ok": true }))
    })
    .await
}

async fn next_calibration(
    State(shared): State<Shared>,
    Json(step): Json<crate::cut_calibration::CalibrationStep>,
) -> Reply {
    edit(&shared, None, |c| {
        let more = c.next_calibration_step(step)?;
        Ok(serde_json::json!({ "more": more }))
    })
    .await
}

async fn cancel_calibration(State(shared): State<Shared>) -> Reply {
    edit(&shared, None, |c| {
        c.cancel_calibration()?;
        Ok(Value::Null)
    })
    .await
}

async fn cut_run(State(shared): State<Shared>) -> Json<Option<crate::cut_calibration::CutRunView>> {
    Json(shared.lock().await.cut_run())
}

async fn cut_coupon(
    State(shared): State<Shared>,
    Json(coupon): Json<crate::cut_calibration::CutCoupon>,
) -> Reply {
    edit(&shared, None, |c| {
        c.cut_coupon(coupon)?;
        Ok(Value::Null)
    })
    .await
}

async fn correction_coupon(
    State(shared): State<Shared>,
    Json(choice): Json<CorrectionMode>,
) -> Reply {
    edit(&shared, None, |c| {
        c.correction_coupon(choice.mode)?;
        Ok(Value::Null)
    })
    .await
}

async fn select_sheet(
    State(shared): State<Shared>,
    Path(index): Path<usize>,
    Query(v): Query<Revision>,
) -> Reply {
    edit(&shared, Some(v.revision), |c| {
        c.select_sheet(index)?;
        Ok(Value::Null)
    })
    .await
}
async fn nest_sheet(State(shared): State<Shared>, Path((id, index)): Path<(u64, usize)>) -> Reply {
    let preview = crate::nesting::sheet_preview(&shared, id, index).await?;
    Ok(Json(serde_json::to_value(preview).map_err(|e| Error::Refused(e.to_string()))?))
}

#[derive(Deserialize)]
struct SheetQuery {
    before: Option<String>,
    #[serde(default)]
    remnants: bool,
}
async fn sheet_history(State(shared): State<Shared>, Query(query): Query<SheetQuery>) -> Reply {
    let page = shared.lock().await.sheet_store.page(query.before.as_deref(), query.remnants)?;
    Ok(Json(serde_json::to_value(page).map_err(|e| Error::Refused(e.to_string()))?))
}
async fn sheet_view(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let view = shared.lock().await.sheet_store.view(&id)?;
    Ok(Json(serde_json::to_value(view).map_err(|e| Error::Refused(e.to_string()))?))
}
async fn save_remnant(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<crate::stock_store::SaveRemnant>,
) -> Reply {
    let mut c = shared.lock().await;
    c.sheet_store.save(&id, &change)?;
    c.library_changed();
    Ok(ok())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderChoice {
    folder: Option<Id>,
}

async fn set_remnant_folder(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(choice): Json<FolderChoice>,
) -> Reply {
    shared.lock().await.set_remnant_folder(&id, choice.folder)?;
    Ok(ok())
}

async fn add_stock(
    State(shared): State<Shared>,
    Json(new): Json<crate::inventory::NewStock>,
) -> Reply {
    let id = shared.lock().await.add_stock(new)?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

async fn change_stock(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    Json(change): Json<crate::inventory::StockChange>,
) -> Reply {
    shared.lock().await.change_stock(&Id::from(id.as_str()), change)?;
    Ok(ok())
}

async fn remove_stock(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    shared.lock().await.remove_stock(&Id::from(id.as_str()))?;
    Ok(ok())
}
async fn report_cut_sheet(State(shared): State<Shared>, Path(id): Path<String>) -> Reply {
    let id = shared.lock().await.report_cut_sheet(&Id::from(id.as_str()))?;
    Ok(Json(json!({ "ok": true, "id": id })))
}
