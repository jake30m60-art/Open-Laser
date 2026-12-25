// SPDX-License-Identifier: GPL-3.0-or-later

//! Large format: a job longer than the machine's Y travel, cut in sections.
//! The whole drawing stays one job; the draft prepares the active section.
//! After a section is cut the sheet is pushed on, the operator puts the red
//! pointer on the two crosses the section before engraved, and the sheet's
//! place and angle follow from them. Until then nothing runs.

use crate::coordinator::{Coordinator, FRESH_FEEDBACK_MS, Shared};
use crate::document::{Compiled, Gate, Preview, RecipeView, WholeJob};
use crate::draft::{CompiledJob, Draft, Prepared, is_engraving};
use crate::layers::Layered;
use crate::{Error, Result};
use openlaser_core::LaserMode;
use openlaser_core::geometry::{Bounds, Drawing, Point, Transform};
use openlaser_core::nesting::NestStock;
use openlaser_core::toolpath::Toolpath;
use openlaser_library::placement::Placement;
use openlaser_library::sections::{Place, Sections};
use openlaser_library::{Id, Recipe};
use openlaser_prep::sections::{self, Division, MARK_LAYER, MIN_MARK_DISTANCE, Options};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How far a section keeps from the ends of the travel.
const TRAVEL_MARGIN: f64 = 5.;
/// How far past a boundary the crosses may lie.
const MARK_ZONE: f64 = 60.;
/// How much shorter than the head reaches a section is to begin with: room
/// for the crosses past it, and for a sheet not pushed on exactly.
const SPARE: f64 = 90.;
/// The travel assumed while the machine is unknown.
const DEFAULT_TRAVEL: [[f64; 2]; 2] = [[0., 1371.], [0., 950.]];
/// How far the crosses' distance may be off before the sheet's place is
/// refused, millimetres. Nearer than this it is shown, for the operator to
/// judge.
const DISTANCE_TOLERANCE: f64 = 1.;
/// The most the pushed sheet may lie turned.
const MAX_ANGLE_DEG: f64 = 10.;
/// The height the crosses are engraved at unless set: low, for a fine line.
const MARK_HEIGHT: &str = "1";
/// The recipe values the operator may set for the crosses.
const MARK_KEYS: [&str; 7] =
    ["CutSpeed", "CutPower", "CutDuty", "CutPeakCurrent", "CutFreq", "CutHeight", "CutAirPressure"];
/// What the crosses take from the job they are engraved with, so nothing
/// is changed over on the machine for them.
const JOB_KEYS: [&str; 6] = [
    "CutGasType",
    crate::recipes::CO2_VALVE_MARK,
    crate::recipes::setup::NOZZLE_DIAMETER,
    crate::recipes::setup::NOZZLE_TYPE,
    crate::recipes::setup::FOCUS,
    crate::recipes::setup::LENS,
];

/// One section, for the screen.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SectionView {
    /// From where to where along the drawing's Y it lies.
    pub from: f64,
    /// Its end.
    pub to: f64,
    /// How many contours and pieces are cut in it.
    pub cuts: usize,
    /// What is cut in it, as polylines in drawing coordinates; engraved
    /// areas are left out.
    pub paths: Vec<Vec<[f64; 2]>>,
    /// The two crosses it engraves for the next one; none when it is the
    /// last, or there is no room.
    pub marks: Option<[[f64; 2]; 2]>,
}

/// A job cut in sections, for the screen.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
#[allow(clippy::struct_excessive_bools, reason = "facts for the screen, each its own")]
pub struct SectionsView {
    /// The longest stretch one section covers when it is divided
    /// automatically.
    pub max_length: f64,
    /// The longest a section can be on this machine.
    pub longest: f64,
    /// The overlap at a boundary.
    pub overlap: f64,
    /// Sheet around the drawing.
    pub edge: f64,
    /// Width of a cross.
    pub mark_size: f64,
    /// The boundaries were set by hand.
    pub own_boundaries: bool,
    /// The crosses were set by hand.
    pub own_marks: bool,
    /// The recipe that engraves the crosses.
    pub mark: Option<RecipeView>,
    /// Every section in order; empty while they cannot be worked out.
    pub sections: Vec<SectionView>,
    /// The section shown and cut next.
    pub active: usize,
    /// How many are cut.
    pub done: usize,
    /// A sheet is under way: the division is fixed until a new one.
    pub started: bool,
    /// The crosses found for the active section.
    pub found: [bool; 2],
    /// Where the head finds the two crosses: expected before they are
    /// found, exact once the sheet's place is known. In machine millimetres.
    pub targets: Option<[[f64; 2]; 2]>,
    /// The sheet's place is known.
    pub aligned: bool,
    /// How much farther apart than engraved the crosses were found.
    pub distance_off: Option<f64>,
    /// How far to push the sheet towards the front for the active section.
    pub push: Option<f64>,
    /// The section cut last can be taken up again: the sheet has not moved.
    pub can_go_back: bool,
    /// Why the active section must not run now.
    pub blocked: Option<String>,
}

/// What preparation worked out, kept beside the prepared toolpath.
#[derive(Clone, Debug)]
pub(crate) struct Worked {
    pub division: Division,
    pub views: Vec<SectionView>,
    /// The extent of each section, crosses included.
    pub extents: Vec<Bounds>,
    /// The sections that are not up, each with its index: for the time and
    /// the gas of the whole job.
    pub rest: Vec<(usize, Prepared)>,
    /// The whole job's toolpath and the drawing it was made from, to find
    /// room for a cross.
    pub toolpath: Toolpath,
    pub sheet: Drawing,
}

impl Worked {
    /// The extent of a section in drawing coordinates, with the crosses it
    /// engraves and those the head must reach before it.
    fn extent(&self, index: usize) -> Option<Bounds> {
        let mut extent = *self.extents.get(index)?;
        let before = index.checked_sub(1).and_then(|b| self.views[b].marks);
        for at in before.into_iter().flatten() {
            extent.include(at.into());
        }
        Some(extent)
    }

