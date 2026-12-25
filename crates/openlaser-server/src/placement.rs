// SPDX-License-Identifier: GPL-3.0-or-later

//! Physical sheet placement, separate from reusable toolpaths and saved intent.

use crate::coordinator::{Coordinator, Shared};
use crate::draft::Draft;
use crate::{Error, Result};
use openlaser_core::geometry::{Bounds, Point};
use openlaser_core::nesting::NestStock;
use openlaser_library::placement::Placement;
use serde::{Deserialize, Serialize};

/// The two positioning choices shown beside the jog controls.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementMode {
    /// Follow the head until this run captures its position.
    Head,
    /// Reuse homed machine coordinates.
    Fixed,
}

/// Per-run captures are transient; absolute fixture coordinates belong to the job.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlacementView {
    /// Positioning method.
    pub mode: PlacementMode,
    /// A fixed fixture, or a head location captured and not yet used by a
    /// real run, is available. An each-run origin a run has used is replaced
    /// at the next run's start, so it no longer counts as set.
    pub captured: bool,
    /// Correction awaits a physical location; the current preview is nominal.
    pub correction_pending: bool,
    /// The method and fixture values match the saved job.
    pub saved: bool,
}

/// Explicit changes made in the Run positioning panel. None causes motion.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementChange {
    /// Use the live head for the next placement.
    Head {},
    /// Explicitly capture the head for this run; a new run gets a fresh position.
    SetOrigin {},
    /// Capture the current head as the reusable absolute fixture position.
    FixedHead {},
    /// Place the bottom-left reference at machine XY.
    Fixed {
        /// Machine millimetres from the homed zero.
        origin: [f64; 2],
    },
    /// Release the captured head location so manual jogs position it again.
    Reposition {},
    /// Begin another cut after completion, retaining only reusable settings.
    NewRun {},
}

pub(crate) fn is_head(draft: &Draft) -> bool {
    matches!(draft.current.placement, Some(Placement::Head {}))
}

pub(crate) fn view(draft: &Draft) -> PlacementView {
    PlacementView {
        mode: if is_head(draft) { PlacementMode::Head } else { PlacementMode::Fixed },
        captured: draft.current.sheet_offset.is_some() && !(is_head(draft) && draft.capture_used),
        correction_pending: draft.current.correction.is_some()
            && draft.current.sheet_offset.is_none(),
        saved: draft.saved_base.as_ref().is_some_and(|saved| matches_saved(draft, saved)),
    }
}

/// Stock keeps its reference even when the parts inside it are rearranged.
pub(crate) fn reference_bounds(draft: &Draft) -> Option<Bounds> {
    match draft.current.nesting.as_ref().map(|n| &n.stock) {
        Some(NestStock::Remnant { outline, .. }) => outline.bounds(),
        Some(NestStock::Outline { .. }) => {
            let mut points = draft.stock_outline.iter().copied();
            let mut bounds = Bounds::of(Point::from(points.next()?));
            for point in points {
                bounds.include(point.into());
            }
            Some(bounds)
        }
        // A rectangular sheet has its own origin on the bed: the job's
        // origin stands for the parts, never for the sheet.
        Some(NestStock::Rectangle { .. }) | None => {
            let preview = draft.preview.as_ref()?;
            draft.layout.or(preview.bounds)
        }
    }
}

/// Forgets a transient head capture, so it never carries into another
/// loose sheet.
pub(crate) fn forget_capture(draft: &mut Draft) {
    draft.capture_epoch = None;
    draft.capture_used = false;
    if is_head(draft) {
        draft.current.sheet_offset = None;
        draft.compiled = None;
    }
}

pub(crate) fn matches_saved(draft: &Draft, saved: &openlaser_library::Job) -> bool {
    match (&draft.current.placement, &saved.placement) {
        (Some(Placement::Head {}), Some(Placement::Head {})) => true,
        (Some(current), Some(previous)) => current == previous,
        // Legacy jobs store the translation; preserve it until explicitly edited.
        (_, None) => !is_head(draft) && draft.current.sheet_offset == saved.sheet_offset,
        _ => false,
    }
}