    /// Whether any section is longer than the travel along Y.
    fn too_long(&self, travel: [f64; 2]) -> bool {
        let longest = travel[1] - travel[0] + 1e-6;
        (0..self.views.len()).any(|i| self.extent(i).is_some_and(|e| e.height() > longest))
    }
}

/// The sections of a divided job that are not up, ready to be compiled for
/// what the whole job takes.
pub(crate) struct Rest {
    worked: Arc<Worked>,
    /// What cuts the contours of each.
    layered: Vec<Layered>,
}

impl Rest {
    /// Nothing for a job cut in one piece.
    pub(crate) fn of(
        draft: &Draft,
        layered: impl Fn(&Prepared) -> Result<Layered>,
    ) -> Result<Option<Self>> {
        let Some(worked) = draft.sections_worked.clone().filter(|w| !w.rest.is_empty()) else {
            return Ok(None);
        };
        let layered = worked.rest.iter().map(|(_, part)| layered(part)).collect::<Result<_>>()?;
        Ok(Some(Self { worked, layered }))
    }

    /// The time and usage of all sections, of which `up` is the one that is
    /// up. An error in a later one shows before the sheet is begun with.
    pub(crate) fn whole(
        &self,
        up: &Compiled,
        compile: impl Fn(&Prepared, &Layered) -> Result<CompiledJob>,
    ) -> Result<WholeJob> {
        let mut whole = WholeJob { seconds: up.seconds, usage: up.usage.clone() };
        for ((index, part), layered) in self.worked.rest.iter().zip(&self.layered) {
            if part.contours.is_empty() {
                continue;
            }
            let part = compile(part, layered)
                .map_err(|error| refused(format!("section {}: {error}", index + 1)))?;
            whole.seconds += part.view.seconds;
            whole.usage.accumulate(&part.view.usage, 1.);
        }
        Ok(whole)
    }
}

/// A change to the division or its progress.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SectionsChange {
    /// Divides the job.
    On {},
    /// Cuts it in one piece again.
    Off {},
    /// Turns the whole drawing by a quarter, its length along Y.
    Turn {},
    /// Changes how it is divided.
    Settings {
        /// Longest section.
        max_length: f64,
        /// Overlap at a boundary.
        overlap: f64,
        /// Sheet around the drawing.
        edge: f64,
        /// Width of a cross.
        mark_size: f64,
    },
    /// Puts the boundaries by hand, or back to automatic with none.
    Boundaries {
        /// Along Y, in order.
        at: Option<Vec<f64>>,
    },
    /// Puts one cross by hand, or all back to automatic with none.
    Mark {
        /// Which boundary's cross and which of the two, and where to.
        at: Option<MarkPlace>,
    },
    /// Engraves the crosses with a recipe.
    Recipe {
        /// An engraving recipe of the job's laser.
        recipe: Id,
    },
    /// Sets values of the crosses' recipe by hand.
    Values {
        /// Speed, power, duty, frequency, height and gas pressure.
        values: BTreeMap<String, String>,
    },
    /// Shows a section; free to choose until the first is cut.
    Show {
        /// Which.
        section: usize,
    },
    /// The head stands on a cross of the pushed sheet.
    Found {
        /// The left one, 0, or the right one, 1.
        mark: usize,
    },
    /// Forgets the crosses found, to find them again.
    Again {},
    /// Takes the active section as cut and goes on to the next.
    Cut {},
    /// Takes the section cut last up again, the sheet still in its place.
    Back {},
    /// Starts over with the first section, for a new sheet.
    Restart {},
}

impl SectionsChange {
    /// Whether it changes how the drawing is divided, which stays as it is
    /// while a sheet is under way.
    const fn divides(&self) -> bool {
        matches!(
            self,
            Self::On {}
                | Self::Off {}
                | Self::Turn {}
                | Self::Settings { .. }
                | Self::Boundaries { .. }
                | Self::Mark { .. }
        )
    }
}

/// A cross put by hand.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkPlace {
    /// The boundary it lies past.
    pub boundary: usize,
    /// The left one, 0, or the right one, 1.
    pub mark: usize,
    /// Where, in drawing coordinates.
    pub to: [f64; 2],
}

fn refused(reason: impl Into<String>) -> Error {
    Error::Refused(reason.into())
}

/// The settings as the preparation takes them.
pub(crate) fn options(draft: &Draft, sections: &Sections) -> Options {
    let travel = draft.travel.unwrap_or(DEFAULT_TRAVEL);
    let reach = |axis: usize| travel[axis][1] - travel[axis][0] - 2. * TRAVEL_MARGIN;
    // The crosses keep the margin every cut keeps to the sheet's edge.
    let margin =
        draft.current.nesting.as_ref().map_or(0., openlaser_core::nesting::Nesting::margin);
    let by = Point::new(margin, margin);
    let sheet = draft.stock_bounds().map(|b| Bounds { min: b.min + by, max: b.max - by });
    let lead = draft
        .current
        .features
        .leads
        .as_ref()
        .and_then(|l| l.entry)
        .map_or(3., |l| (l.length.0 + l.radius.0).clamp(1., 15.));
    Options {
        max_length: sections.max_length,
        reach: reach(1),
        width: reach(0),
        overlap: sections.overlap,
        lead,
        edge: sections.edge,
        sheet,
        mark_size: sections.mark_size,
        mark_zone: MARK_ZONE,
    }
}

/// Divides a toolpath, and gives every section's own. What is not up stays
/// to be prepared. Of a job of which only a selection is cut, `all` is the
/// whole: the selection is divided as that is, so a contour stays in its
/// section and the crosses where they are. Only one that fits the table is
/// not divided before a sheet is begun with, as for a try on a remnant.
pub(crate) fn work_out(
    toolpath: Toolpath,
    all: Option<Toolpath>,
    sheet: Drawing,
    options: &Options,
    settings: &Sections,
) -> Result<(Worked, Vec<Toolpath>)> {
    let fits = || toolpath.bounds().is_some_and(|b| b.height() <= options.reach);
    let division = if all.is_some() && !settings.started && fits() {
        sections::divide(&toolpath, &sheet.contours, options, Some(&[]), None)?
    } else {
        let marks: Option<Vec<[Point; 2]>> =
            settings.marks.as_ref().map(|m| m.iter().map(|pair| pair.map(Point::from)).collect());
        sections::divide(
            all.as_ref().unwrap_or(&toolpath),
            &sheet.contours,
            options,
            settings.boundaries.as_deref(),
            marks.as_deref(),
        )?
    };
    let count = division.boundaries.len() + 1;
    let edge = |i: usize| match i {
        0 => division.bounds.min.y,
        i if i == count => division.bounds.max.y,
        i => division.boundaries[i - 1],
    };
    let (mut views, mut extents) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let mut parts = Vec::with_capacity(count);
    for index in 0..count {
        let part = sections::section(&toolpath, &division, options, index)?;
        let (from, to) = (edge(index), edge(index + 1));
        let cuts = || part.contours.iter().filter(|c| c.layer != MARK_LAYER);
        views.push(SectionView {
            from,
            to,
            cuts: cuts().count(),
            paths: cuts()
                .filter(|c| !sections::is_fill(c))
                .map(|c| {
                    let curves: Vec<_> = c.segments.iter().map(|s| s.curve).collect();
                    crate::draft::outline_of(&curves)
                })
                .collect(),
            marks: division.marks.get(index).copied().flatten().map(|m| m.map(Into::into)),
        });
        extents.push(part.bounds().unwrap_or(Bounds {
            min: Point::new(division.bounds.min.x, from.min(to)),
            max: Point::new(division.bounds.max.x, from.max(to)),
        }));
        parts.push(part);
    }
    let toolpath = all.unwrap_or(toolpath);
    Ok((Worked { division, views, extents, rest: Vec::new(), toolpath, sheet }, parts))
}

/// The preview without the crosses: they belong to no part, and the screen
/// draws them from the sections.
pub(crate) fn without_crosses(preview: &Arc<Preview>) -> Arc<Preview> {
    if preview.contours.iter().all(|c| c.layer != MARK_LAYER) {
        return Arc::clone(preview);
    }
    let mut preview = Preview::clone(preview);
    preview.contours.retain(|c| c.layer != MARK_LAYER);
    Arc::new(preview)
}

/// The crosses' recipe as it runs in the job: with the job's own gas,
/// nozzle and focus.
pub(crate) fn mark_in_job(draft: &Draft) -> Result<Recipe> {
    let mark = draft.current.sections.as_ref().and_then(|s| s.mark.as_ref());
    let mark =
        mark.ok_or_else(|| refused("choose how the crosses are engraved under Large format"))?;
    let mut mark = mark.clone();
    if let Some(job) = &draft.current.recipe {
        if job.laser != mark.laser {
            return Err(refused(
                "the crosses' recipe is for the other laser; choose another under Large format",
            ));
        }
        for key in JOB_KEYS {
            match job.attributes.get(key) {
                Some(value) => mark.attributes.insert(key.to_owned(), value.clone()),
                None => mark.attributes.remove(key),
            };
        }
    }
    Ok(mark)
}

/// The recipe the crosses start with: `from`, lowered for a fine line.
fn mark_recipe(from: &Recipe) -> Recipe {
    let mut recipe = from.clone();
    if from.laser == LaserMode::Fiber {
        for (key, value) in [("CutHeight", MARK_HEIGHT), ("OpenLaserEngravingHeight", "follow")] {
            recipe.attributes.insert(key.to_owned(), value.to_owned());
        }
    }
    recipe.film = None;
    recipe
}

/// An engraving recipe made from the job's own, when the library has none.
fn plain_mark(job: &Recipe) -> Recipe {
    let mut recipe = mark_recipe(job);
    let duty = if job.laser == LaserMode::Co2 { "CutDuty" } else { "CutPower" };
    for (key, value) in [
        ("OpenLaserProcess", "engrave"),
        ("ManuType", "1"),
        ("PreDrill", "0"),
        ("EnableSmoothPierce", "0"),
        ("CleanResidue_Enable", "0"),
        ("PowerAdjustWithSpeed", "0"),
        ("FreqAdjustWithSpeed", "0"),
        ("CutSpeed", "100"),
        ("CutPeakCurrent", "30"),
        ("CutFreq", "5000"),
        (duty, "30"),
    ] {
        recipe.attributes.insert(key.to_owned(), value.to_owned());
    }
    recipe
}

impl Draft {
    /// How many sections the job has, as last worked out.
    fn section_count(&self) -> usize {
        self.sections_worked.as_ref().map_or(1, |w| w.views.len())
    }

    /// Whether the sheet is not done with the section that is up: more of it
    /// is cut after the next push.
    pub(crate) fn sheet_goes_on(&self) -> bool {
        self.current.sections.as_ref().is_some_and(|s| s.active + 1 < self.section_count())
    }

    /// Whether another section than the one that is up cuts any of the
    /// placed contours `group`.
    pub(crate) fn cut_in_other_sections(&self, group: &[usize]) -> bool {
        let cuts = |instance: &crate::document::InstanceView| {
            group.iter().any(|i| {
                let placed = &self.current.placed[*i];
                placed.source == instance.source && placed.copy == instance.copy
            })
        };
        self.sections_worked.as_ref().is_some_and(|worked| {
            worked.rest.iter().any(|(_, part)| part.instances.iter().flatten().any(cuts))
        })
    }

    /// The drawing with the free sheet around it, when it is divided.
    pub(crate) fn divided_sheet(&self) -> Option<Bounds> {
        let edge = self.current.sections.as_ref()?.edge;
        let bounds = self.sections_worked.as_ref().filter(|w| w.views.len() > 1)?.division.bounds;
        let by = Point::new(edge, edge);
        Some(Bounds { min: bounds.min - by, max: bounds.max + by })
    }