impl Coordinator {
    pub(crate) fn origin_gate(&self, state: &openlaser_controller::State) -> crate::document::Gate {
        use crate::document::Gate;
        if self.operation.is_some() || state.operation.is_some() {
            return Gate::closed("another operation is active");
        }
        if self.held.is_some() {
            return Gate::closed("resume keeps the retained origin");
        }
        // The key that sets the origin takes a cross while one is looked for.
        if self.cross_to_find().is_none()
            && let Err(error) = self.not_by_crosses()
        {
            return Gate::closed(error.to_string());
        }
        match self.draft.as_ref().map(|draft| head_position(draft, state)) {
            Some(Ok(_)) => Gate::open(),
            Some(Err(error)) => Gate::closed(error.to_string()),
            None => Gate::closed("open a part first"),
        }
    }

    /// Change positioning intent while stationary. Resume owns immutable placement.
    pub fn change_placement(&mut self, change: PlacementChange) -> Result<()> {
        self.idle()?;
        if self.held.is_some() {
            return Err(Error::Refused("resume keeps the retained sheet position".into()));
        }
        if !matches!(change, PlacementChange::NewRun {}) {
            self.not_by_crosses()?;
        }
        let draft =
            self.draft.as_mut().ok_or_else(|| Error::Refused("open a part first".into()))?;
        if let PlacementChange::Fixed { origin } = &change {
            Placement::Fixed { origin: *origin }.validate().map_err(Error::Request)?;
        }
        if !matches!(change, PlacementChange::SetOrigin {} | PlacementChange::FixedHead {}) {
            draft.remember();
        }
        match change {
            // Floating: the origin follows the head, taken where it stands
            // now when it can be, else at the next frame or start.
            PlacementChange::Head {} => {
                draft.current.placement = Some(Placement::Head {});
                forget_capture(draft);
                let _ = pin_head(draft, &self.machine.state(), false);
            }
            PlacementChange::SetOrigin {} | PlacementChange::FixedHead {} => {
                let origin = head_position(draft, &self.machine.state())?;
                draft.remember();
                draft.current.anchor = openlaser_library::Anchor::FrontLeft;
                draft.place_anchor_at(origin)?;
                draft.current.placement = Some(Placement::Fixed { origin });
                draft.capture_epoch = None;
                draft.capture_used = false;
            }
            PlacementChange::Fixed { origin } => {
                draft.current.anchor = openlaser_library::Anchor::FrontLeft;
                draft.place_anchor_at(origin)?;
                draft.current.placement = Some(Placement::Fixed { origin });
            }
            PlacementChange::Reposition {} => {
                if is_head(draft) {
                    draft.current.sheet_offset = None;
                    draft.capture_epoch = None;
                }
            }
            PlacementChange::NewRun {} => {
                forget_capture(draft);
                self.completed_sheet = None;
                self.postflight = None;
                self.recovery = None;
            }
        }
        draft.compiled = None;
        self.execution_changed(None);
        self.draft_changed();
        if !matches!(change, PlacementChange::NewRun {}) {
            self.work_moved();
        }
        Ok(())
    }

    /// Capture the head once. Framing, preflight motion and cutting cannot move it.
    pub(crate) fn capture_placement(&mut self) -> Result<()> {
        self.idle()?;
        let state = self.machine.state();
        let epoch = state.configuration.map(|c| c.epoch);
        let draft =
            self.draft.as_mut().ok_or_else(|| Error::Refused("open a part first".into()))?;
        // Floating: every frame and start takes the head where it stands
        // now, after a finished job as before the first; a paused job keeps
        // the position it was started at.
        if is_head(draft) && self.held.is_none() {
            let moved = draft.current.sheet_offset.is_none()
                || epoch.is_none()
                || draft.capture_epoch != epoch
                || draft.capture_used
                || draft.origin().zip(head_position(draft, &state).ok()).is_none_or(
                    |(origin, head)| (origin[0] - head[0]).hypot(origin[1] - head[1]) > 0.005,
                );
            if moved {
                pin_head(draft, &state, false)?;
                self.draft_changed();
                self.work_moved();
            }
        }
        Ok(())
    }
}