    /// The crosses to find for the active section: those the one before
    /// engraved.
    fn marks_to_find(&self) -> Option<[[f64; 2]; 2]> {
        let before = self.current.sections.as_ref()?.active.checked_sub(1)?;
        self.sections_worked.as_ref()?.views.get(before)?.marks
    }

    /// The active section's extent in drawing coordinates, with the crosses
    /// the head must reach first.
    fn section_extent(&self) -> Option<Bounds> {
        self.sections_worked.as_ref()?.extent(self.current.sections.as_ref()?.active)
    }

    /// A rectangular sheet where it lies about the drawing, when one is
    /// chosen.
    fn stock_bounds(&self) -> Option<Bounds> {
        let placed = crate::nesting::placed_nesting(self);
        match placed.as_ref().or(self.current.nesting.as_ref()).map(|n| &n.stock) {
            Some(NestStock::Rectangle { bounds }) => Some(*bounds),
            _ => None,
        }
    }

    /// Lays the sheet where the active section lies in the middle of the
    /// travel: where the push should bring it.
    fn expect_section(&mut self) {
        let Some(extent) = self.section_extent() else { return };
        let travel = self.travel.unwrap_or(DEFAULT_TRAVEL);
        let stock = self.stock_bounds();
        let Some(offset) = self.current.sheet_offset.as_mut() else { return };
        offset[1] = f64::midpoint(travel[1][0], travel[1][1]) - extent.center().y;
        // A sheet with a place of its own is pushed on with the drawing.
        self.current.sheet_corner =
            stock.map(|stock| [stock.min.x + offset[0], stock.min.y + offset[1]]);
        self.current.sheet_angle_deg = None;
    }

    pub(crate) fn sections_view(&self) -> Option<SectionsView> {
        let s = self.current.sections.as_ref()?;
        let marks = self.marks_to_find();
        let targets = marks.zip(self.current.sheet_offset).map(|(marks, offset)| {
            let at = marks.map(|m| self.turned([m[0] + offset[0], m[1] + offset[1]], 1.));
            // One cross found tells how far the sheet was pushed: the other
            // one lies off by as much.
            let off =
                s.found.iter().zip(at).find_map(|(f, at)| f.map(|f| [f[0] - at[0], f[1] - at[1]]));
            match off.filter(|_| !s.aligned) {
                Some(off) => at.map(|at| [at[0] + off[0], at[1] + off[1]]),
                None => at,
            }
        });
        let push = s.before.filter(|_| s.active > 0 && !s.aligned).and_then(|before| {
            self.current.sheet_offset.map(|offset| before.offset[1] - offset[1])
        });
        let distance_off = match (s.found, marks) {
            ([Some(left), Some(right)], Some(drawn)) => {
                let drawn = Point::from(drawn[0]).distance(drawn[1].into());
                Some(Point::from(left).distance(right.into()) - drawn)
            }
            _ => None,
        };
        Some(SectionsView {
            max_length: s.max_length,
            longest: options(self, s).longest(),
            overlap: s.overlap,
            edge: s.edge,
            mark_size: s.mark_size,
            own_boundaries: if s.started { s.by_hand[0] } else { s.boundaries.is_some() },
            own_marks: if s.started { s.by_hand[1] } else { s.marks.is_some() },
            mark: s.mark.as_ref().map(RecipeView::new),
            sections: self.sections_worked.as_ref().map_or_else(Vec::new, |w| w.views.clone()),
            active: s.active,
            done: s.done,
            started: s.started,
            found: s.found.map(|f| f.is_some()),
            targets,
            aligned: s.aligned,
            distance_off,
            push,
            can_go_back: s.can_go_back(),
            blocked: self.sections_blocked().map(ToOwned::to_owned),
        })
    }

    /// Why the active section must not run now.
    pub(crate) fn sections_blocked(&self) -> Option<&'static str> {
        let s = self.current.sections.as_ref()?;
        let worked = self.sections_worked.as_ref()?;
        let count = worked.views.len();
        if count < 2 {
            None
        } else if s.done >= count {
            Some("every section of this sheet is cut; start a new sheet under Large format")
        } else if s.active != s.done {
            Some("show the section that is cut next under Large format")
        } else if worked.too_long(self.travel.unwrap_or(DEFAULT_TRAVEL)[1]) {
            Some("a section is longer than the machine reaches; move its boundaries")
        } else if s.active + 1 < count && worked.views[s.active].marks.is_none() {
            Some("there is no room in the waste for the crosses; place them under Large format")
        } else if s.active > 0 && !s.aligned {
            Some("push the sheet on and find both crosses under Large format first")
        } else if worked.views[s.active].cuts == 0 && self.current.features.only_contours.is_some()
        {
            Some(
                "the selected contours are not in this section; choose Cut everything or select others",
            )
        } else if worked.views[s.active].cuts == 0 && s.active + 1 == count {
            Some(
                "nothing is cut in this section; choose This section is cut already under Large format",
            )
        // Any other without cuts still engraves the crosses that the next
        // one is found by.
        } else {
            None
        }
    }

    /// Fixes the boundaries and crosses for the sheet that is under way.
    fn freeze_sections(&mut self) {
        let Some(worked) = self.sections_worked.clone() else { return };
        let first = match &self.current.placement {
            Some(Placement::Fixed { origin }) => Some(*origin),
            _ => None,
        };
        if let Some(s) = self.current.sections.as_mut().filter(|s| !s.started) {
            s.first = first;
            s.by_hand = [s.boundaries.is_some(), s.marks.is_some()];
            let boundaries = worked.division.boundaries.clone();
            s.marks = worked.views.iter().take(boundaries.len()).map(|v| v.marks).collect();
            s.boundaries = Some(boundaries);
            s.started = true;
        }
    }

    /// Goes on to the next section once the active one is cut.
    fn advance_section(&mut self) {
        let count = self.section_count();
        self.freeze_sections();
        let before = self.current.sheet_offset.zip(self.origin()).map(|(offset, origin)| Place {
            offset,
            corner: self.current.sheet_corner,
            angle_deg: self.current.sheet_angle_deg,
            origin,
        });
        let Some(s) = &mut self.current.sections else { return };
        s.before = before;
        s.done += 1;
        s.active = s.done.min(count - 1);
        s.found = [None; 2];
        s.aligned = false;
        if s.done < count {
            // Found by the crosses, never taken from the head.
            self.expect_section();
            if let Some(origin) = self.origin() {
                self.current.placement = Some(Placement::Fixed { origin });
            }
            self.capture_epoch = None;
            self.capture_used = false;
        }
    }

    /// Takes the section cut last up again where the sheet lay for it.
    fn section_back(&mut self) -> Result<()> {
        let Some(s) = self.current.sections.as_mut().filter(|s| s.can_go_back()) else {
            return Err(refused("the sheet was moved on; the section before cannot be cut again"));
        };
        let Some(place) = s.before.take() else { return Ok(()) };
        s.done -= 1;
        s.active = s.done;
        s.found = [None; 2];
        s.aligned = s.done > 0;
        self.current.sheet_offset = Some(place.offset);
        self.current.sheet_corner = place.corner;
        self.current.sheet_angle_deg = place.angle_deg;
        self.current.placement = Some(Placement::Fixed { origin: place.origin });
        Ok(())
    }

    /// The sheet's place from the two crosses found.
    fn align_section(&mut self) -> Result<()> {
        let marks = self.marks_to_find().ok_or_else(|| refused("nothing prepared"))?;
        let Some([Some(a), Some(b)]) = self.current.sections.as_ref().map(|s| s.found) else {
            return Ok(());
        };
        let points = |p: [[f64; 2]; 2]| p.map(Point::from);
        let ([drawn_a, drawn_b], [a, b]) = (points(marks), points([a, b]));
        let off = a.distance(b) - drawn_a.distance(drawn_b);
        if off.abs() > DISTANCE_TOLERANCE {
            return Err(refused(format!(
                "the crosses are {:.2} mm {} than engraved; find both again",
                off.abs(),
                if off > 0. { "farther apart" } else { "nearer together" }
            )));
        }
        let turn = ((b - a).angle() - (drawn_b - drawn_a).angle()).to_degrees();
        let turn = (turn + 180.).rem_euclid(360.) - 180.;
        if turn.abs() > MAX_ANGLE_DEG {
            return Err(refused(format!(
                "the sheet would lie turned by {turn:.1}°; the two crosses may be swapped"
            )));
        }
        let (here, drawn) = (a.lerp(b, 0.5), drawn_a.lerp(drawn_b, 0.5));
        // The sheet turns about its corner; one without a place of its own
        // about the middle between the crosses.
        let about = self.stock_bounds().map_or(drawn, |stock| stock.min);
        let (sin, cos) = turn.to_radians().sin_cos();
        let off = about - drawn;
        let corner = here + Point::new(cos * off.x - sin * off.y, sin * off.x + cos * off.y);
        let before =
            (self.current.sheet_corner, self.current.sheet_angle_deg, self.current.sheet_offset);
        self.current.sheet_corner = Some(corner.into());
        self.current.sheet_angle_deg = Some(turn);
        self.current.sheet_offset = Some([corner.x - about.x, corner.y - about.y]);
        if let Some(reason) = self.outside_travel() {
            (self.current.sheet_corner, self.current.sheet_angle_deg, self.current.sheet_offset) =
                before;
            return Err(refused(reason));
        }
        if let Some(origin) = self.origin() {
            self.current.placement = Some(Placement::Fixed { origin });
        }
        if let Some(s) = &mut self.current.sections {
            s.aligned = true;
        }
        Ok(())
    }

    /// How to move the sheet when the active section, as it lies, leaves the
    /// travel.
    fn outside_travel(&self) -> Option<String> {
        let (extent, travel) = (self.section_extent()?, self.travel?);
        let offset = self.current.sheet_offset?;
        let corners = [
            [extent.min.x, extent.min.y],
            [extent.max.x, extent.min.y],
            [extent.max.x, extent.max.y],
            [extent.min.x, extent.max.y],
        ]
        .map(|c| self.turned([c[0] + offset[0], c[1] + offset[1]], 1.));
        // The way to push the sheet when it lies too low, and too high.
        let ways = [["to the right", "to the left"], ["to the back", "to the front"]];
        for axis in [1, 0] {
            let low = corners.iter().map(|c| c[axis]).fold(f64::INFINITY, f64::min);
            let high = corners.iter().map(|c| c[axis]).fold(f64::NEG_INFINITY, f64::max);
            let (under, over) = (travel[axis][0] - low, high - travel[axis][1]);
            if under > 1e-6 || over > 1e-6 {
                let (by, way) = if under > over { (under, 0) } else { (over, 1) };
                return Some(format!(
                    "the section leaves the machine: push the sheet {:.0} mm {}, then find both crosses again",
                    (by + 1.).ceil(),
                    ways[axis][way]
                ));
            }
        }
        None
    }
}

impl Coordinator {
    /// Whether the active section may run.
    pub(crate) fn sections_gate(&self) -> Gate {
        match self.draft.as_ref().and_then(Draft::sections_blocked) {
            Some(reason) => Gate::closed(reason),
            None => Gate::open(),
        }
    }

    fn sections(&self) -> Option<&Sections> {
        self.draft.as_ref()?.current.sections.as_ref()
    }

    /// The job's origin was set: on a sheet with a place of its own the work
    /// lies elsewhere now, and the crosses must stay in its waste.
    pub(crate) fn work_moved(&mut self) {
        let on_sheet = |draft: &Draft| {
            draft.current.sections.is_some()
                && draft.current.sheet_corner.is_some()
                && draft.stock_bounds().is_some()
        };
        if self.draft.as_ref().is_some_and(on_sheet) {
            self.reprepare();
        }
    }