/// The button and both capture paths share the same fresh, stationary head.
fn head_position(draft: &Draft, state: &openlaser_controller::State) -> Result<[f64; 2]> {
    if !state.session.homed {
        return Err(Error::Refused("home XY before positioning this sheet".into()));
    }
    let feedback = state
        .feedback
        .as_ref()
        .filter(|f| {
            f.age_ms <= crate::coordinator::FRESH_FEEDBACK_MS && f.stationary && f.head.command == 0
        })
        .ok_or_else(|| {
            Error::Refused("set the origin with fresh feedback and the axes stationary".into())
        })?;
    if draft.anchor_point().is_none() {
        return Err(Error::Refused("nothing prepared".into()));
    }
    Ok([feedback.position_mm[0], feedback.position_mm[1]])
}

fn pin_head(draft: &mut Draft, state: &openlaser_controller::State, remember: bool) -> Result<()> {
    let origin = head_position(draft, state)?;
    if remember {
        draft.remember();
    }
    draft.place_anchor_at(origin)?;
    draft.current.placement = Some(Placement::Head {});
    draft.capture_epoch = state.configuration.map(|c| c.epoch);
    draft.capture_used = false;
    if draft.current.correction.is_some() {
        draft.compiled = None;
    }
    Ok(())
}

/// Apply a placement edit and rebuild using the retained run choice.
pub async fn change(shared: &Shared, change: PlacementChange, revision: u64) -> Result<()> {
    let (input, revision) = {
        let mut c = shared.lock().await;
        c.check_draft(revision)?;
        let dry_run = c.execution.as_ref().filter(|e| !e.frame).map(|e| e.compiled.dry_run);
        c.change_placement(change)?;
        if matches!(change, PlacementChange::NewRun {})
            && let (Some(draft), Some(dry_run)) = (&mut c.draft, dry_run)
        {
            draft.dry_run = dry_run;
        }
        c.queue_draft();
        (c.preparation()?, c.document().draft_revision)
    };
    crate::workspace::flush(shared).await?;
    crate::machine::work_out(shared, input, revision).await
}

/// Capture and finish any location-dependent compilation before review or motion.
pub async fn prepare(shared: &Shared) -> Result<()> {
    prepare_revision(shared, None).await
}

/// The HTTP request may capture only the draft revision shown by its caller.
pub(crate) async fn prepare_revision(shared: &Shared, revision: Option<u64>) -> Result<()> {
    let dry_run = {
        let mut c = shared.lock().await;
        if let Some(revision) = revision {
            c.check_draft(revision)?;
        }
        let dry_run = c.draft.as_ref().is_some_and(|d| d.dry_run);
        if let Some(reason) = c.sections_gate().reason {
            return Err(Error::Refused(reason));
        }
        c.capture_placement()?;
        let compiled = c.draft.as_ref().and_then(|d| d.compiled.as_ref());
        if compiled.is_some_and(|p| {
            p.configuration.is_some_and(|configuration| c.acceptance().ok() == Some(configuration))
        }) {
            None
        } else {
            Some(dry_run)
        }
    };
    if let Some(dry_run) = dry_run {
        crate::machine::compile(shared, dry_run).await?;
    }
    let c = shared.lock().await;
    let draft = c.draft.as_ref().ok_or_else(|| Error::Refused("open a part first".into()))?;
    let compiled =
        draft.compiled.as_ref().ok_or_else(|| Error::Refused("compile the job first".into()))?;
    let zero = draft.sheet_offset()?;
    let bounds = crate::envelope::process_bounds(
        &compiled.job,
        u32::try_from(compiled.scale)
            .map_err(|_| Error::Refused("invalid coordinate scale".into()))?,
    )?;
    let extent = c.extent().ok_or_else(|| Error::Refused("machine travel is unknown".into()))?;
    let low = [bounds.min.x + zero[0], bounds.min.y + zero[1]];
    let high = [bounds.max.x + zero[0], bounds.max.y + zero[1]];
    let over = [
        (extent[0][0] - low[0], "on the left"),
        (high[0] - extent[0][1], "on the right"),
        (extent[1][0] - low[1], "at the front"),
        (high[1] - extent[1][1], "at the back"),
    ];
    match over.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
        Some((by, side)) if by > 1e-9 => Err(Error::Refused(format!(
            "the positioned cut leaves machine travel by {:.0} mm {side}; adjust the sheet position",
            by.ceil()
        ))),
        _ => Ok(()),
    }
}