    /// Refuses to lay the sheet by other means while a sheet is under way:
    /// the crosses place it.
    pub(crate) fn not_by_crosses(&self) -> Result<()> {
        if self.sections().is_some_and(|s| s.started) {
            return Err(refused("the crosses place this sheet; see Large format"));
        }
        Ok(())
    }

    /// The cross that is looked for now: 0 for the left one, 1 for the right.
    pub(crate) fn cross_to_find(&self) -> Option<usize> {
        let count = self.draft.as_ref()?.section_count();
        let s = self.sections().filter(|s| s.done > 0 && s.done < count && !s.aligned)?;
        s.found.iter().position(Option::is_none)
    }

    /// The cross the head goes to instead of the origin, which lies off the
    /// machine once the sheet is pushed on.
    pub(crate) fn cross_to_go(&self) -> Option<usize> {
        self.sections().filter(|s| s.active > 0).map(|_| self.cross_to_find().unwrap_or(0))
    }

    /// Gives the crosses a recipe of the job's laser when they have none.
    pub(crate) fn fit_mark(&mut self) {
        let first = self.first_mark();
        let Some(draft) = &mut self.draft else { return };
        let laser = draft.current.recipe.as_ref().map(|r| r.laser);
        if let Some(sections) = &mut draft.current.sections
            && sections.mark.as_ref().is_none_or(|m| Some(m.laser) != laser)
        {
            sections.mark = first;
        }
    }

    /// The engraving recipe the crosses start with: the newest one of this
    /// material, else of this laser, else the job's own turned down.
    fn first_mark(&self) -> Option<Recipe> {
        let job = self.draft.as_ref()?.current.recipe.as_ref()?;
        let fitting = || self.library.recipes().filter(|r| r.laser == job.laser && is_engraving(r));
        fitting()
            .filter(|r| r.name == job.name)
            .max_by_key(|r| r.updated)
            .or_else(|| fitting().max_by_key(|r| r.updated))
            .map_or_else(|| Some(plain_mark(job)), |r| Some(mark_recipe(r)))
    }

    /// A cut ran to its end: when it was a whole section, the next one is up.
    pub(crate) fn section_cut(&mut self) {
        let Some(draft) = self.draft.as_mut() else { return };
        if draft.section_count() < 2 || draft.sections_blocked().is_some() {
            return;
        }
        if draft.current.features.only_contours.is_some() {
            self.note(
                "Only the selection was cut. Once all of this section is cut, choose This section is cut already under Large format.",
                false,
            );
            return;
        }
        draft.advance_section();
        self.after_section();
    }

    fn after_section(&mut self) {
        let Some(draft) = &self.draft else { return };
        let count = draft.section_count();
        let done = draft.current.sections.as_ref().map_or(0, |s| s.done);
        if done < count {
            // What was cut lies elsewhere now.
            self.set_sheet_cuts(Vec::new());
        }
        self.reprepare();
        self.note(
            if done < count {
                format!(
                    "Section {done} of {count} is cut. Push the sheet on, then find both crosses under Large format."
                )
            } else {
                format!("All {count} sections are cut.")
            },
            false,
        );
    }

    /// Where the head stands, still and fresh.
    fn standing(&self) -> Result<[f64; 2]> {
        let state = self.machine.state();
        if !state.session.homed {
            return Err(refused("home XY first"));
        }
        state
            .feedback
            .filter(|f| f.age_ms <= FRESH_FEEDBACK_MS && f.stationary)
            .map(|f| [f.position_mm[0], f.position_mm[1]])
            .ok_or_else(|| refused("wait until the head stands still"))
    }

    /// Divides the job.
    fn divide_job(&mut self) -> Result<()> {
        let first = self.first_mark();
        let draft = self.draft_mut()?;
        if draft.current.sheets.is_some() {
            return Err(refused("large format works with one sheet; this job has several"));
        }
        if draft.current.sections.is_none() {
            let sections = Sections { mark: first, ..Sections::default() };
            let max_length = ((options(draft, &sections).reach - SPARE) / 10.).floor() * 10.;
            draft.remember();
            draft.current.sections = Some(Sections { max_length, ..sections });
        }
        self.reprepare();
        Ok(())
    }

    /// Turns the whole drawing by a quarter, its front-left corner staying.
    fn turn_drawing(&mut self) -> Result<()> {
        let draft = self.draft_mut()?;
        let all: Vec<usize> = (0..draft.current.placed.len()).collect();
        let laid = crate::draft::place(&draft.drawing()?.clone(), &draft.current.placed);
        let bounds = laid.bounds().ok_or_else(|| refused("nothing prepared"))?;
        // Counter-clockwise: what was the bottom edge is the right one.
        let turned =
            Transform([0., 1., -1., 0., bounds.min.x + bounds.max.y, bounds.min.y - bounds.min.x]);
        self.transform(&all, Some(turned))?;
        if let Some(sections) = &mut self.draft_mut()?.current.sections {
            (sections.boundaries, sections.marks) = (None, None);
            sections.active = 0;
        }
        self.reprepare();
        Ok(())
    }

    /// The head stands on a cross.
    fn cross_found(&mut self, mark: usize) -> Result<()> {
        let at = self.standing()?;
        let draft = self.draft_mut()?;
        let count = draft.section_count();
        let sections = draft
            .current
            .sections
            .as_mut()
            .filter(|s| s.done > 0 && s.done < count)
            .ok_or_else(|| refused("cut the first section first"))?;
        let place = sections
            .found
            .get_mut(mark)
            .ok_or_else(|| Error::Request("there is no such cross".into()))?;
        *place = Some(at);
        sections.aligned = false;
        if let Err(error) = draft.align_section() {
            // Both are found anew: which of them was off is not known.
            if let Some(s) = &mut draft.current.sections {
                s.found = [None; 2];
            }
            self.draft_changed();
            self.note(error.to_string(), true);
            return Ok(());
        }
        let aligned = draft.current.sections.as_ref().is_some_and(|s| s.aligned);
        let angle = draft.current.sheet_angle_deg.unwrap_or(0.);
        self.reprepare();
        self.note(
            if aligned {
                format!("The sheet is found, turned by {angle:.2}°. The next section is ready.")
            } else {
                "The first cross is taken. Go on to the other one.".to_owned()
            },
            false,
        );
        Ok(())
    }

    /// Changes the division or its progress.
    pub fn change_sections(&mut self, change: SectionsChange) -> Result<()> {
        self.idle()?;
        self.not_held()?;
        let started = self.sections().is_some_and(|s| s.started);
        if change.divides() && started {
            return Err(refused("a section of this sheet is already cut; start a new sheet first"));
        }
        match change {
            SectionsChange::On {} => return self.divide_job(),
            SectionsChange::Turn {} => return self.turn_drawing(),
            SectionsChange::Found { mark } => return self.cross_found(mark),
            SectionsChange::Cut {} => {
                let draft = self.draft_mut()?;
                let count = draft.section_count();
                let ready = draft.current.sections.as_ref().is_some_and(|s| {
                    count > 1 && s.done < count && s.active == s.done && (s.done == 0 || s.aligned)
                });
                if !ready {
                    return Err(refused("this section is not up yet"));
                }
                draft.advance_section();
                self.after_section();
                return Ok(());
            }
            SectionsChange::Back {} => self.draft_mut()?.section_back()?,
            SectionsChange::Restart {} => {
                self.restart_sections()?;
                self.set_sheet_cuts(Vec::new());
            }
            SectionsChange::Recipe { recipe } => {
                let recipe = self.library.recipe(&recipe)?.clone();
                let draft = self.draft_mut()?;
                let laser = draft.current.recipe.as_ref().map(|r| r.laser);
                if !is_engraving(&recipe) || laser.is_some_and(|l| l != recipe.laser) {
                    return Err(Error::Request(
                        "choose an engraving recipe of this job's laser".into(),
                    ));
                }
                draft.remember();
                draft.sections_mut()?.mark = Some(mark_recipe(&recipe));
            }
            SectionsChange::Values { values } => {
                self.fit_mark();
                self.draft_mut()?.set_mark_values(values)?;
            }
            SectionsChange::Again {} => {
                let draft = self.draft_mut()?;
                let sections = draft.sections_mut()?;
                sections.found = [None; 2];
                sections.aligned = false;
                if sections.done > 0 {
                    draft.expect_section();
                }
            }
            SectionsChange::Show { section } => {
                let draft = self.draft_mut()?;
                let count = draft.section_count();
                let sections = draft.sections_mut()?;
                if section >= count || (started && section != sections.done) {
                    return Err(refused(
                        "only the next section can be shown while a sheet is under way",
                    ));
                }
                sections.active = section;
            }
            SectionsChange::Off {} => {
                let draft = self.draft_mut()?;
                draft.remember();
                draft.current.sections = None;
            }
            SectionsChange::Settings { max_length, overlap, edge, mark_size } => {
                self.draft_mut()?.set_division([max_length, overlap, edge, mark_size])?;
            }
            SectionsChange::Boundaries { at } => self.draft_mut()?.set_boundaries(at)?,
            SectionsChange::Mark { at } => self.draft_mut()?.set_cross(at)?,
        }
        self.reprepare();
        Ok(())
    }

    /// Back to the first section, for a new sheet.
    fn restart_sections(&mut self) -> Result<()> {
        let draft = self.draft_mut()?;
        let stock = draft.stock_bounds();
        let sections = draft.sections_mut()?;
        let first = sections.first;
        *sections = sections.design();
        // The work lies on the next sheet as it did on this one.
        if let (Some(at), Some(NestStock::Rectangle { bounds })) =
            (stock, draft.current.nesting.as_mut().map(|n| &mut n.stock))
        {
            *bounds = at;
        }
        draft.current.sheet_corner = None;
        draft.current.sheet_angle_deg = None;
        draft.current.sheet_offset = None;
        draft.capture_epoch = None;
        draft.capture_used = false;
        // At a fixed place on the table the next sheet lies there again.
        draft.current.placement =
            Some(first.map_or(Placement::Head {}, |origin| Placement::Fixed { origin }));
        first.map_or(Ok(()), |origin| draft.place_anchor_at(origin))
    }
}

/// Setting the division by hand.
impl Draft {
    fn sections_mut(&mut self) -> Result<&mut Sections> {
        self.current.sections.as_mut().ok_or_else(|| refused("this job is not divided"))
    }

    fn set_mark_values(&mut self, values: BTreeMap<String, String>) -> Result<()> {
        for (key, value) in &values {
            let number = value.trim().parse::<f64>().ok().filter(|v| v.is_finite());
            if !MARK_KEYS.contains(&key.as_str()) || number.is_none_or(|v| v < 0.) {
                return Err(Error::Request(format!("{key} cannot be set to {value}")));
            }
        }
        self.sections_mut()?;
        self.remember();
        let mark =
            self.sections_mut()?.mark.as_mut().ok_or_else(|| refused("choose a material first"))?;
        for (key, value) in values {
            mark.attributes.insert(key, value.trim().to_owned());
        }
        Ok(())
    }

    fn set_division(&mut self, [max_length, overlap, edge, mark_size]: [f64; 4]) -> Result<()> {
        let next =
            Sections { max_length, overlap, edge, mark_size, ..self.sections_mut()?.clone() };
        let longest = options(self, &next).longest();
        let within = |v: f64, low: f64, high: f64| v.is_finite() && (low..=high).contains(&v);
        if !within(max_length, 100., longest) {
            return Err(Error::Request(format!(
                "a section can be 100 to {longest:.0} mm long on this machine"
            )));
        }
        if !(within(overlap, 0., 10.) && within(edge, 0., 500.) && within(mark_size, 2., 40.)) {
            return Err(Error::Request(
                "the overlap can be 0–10 mm, the sheet edge 0–500 mm, a cross 2–40 mm".into(),
            ));
        }
        self.remember();
        let sections = self.sections_mut()?;
        let longer = max_length.to_bits() != sections.max_length.to_bits();
        *sections = next;
        if longer {
            (sections.boundaries, sections.marks) = (None, None);
        }
        Ok(())
    }

    fn set_boundaries(&mut self, at: Option<Vec<f64>>) -> Result<()> {
        if let Some(at) = &at {
            let worked =
                self.sections_worked.as_ref().ok_or_else(|| refused("nothing prepared"))?;
            let bounds = worked.division.bounds;
            let longest =
                options(self, self.current.sections.as_ref().unwrap_or(&Sections::default()))
                    .longest();
            let mut from = bounds.min.y;
            for &y in at.iter().chain([&bounds.max.y]) {
                if !y.is_finite() || y <= from {
                    return Err(Error::Request(
                        "the boundaries must lie inside the drawing, one after the other".into(),
                    ));
                }
                if y - from > longest + 1e-6 {
                    return Err(Error::Request(format!(
                        "a section would be {:.0} mm long; on this machine it can be {longest:.0} mm",
                        y - from
                    )));
                }
                from = y;
            }
        }
        self.sections_mut()?;
        let marks = at.as_deref().and_then(|at| self.crosses_kept(at));
        let as_many = at.as_ref().is_some_and(|at| at.len() + 1 == self.section_count());
        self.remember();
        let sections = self.sections_mut()?;
        sections.boundaries = at.filter(|at| !at.is_empty());
        sections.marks = marks;
        if !as_many {
            sections.active = 0;
        }
        Ok(())
    }

    /// The crosses for boundaries moved to `at` when they were placed by
    /// hand: those of a boundary that stays are kept, the others found anew.
    /// Nothing when all are automatic, or a moved boundary has no room.
    fn crosses_kept(&self, at: &[f64]) -> Option<Vec<[[f64; 2]; 2]>> {
        let sections = self.current.sections.as_ref()?;
        let by_hand = sections.marks.as_ref()?;
        let worked = self.sections_worked.as_ref()?;
        let (before, bounds) = (&worked.division.boundaries, worked.division.bounds);
        if before.len() != at.len() || by_hand.len() != at.len() {
            return None;
        }
        let options = options(self, sections);
        let kept = |i: usize| {
            let height = by_hand[i][0][1];
            if (at[i] - before[i]).abs() < 1e-6 && options.reaches(at, bounds, i, height) {
                return Some(by_hand[i]);
            }
            let sheet = &worked.sheet.contours;
            sections::crosses(&worked.toolpath, sheet, bounds, &options, at, i)
                .map(|pair| pair.map(Into::into))
        };
        (0..at.len()).map(kept).collect()
    }

    fn set_cross(&mut self, at: Option<MarkPlace>) -> Result<()> {
        let Some(place) = at else {
            self.sections_mut()?;
            self.remember();
            self.sections_mut()?.marks = None;
            return Ok(());
        };
        let worked = self.sections_worked.clone().ok_or_else(|| refused("nothing prepared"))?;
        let boundaries = worked.division.boundaries.clone();
        let bounds = worked.division.bounds;
        let mut marks: Vec<[[f64; 2]; 2]> = worked
            .views
            .iter()
            .zip(&boundaries)
            // Where none was found they start at the drawing's edges.
            .map(|(v, y)| v.marks.unwrap_or([[bounds.min.x, y + 20.], [bounds.max.x, y + 20.]]))
            .collect();
        let to = Point::from(place.to);
        let (Some(pair), Some(y)) = (marks.get_mut(place.boundary), boundaries.get(place.boundary))
        else {
            return Err(Error::Request("there is no such boundary".into()));
        };
        if place.mark > 1 || !to.is_finite() {
            return Err(Error::Request("there is no such cross".into()));
        }
        let sections = self.current.sections.as_ref();
        let options = options(self, sections.ok_or_else(|| refused("this job is not divided"))?);
        // The section that engraves it reaches it, and the one that looks
        // for it reaches from it to its own end.
        let reached = options.reaches(&boundaries, bounds, place.boundary, to.y);
        if (to.y - y).abs() > MARK_ZONE || !reached {
            return Err(refused(format!(
                "a cross must lie within {MARK_ZONE:.0} mm of the boundary, so both sections reach it"
            )));
        }
        // Both lie on one line along X: the other one comes along.
        let other = sections::level_with(
            &worked.toolpath,
            &worked.sheet.contours,
            bounds,
            &options,
            to,
            pair[1 - place.mark].into(),
        );
        if to.distance(other) < MIN_MARK_DISTANCE {
            return Err(refused(format!(
                "the two crosses must be at least {MIN_MARK_DISTANCE:.0} mm apart"
            )));
        }
        pair[place.mark] = place.to;
        pair[1 - place.mark] = other.into();
        // Left stays left.
        if pair[0][0] > pair[1][0] {
            pair.swap(0, 1);
        }
        self.remember();
        let sections = self.sections_mut()?;
        sections.boundaries = Some(boundaries);
        sections.marks = Some(marks);
        Ok(())
    }
}

/// Changes the sections and works the job out anew, for a key that is not a
/// request of the screen.
pub(crate) async fn change(shared: &Shared, change: SectionsChange) -> Result<()> {
    let (input, revision) = {
        let mut coordinator = shared.lock().await;
        coordinator.change_sections(change)?;
        coordinator.queue_draft();
        (coordinator.preparation()?, coordinator.document().draft_revision)
    };
    crate::workspace::flush(shared).await?;
    crate::machine::work_out(shared, input, revision).await
}
