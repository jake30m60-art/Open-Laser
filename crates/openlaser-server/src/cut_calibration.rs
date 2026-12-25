// SPDX-License-Identifier: GPL-3.0-or-later
//! Cutting calibration coupons, staged as ordinary jobs: every test cut is
//! a layer of its own with a copy of the recipe at that cell's values, and
//! the coupon's outline, cut last with the recipe itself, frees it from the
//! sheet. The operator places and runs it like any job, then judges each
//! cut.
//!
//! Two coupons:
//! - Rings: one set of concentric rings per energy ratio. Inside a set the
//!   rings run from slow (small) to fast (large), so each ring can reach its
//!   speed; its duty is the recipe's duty times speed fraction times the
//!   set's ratio, so a ratio of 1 keeps the recipe's energy per millimetre.
//!   The result is the speed compensation curve.
//! - Base: straight-sided strips at the recipe's speed, duty and peak power
//!   varied around the recipe, to find the burr-free settings for the full
//!   speed cut.
//!
//! Every test cut stops short of its start (a seam gap), so nothing drops
//! or tips before the outline frees the coupon.

#![allow(clippy::cast_precision_loss, reason = "five-by-five calibration grids")]

use crate::draft::Draft;
use crate::{Coordinator, Error, Result};
use openlaser_core::LaserMode;
use openlaser_core::features::{
    CutOrder, Layer, LayerMode, Lead, LeadShape, Leads, Machining, OrderStrategy, Seam, Side,
};
use openlaser_core::geometry::{Contour, Curve, Drawing, Point};
use openlaser_core::units::{Degrees, Millimeters};
use openlaser_library::{Id, LayerChoice, Recipe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::TAU;
use std::fmt::Write;

/// Ring speeds, as fractions of the recipe's speed, from the inner ring out.
pub const RING_SPEEDS: [f64; 5] = [0.15, 0.25, 0.4, 0.65, 1.];
/// Energy per millimetre of each ring set, relative to the recipe: from
/// more than the recipe gives on a straight line down to half of it.
pub const RING_ENERGIES: [f64; 5] = [1.3, 1., 0.85, 0.7, 0.5];
/// Base coupon factors on the recipe's duty (columns) and peak power (rows).
pub const BASE_FACTORS: [f64; 5] = [1.2, 1.1, 1., 0.9, 0.8];
/// Pierce coupon factors on the recipe's pierce time (rows) and pierce duty
/// (columns), from the most energy to the least.
pub const PIERCE_TIMES: [f64; 5] = [1.5, 1.2, 1., 0.8, 0.6];
/// See [`PIERCE_TIMES`].
pub const PIERCE_DUTIES: [f64; 5] = [1.2, 1.1, 1., 0.9, 0.8];
/// Length of the cut after each test pierce, in millimetres.
const PIERCE_CUT: f64 = 8.;
/// Length and width of a base coupon strip, in millimetres.
/// A test strip's height, and its shortest length.
const STRIP: [f64; 2] = [40., 6.];
/// The largest circle the ring test lets a speed need; when the recipe's
/// speed needs more, the test is laid out as strips instead.
pub const RING_MAX_RADIUS: f64 = 25.;

/// The machine's cutting motion, which the coupons are sized from so every
/// test cut reaches its speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kinematics {
    /// Cutting acceleration in mm/s².
    pub acceleration: f64,
    /// Acceleration time in seconds.
    pub acceleration_time: f64,
    /// The spline accuracy rate.
    pub spline_accuracy: f64,
    /// The small-circle speed ratio, when that limit is on.
    pub small_circle_ratio: Option<f64>,
}

impl Default for Kinematics {
    /// The values the M-Laser installs with.
    fn default() -> Self {
        Self {
            acceleration: 6000.,
            acceleration_time: 0.25,
            spline_accuracy: 0.01,
            small_circle_ratio: None,
        }
    }
}

impl Kinematics {
    /// The machine's values from its parameters, each missing one at its
    /// default.
    #[must_use]
    pub fn of(bundle: &openlaser_xml::Bundle) -> Self {
        let read = |group: &str, tag: &str, key: &str| {
            bundle
                .group(group, tag)
                .ok()
                .and_then(|g| g.get(key))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.)
        };
        let default = Self::default();
        Self {
            acceleration: read("ManuParam", "MC", "ManuAcc").unwrap_or(default.acceleration),
            acceleration_time: read("ManuParam", "MC", "AccTime")
                .map_or(default.acceleration_time, |ms| ms * 0.001),
            spline_accuracy: read("ManuParam", "MC", "SplineAccuracyRate")
                .unwrap_or(default.spline_accuracy),
            small_circle_ratio: read("ManuParam", "MP", "EnableSmallCircleSpeedLimit")
                .and_then(|_| read("ManuParam", "MP", "SmallCircleSpeedLimitRatio")),
        }
    }

    /// The fastest the head runs round a circle of `radius`, as cuts are planned.
    fn arc_speed(&self, radius: f64) -> f64 {
        // Whole circles up to 6 mm count as small circles.
        let radius = match self.small_circle_ratio {
            Some(ratio) if radius <= 6. => radius * ratio,
            _ => radius,
        };
        openlaser_compiler::planner::arc_speed(radius, self.acceleration_time, self.spline_accuracy)
            .unwrap_or(0.)
    }

    /// How far the head travels from standstill to `speed`, the jerk
    /// limit included.
    fn ramp(&self, speed: f64) -> f64 {
        speed * (speed / self.acceleration + self.acceleration_time / 2.) / 2.
    }

    /// The smallest circle the head runs round at `speed`, with a twentieth
    /// to spare, long enough to speed up, run and slow down again.
    fn radius_for(&self, speed: f64) -> f64 {
        let target = speed * 1.05;
        let (mut low, mut high) = (0.1_f64, 10_000.);
        if self.arc_speed(high) < target {
            return high;
        }
        for _ in 0..60 {
            let middle = f64::midpoint(low, high);
            if self.arc_speed(middle) >= target {
                high = middle;
            } else {
                low = middle;
            }
        }
        high.max((2. * self.ramp(speed) + 20.) / std::f64::consts::TAU)
    }

    /// A strip long enough to run at `speed` for 20 mm on each long side,
    /// between speeding up from one corner and slowing down for the next;
    /// at least [`STRIP`]'s length, in whole 5 mm.
    fn strip_length(&self, speed: f64) -> f64 {
        ((2. * self.ramp(speed) * 1.1 + 20.) / 5.).ceil().mul_add(5., 0.).max(STRIP[0])
    }
}
/// The layer the coupon's outline is cut on, with the recipe itself. The
/// screens name it, like the coupon's other layers, in their own language.
pub const OUTLINE_LAYER: &str = "Coupon outline";

/// Which coupon to stage.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutCouponKind {
    /// Speed against energy per millimetre: the speed compensation curve.
    Rings,
    /// Duty against peak power at the recipe's speed: the burr-free cut.
    Base,
    /// Piercing: time against duty on thin plate, strategy against time on
    /// thick plate, height against duty for smooth piercing.
    Pierce,
    /// Residue cleaning height against power.
    Cleaning,
    /// Residue cleaning radius against spiral turns.
    CleaningSpiral,
    /// Manual focus (columns, set by hand between them) against cut
    /// height (rows), at the recipe's speed, duty and peak.
    Focus,
}

/// A cutting calibration request.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutCoupon {
    /// The cutting recipe to calibrate, as saved.
    pub recipe: Id,
    /// Which test.
    pub kind: CutCouponKind,
    /// Recipe values the test starts from instead of the saved ones, such
    /// as the focus a previous focus test found at its edge.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub changes: Option<std::collections::BTreeMap<String, String>>,
}

/// Test cuts per row and column of a coupon's grid.
pub const GRID: usize = 5;

/// What one test cut runs with, for its evaluation.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CutCellView {
    /// Its layer name, as the screen shows it.
    pub label: String,
    /// Cutting speed in mm/s.
    pub speed: f64,
    /// Speed in percent of the recipe's.
    pub speed_percent: f64,
    /// Duty cycle in percent.
    pub duty: f64,
    /// Duty in percent of the recipe's duty.
    pub duty_percent: f64,
    /// Peak power in percent, when the test varies it.
    pub peak: Option<f64>,
    /// Peak power in percent of the recipe's, when the test varies it.
    pub peak_percent: Option<f64>,
    /// The recipe values this cell runs with that differ from the recipe,
    /// for taking it over.
    pub changes: std::collections::BTreeMap<String, String>,
}

/// The coupon last staged, and the cuts skipped while it ran.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CutRunView {
    /// Which test.
    pub kind: CutCouponKind,
    /// The test's name, which says which variant ran.
    pub title: String,
    /// The recipe it calibrates.
    pub recipe: Id,
    /// The test cuts in cutting order: row by row of `GRID` (ring size or
    /// peak power), each row by column (energy set or duty).
    pub cells: Vec<CutCellView>,
    /// Cells skipped as not cut through while it ran, by index.
    pub skipped: Vec<usize>,
    /// The ring test laid out as strips, because rings large enough for
    /// the recipe's speed would not fit a remnant.
    pub strips: bool,
    /// The focus test's progress: it cuts one column at a time, the focus
    /// set by hand before each.
    pub focus: Option<FocusProgress>,
}

/// Where a focus test stands.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FocusProgress {
    /// The column the next start cuts, from 0; `values.len()` once all are cut.
    pub column: usize,
    /// The focus of each column, in millimetres, as set on the head.
    pub values: Vec<f64>,
}

/// The staged coupon with the draft generation it was staged as.
#[derive(Clone, Debug)]
pub struct CutRun {
    generation: u64,
    /// The pause a skip was made from: a second Fn+Start there resumes
    /// without condemning the next, untried cut as well.
    skipped_from: Option<crate::resume::Checkpoint>,
    /// What the operator evaluates.
    pub view: CutRunView,
}

impl CutRun {
    const fn new(generation: u64, view: CutRunView) -> Self {
        Self { generation, skipped_from: None, view }
    }
}

/// One test cut: its layer and the recipe it runs with.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Layer name, which says what the cell tests.
    pub layer: String,
    /// The recipe at this cell's values.
    pub recipe: Recipe,
    /// The contour, in coupon millimetres.
    pub curve: Vec<Curve>,
    /// Its values, for the evaluation.
    pub view: CutCellView,
}

/// The cells a cut that did not go through condemns as well: those with no
/// more power and no more energy per millimetre, which cannot go through
/// either. A faster ring of the same set runs at a higher duty, so it may
/// still cut and stays. Only the ring and base tests grade energy; on the
/// other tests a cut that did not go through condemns only itself.
#[must_use]
pub fn dominated(kind: CutCouponKind, cells: &[CutCellView], cell: usize) -> BTreeSet<usize> {
    let Some(failed) = cells.get(cell) else { return BTreeSet::new() };
    if !matches!(kind, CutCouponKind::Rings | CutCouponKind::Base) {
        return BTreeSet::from([cell]);
    }
    let peak = |c: &CutCellView| c.peak.unwrap_or(100.);
    let energy = |c: &CutCellView| c.duty * peak(c) / c.speed.max(f64::EPSILON);
    let weaker = |c: &CutCellView| {
        const SLACK: f64 = 1e-9;
        c.duty <= failed.duty + SLACK
            && peak(c) <= peak(failed) + SLACK
            && energy(c) <= energy(failed) * (1. + SLACK)
    };
    cells.iter().enumerate().filter(|&(i, c)| i == cell || weaker(c)).map(|(i, _)| i).collect()
}

/// A laid-out coupon, before it is staged.
#[derive(Clone, Debug)]
pub struct Coupon {
    /// Test cuts in cutting order.
    pub cells: Vec<Cell>,
    /// The outline that frees the coupon, cut last.
    pub outline: Vec<Curve>,
    /// Width and height in millimetres.
    pub size: [f64; 2],
    /// The seam gap each test cut leaves, in millimetres.
    pub gap: f64,
    /// Laid out as strips, even for the ring test.
    pub strips: bool,
}

fn number(recipe: &Recipe, key: &str) -> Result<f64> {
    recipe
        .attributes
        .get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or_else(|| Error::Request(format!("the recipe needs a positive {key}")))
}

/// The tag every test coupon's library part carries: the parts lists leave
/// such parts out, so the tests never show among the operator's parts.
pub const CALIBRATION_TAG: &str = "openlaser-kalibrierung";

/// Whether a library part is a test coupon: tagged, or one staged before
/// the tag, which only its file name, German then, tells apart.
#[must_use]
pub fn is_calibration_part(tags: &[String], file_name: &str) -> bool {
    const NAMES: [&str; 6] = [
        "Fokustest",
        "Ringtest",
        "Geschwindigkeitstest",
        "Grundrezept-Test",
        "Einstichtest",
        "Reinigungstest",
    ];
    tags.iter().any(|t| t == CALIBRATION_TAG)
        || file_name.strip_prefix("Kalibrierung ").is_some_and(|rest| {
            rest.to_ascii_lowercase().ends_with(".svg") && NAMES.iter().any(|n| rest.starts_with(n))
        })
}

/// The lowest duty the recipe's speed curve lets the cut fall to, in
/// percent: the curve's lowest output as a share of the recipe's duty. None
/// without a curve, or one that never lowers the duty.
#[must_use]
pub fn duty_floor(recipe: &Recipe) -> Option<f64> {
    let on = recipe.attributes.get("PowerAdjustWithSpeed").is_some_and(|v| v.trim() == "1");
    let nodes: Vec<f64> = recipe
        .attributes
        .get("PWMCurveNodes")?
        .split(',')
        .map(|v| v.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    if !on || nodes.len() < 4 || !nodes.len().is_multiple_of(2) {
        return None;
    }
    let lowest = nodes.iter().skip(1).step_by(2).copied().fold(f64::INFINITY, f64::min);
    let duty = number(recipe, duty_key(recipe.laser)).ok()?;
    (lowest > 0. && lowest < 100.).then(|| duty * lowest / 100.)
}

/// The energy factors of one ring size's five sets, strongest first. With
/// a minimum duty the five duties spread from the stronger of ×1.3 and a
/// quarter above the minimum down to the weaker of ×0.5 and the minimum
/// itself, so no ring runs under the duty the recipe never falls below.
#[must_use]
pub fn ring_energies(fraction: f64, duty: f64, floor: Option<f64>) -> [f64; GRID] {
    let Some(floor) = floor.filter(|f| *f > 0.) else { return RING_ENERGIES };
    let at = |energy: f64| fraction * energy * duty;
    let low = at(RING_ENERGIES[GRID - 1]).max(floor);
    let high = at(RING_ENERGIES[0]).max(floor * 1.25).min(100.).max(low);
    let step = (high - low) / (GRID - 1) as f64;
    // Rounded up to hundredths, so rounding never takes a ring under it.
    std::array::from_fn(|k| ((high - step * k as f64) / (fraction * duty) * 100.).ceil() / 100.)
}

/// The recipe's duty key: CO2 recipes keep their duty apart.
const fn duty_key(laser: LaserMode) -> &'static str {
    match laser {
        LaserMode::Co2 => "CutDuty",
        LaserMode::Fiber => "CutPower",
    }
}

/// A whole percentage the recipe can store, 1 to 100.
fn percent(value: f64) -> f64 {
    value.round().clamp(1., 100.)
}

/// `factors` on `base`, shifted down together where the largest would go
/// past 100 %: a recipe already at full duty still gets five different
/// steps, from 100 % down, rather than three equal ones at 100 %.
fn below_full(factors: [f64; 5], base: f64) -> [f64; 5] {
    let top = factors.iter().copied().fold(0., f64::max) * base;
    if base <= 0. || top <= 100. {
        return factors;
    }
    let shift = (top - 100.) / base;
    factors.map(|f| ((f - shift) * 1000.).round() / 1000.)
}

/// `recipe` with only its own speed, duty and peak, nothing that changes
/// them along a cut: no speed curves, slow start or slow edges.
fn cell_recipe(recipe: &Recipe, speed: f64, duty: f64, peak: Option<f64>) -> Recipe {
    let mut copy = recipe.clone();
    let mut set = |key: &str, value: String| {
        copy.attributes.insert(key.into(), value);
    };
    set("CutSpeed", format!("{speed}"));
    set(duty_key(recipe.laser), format!("{}", percent(duty)));
    if let Some(peak) = peak {
        set("CutPeakCurrent", format!("{}", percent(peak)));
    }
    for key in
        ["PowerAdjustWithSpeed", "FreqAdjustWithSpeed", "SlowStart", "UD_UpEnable", "UD_DownEnable"]
    {
        set(key, "0".into());
    }
    copy
}

/// The seam gap that holds a test cut: longer in thick material, where the
/// cut part is heavier.
fn gap_for(thickness: f64) -> f64 {
    if thickness <= 3. {
        0.5
    } else if thickness < 10. {
        1.
    } else {
        1.5
    }
}

/// A rounded rectangle from the origin, `radius` at the corners, with the
/// top-left corner cut off at 45° so the coupon shows which way it lies.
fn outline(size: [f64; 2], radius: f64, notch: f64) -> Vec<Curve> {
    let [w, h] = size;
    let p = Point::new;
    let arc = |cx: f64, cy: f64, start: f64| Curve::Arc {
        center: p(cx, cy),
        radius,
        start_angle: start,
        sweep: TAU / 4.,
    };
    vec![
        Curve::Line { start: p(radius, 0.), end: p(w - radius, 0.) },
        arc(w - radius, radius, -TAU / 4.),
        Curve::Line { start: p(w, radius), end: p(w, h - radius) },
        arc(w - radius, h - radius, 0.),
        Curve::Line { start: p(w - radius, h), end: p(notch, h) },
        Curve::Line { start: p(notch, h), end: p(0., h - notch) },
        Curve::Line { start: p(0., h - notch), end: p(0., radius) },
        arc(radius, radius, TAU / 2.),
    ]
}

/// The ring coupon for `recipe`: sets left to right by falling energy,
/// rings inside out by rising speed, cut ring size by ring size across all
/// sets so each set cools before its next ring.
pub fn rings(recipe: &Recipe, motion: &Kinematics) -> Result<Coupon> {
    let speed = number(recipe, "CutSpeed")?;
    let duty = number(recipe, duty_key(recipe.laser))?;
    // The fastest ring decides: when its speed needs a larger circle than
    // fits a remnant, the test is cut as straight strips instead.
    if motion.radius_for(speed) > RING_MAX_RADIUS {
        return speed_strips(recipe, motion);
    }
    let thickness = recipe.thickness_mm.max(0.5);
    let spacing = thickness.max(4.);
    // Each ring at least as large as its speed needs on this machine, and
    // the rings nested from the slowest inside out.
    let mut radii: Vec<f64> = Vec::with_capacity(RING_SPEEDS.len());
    for &fraction in &RING_SPEEDS {
        let inside = radii.last().map_or(thickness.max(3.), |r| r + spacing);
        radii.push(inside.max(motion.radius_for(speed * fraction)));
    }
    let outer = radii[radii.len() - 1];
    let margin = thickness.max(6.) + 2.;
    let pitch = 2. * outer + spacing;
    let size = [
        2. * margin + pitch * (RING_ENERGIES.len() - 1) as f64 + 2. * outer,
        2. * margin + 2. * outer,
    ];
    let mut cells = Vec::new();
    let floor = duty_floor(recipe);
    for (k, (&radius, &fraction)) in radii.iter().zip(&RING_SPEEDS).enumerate() {
        for (set, energy) in ring_energies(fraction, duty, floor).into_iter().enumerate() {
            let center = Point::new(margin + outer + pitch * set as f64, margin + outer);
            // Starts spread round the set, so the pierces do not line up.
            let start_angle = (215. + 40. * k as f64).to_radians();
            let (view, cell_recipe) = speed_cell(recipe, speed, duty, fraction, energy);
            let label = format!("R{} S{} {}", k + 1, set + 1, view.label);
            cells.push(Cell {
                view: CutCellView { label: label.clone(), ..view },
                layer: label,
                recipe: cell_recipe,
                curve: vec![Curve::Arc { center, radius, start_angle, sweep: TAU }],
            });
        }
    }
    Ok(Coupon {
        cells,
        outline: outline(size, 3., margin * 0.6),
        size,
        gap: gap_for(thickness),
        strips: false,
    })
}

/// One cut of the speed test: `fraction` of the recipe's speed with
/// `energy` times its energy per millimetre.
fn speed_cell(
    recipe: &Recipe,
    speed: f64,
    duty: f64,
    fraction: f64,
    energy: f64,
) -> (CutCellView, Recipe) {
    let cell_speed = speed * fraction;
    let cell_duty = (duty * fraction * energy).min(100.);
    let view = CutCellView {
        label: format!(
            "×{energy}: v {} % · Duty {} %",
            (fraction * 100.).round(),
            percent(cell_duty)
        ),
        speed: cell_speed,
        speed_percent: fraction * 100.,
        duty: percent(cell_duty),
        duty_percent: percent(cell_duty) / duty * 100.,
        peak: None,
        peak_percent: None,
        changes: std::collections::BTreeMap::new(),
    };
    (view, cell_recipe(recipe, cell_speed, cell_duty, None))
}

/// The ring test as strips, for a recipe too fast for rings on a remnant:
/// rows of speed from the slowest at the bottom, columns of energy, in the
/// rings' order, each strip long enough for the fastest speed.
fn speed_strips(recipe: &Recipe, motion: &Kinematics) -> Result<Coupon> {
    let speed = number(recipe, "CutSpeed")?;
    let duty = number(recipe, duty_key(recipe.laser))?;
    let floor = duty_floor(recipe);
    Ok(strip_grid(recipe.thickness_mm, motion.strip_length(speed), |row, column, curve| {
        let energy = ring_energies(RING_SPEEDS[row], duty, floor)[column];
        let (view, cell_recipe) = speed_cell(recipe, speed, duty, RING_SPEEDS[row], energy);
        let label = format!("V{} S{} {}", row + 1, column + 1, view.label);
        Cell {
            view: CutCellView { label: label.clone(), ..view },
            layer: label,
            recipe: cell_recipe,
            curve,
        }
    }))
}

/// Strips of `length` in a grid of [`GRID`] by [`GRID`], row by row from
/// the bottom, each row left to right; `cell` gives each its cut.
fn strip_grid(
    thickness: f64,
    length: f64,
    mut cell: impl FnMut(usize, usize, Vec<Curve>) -> Cell,
) -> Coupon {
    let thickness = thickness.max(0.5);
    let spacing = thickness.max(4.);
    let margin = thickness.max(6.) + 2.;
    let n = GRID as f64;
    let size = [
        2. * margin + n * length + (n - 1.) * spacing,
        2. * margin + n * STRIP[1] + (n - 1.) * spacing,
    ];
    let mut cells = Vec::new();
    for row in 0..GRID {
        for column in 0..GRID {
            let x = margin + column as f64 * (length + spacing);
            let y = margin + row as f64 * (STRIP[1] + spacing);
            cells.push(cell(row, column, strip_curve(x, y, length)));
        }
    }
    Coupon {
        cells,
        outline: outline(size, 3., margin * 0.6),
        size,
        gap: gap_for(thickness),
        strips: true,
    }
}

/// The base coupon for `recipe`: strips at the recipe's speed, duty falling
/// left to right and peak power falling bottom to top, cut from the most
/// energy to the least.
pub fn base(recipe: &Recipe, motion: &Kinematics) -> Result<Coupon> {
    if recipe.laser == LaserMode::Co2 {
        return Err(Error::Request(
            "the base recipe test varies the fiber laser's peak power; CO2 recipes use the ring test"
                .into(),
        ));
    }
    let speed = number(recipe, "CutSpeed")?;
    let duty = number(recipe, "CutPower")?;
    let peak = number(recipe, "CutPeakCurrent")?;
    let duties = below_full(BASE_FACTORS, duty);
    let peaks = below_full(BASE_FACTORS, peak);
    Ok(strip_grid(recipe.thickness_mm, motion.strip_length(speed), |row, column, curve| {
        let cell_duty = percent(duty * duties[column]);
        let cell_peak = percent(peak * peaks[row]);
        let label = format!(
            "{}{}: Duty {} % · Peak {} %",
            char::from(b'A' + u8::try_from(row).unwrap_or(0)),
            column + 1,
            cell_duty,
            cell_peak
        );
        Cell {
            view: CutCellView {
                label: label.clone(),
                speed,
                speed_percent: 100.,
                duty: cell_duty,
                duty_percent: cell_duty / duty * 100.,
                peak: Some(cell_peak),
                peak_percent: Some(cell_peak / peak * 100.),
                changes: [
                    ("CutPower".to_owned(), format!("{cell_duty}")),
                    ("CutPeakCurrent".to_owned(), format!("{cell_peak}")),
                ]
                .into(),
            },
            layer: label,
            recipe: cell_recipe(recipe, speed, cell_duty, Some(cell_peak)),
            curve,
        }
    }))
}

/// Focus test steps around the recipe's focus, in steps of `focus_step`.
pub const FOCUS_STEPS: [f64; 5] = [-2., -1., 0., 1., 2.];
/// The lowest cut height the focus test tries, unless the recipe's is lower.
pub const FOCUS_MIN_HEIGHT: f64 = 0.3;

/// Focus test cut heights, row A first: five distinct steps of a fifth of
/// the recipe's height (at least 0.1 mm) around it, shifted up together
/// where the lowest would fall under [`FOCUS_MIN_HEIGHT`].
#[must_use]
pub fn focus_heights(height: f64) -> Vec<f64> {
    let tenths = |v: f64| (v * 10.).round() / 10.;
    let step = tenths(height * 0.2).max(0.1);
    let first = tenths(height - 2. * step).max(FOCUS_MIN_HEIGHT.min(tenths(height)));
    FOCUS_STEPS.iter().map(|k| tenths(first + (k + 2.) * step)).collect()
}

/// The manual focus the head can be set to, in millimetres.
pub const FOCUS_RANGE: [f64; 2] = [-5., 10.];

/// How far apart the focus test's columns are: wider in thick plate, where
/// the beam's waist is longer, in half millimetres.
fn focus_step(thickness: f64) -> f64 {
    ((thickness / 3.).clamp(0.5, 2.) * 2.).round() / 2.
}

/// A focus or height as the screen shows it: "-1", "0.5".
fn mm(value: f64) -> String {
    let v = (value * 100.).round() / 100.;
    format!("{}", if v == 0. { 0. } else { v })
}

/// The focus test for `recipe`: strips as in the base test, focus across
/// (columns, set by hand) and cut height up (rows, set by the program),
/// at the recipe's speed, duty and peak. Cut column by column.
pub fn focus(recipe: &Recipe, motion: &Kinematics) -> Result<(Coupon, Vec<f64>)> {
    if recipe.laser == LaserMode::Co2 {
        return Err(Error::Request(
            "the focus test varies the cut height, which the CO2 head does not follow".into(),
        ));
    }
    let speed = number(recipe, "CutSpeed")?;
    let duty = number(recipe, duty_key(recipe.laser))?;
    let peak = attribute(recipe, "CutPeakCurrent").filter(|p| *p > 0.);
    let height = number(recipe, "CutHeight")?;
    let center = recipe
        .attributes
        .get(crate::recipes::setup::FOCUS)
        .and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.);
    let step = focus_step(recipe.thickness_mm.max(0.5));
    // Kept inside what the head can be set to, shifted together.
    let [low, high] = FOCUS_RANGE;
    let center = center.clamp(low + 2. * step, high - 2. * step);
    let values: Vec<f64> = FOCUS_STEPS.iter().map(|k| center + k * step).collect();
    let heights = focus_heights(height);
    let coupon =
        strip_grid(recipe.thickness_mm, motion.strip_length(speed), |row, column, curve| {
            let (cut_height, focus) = (heights[row], values[column]);
            let label = format!(
                "{}{}: Height {} mm · Focus {} mm",
                char::from(b'A' + u8::try_from(row).unwrap_or(0)),
                column + 1,
                mm(cut_height),
                mm(focus)
            );
            let changes: Changes = [
                ("CutHeight".to_owned(), format!("{cut_height}")),
                (
                    crate::recipes::setup::FOCUS.to_owned(),
                    format!("{}", (focus * 100.).round() / 100.),
                ),
            ]
            .into();
            let mut cell_recipe = cell_recipe(recipe, speed, duty, peak);
            cell_recipe.attributes.extend(changes.clone());
            Cell {
                view: CutCellView {
                    label: label.clone(),
                    speed,
                    speed_percent: 100.,
                    duty: percent(duty),
                    duty_percent: 100.,
                    peak: peak.map(percent),
                    peak_percent: peak.map(|_| 100.),
                    changes,
                },
                layer: label,
                recipe: cell_recipe,
                curve,
            }
        });
    Ok((coupon, values))
}

/// One test strip of `length` with its lower left corner at `x`, `y`,
/// cut from that corner: both long sides speed up from a corner, run at
/// speed and slow down for the next, and the seam gap sits at a corner,
/// off the edges that are judged.
fn strip_curve(x: f64, y: f64, length: f64) -> Vec<Curve> {
    let (right, top) = (x + length, y + STRIP[1]);
    let line = |a: [f64; 2], b: [f64; 2]| Curve::Line {
        start: Point::new(a[0], a[1]),
        end: Point::new(b[0], b[1]),
    };
    vec![
        line([x, y], [right, y]),
        line([right, y], [right, top]),
        line([right, top], [x, top]),
        line([x, top], [x, y]),
    ]
}

/// The coupon of `kind` for `recipe`, its name, and the focus test's
/// column focus values.
fn coupon_for(
    recipe: &Recipe,
    kind: CutCouponKind,
    laser_watts: Option<f64>,
    motion: &Kinematics,
) -> Result<(Coupon, &'static str, Option<Vec<f64>>)> {
    Ok(match kind {
        CutCouponKind::Focus => {
            let (coupon, values) = focus(recipe, motion)?;
            (coupon, "Focus test", Some(values))
        }
        CutCouponKind::Rings => {
            let coupon = rings(recipe, motion)?;
            let name = if coupon.strips { "Speed test (strips)" } else { "Ring test" };
            (coupon, name, None)
        }
        CutCouponKind::Base => (base(recipe, motion)?, "Base test", None),
        CutCouponKind::Pierce => {
            let (coupon, name) = pierces(recipe, laser_watts)?;
            (coupon, name, None)
        }
        CutCouponKind::Cleaning | CutCouponKind::CleaningSpiral => {
            let (coupon, name) = cleaning(recipe, kind == CutCouponKind::CleaningSpiral)?;
            (coupon, name, None)
        }
    })
}

/// The layers a focus test leaves out while it cuts `column`: every other
/// column, and the outline until the last.
fn focus_skips(cells: &[CutCellView], column: usize) -> Vec<String> {
    let mut skip: Vec<String> = cells
        .iter()
        .enumerate()
        .filter(|(i, _)| i % GRID != column)
        .map(|(_, c)| c.label.clone())
        .collect();
    if column + 1 < GRID {
        skip.push(OUTLINE_LAYER.into());
    }
    skip
}

type Changes = std::collections::BTreeMap<String, String>;

fn attribute(recipe: &Recipe, key: &str) -> Option<f64> {
    recipe.attributes.get(key).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
}

fn smooth(recipe: &Recipe) -> bool {
    recipe.attributes.get("EnableSmoothPierce").is_some_and(|v| v.trim() == "1")
}

/// The recipe's pierce stage indices; none without staged piercing.
fn stages_of(recipe: &Recipe) -> Vec<u8> {
    let kind = attribute(recipe, "ManuType").map_or(0., f64::round);
    openlaser_xml::recipe::MACHINING_KINDS
        .iter()
        .find(|(k, _)| (f64::from(*k) - kind).abs() < 0.5)
        .map_or(Vec::new(), |(_, n)| (0..*n).collect())
}

/// The machining type with `count` pierce stages.
fn kind_for(count: usize) -> Option<u8> {
    openlaser_xml::recipe::MACHINING_KINDS
        .iter()
        .find(|(k, n)| usize::from(*n) == count && *k >= 2)
        .map(|(k, _)| *k)
}

/// The per-stage attribute names, without their stage number.
const STAGE_KEYS: [&str; 15] = [
    "DrillHeight",
    "DrillPower",
    "DrillFreq",
    "DrillPeakCurrent",
    "DrillGasType",
    "DrillGasPressure",
    "BeforeLaserOffDelay",
    "AfterLaserOffDelay",
    "EnableGradualDrill",
    "DrillDelay",
    "GradualTime",
    "FocusGradualTime",
    "DrillFocusPos",
    "EnableFocusGradual",
    "FocusGradualEndPos",
];

/// Sets every duration alias the recipe has for `stage` to `ms`.
fn set_duration(recipe: &Recipe, changes: &mut Changes, stage: u8, ms: f64) {
    let value = format!("{}", ms.round().clamp(0., 600_000.));
    let mut any = false;
    for alias in openlaser_xml::recipe::DURATION_ALIASES {
        let key = format!("{alias}{stage}");
        if recipe.attributes.contains_key(&key) {
            changes.insert(key, value.clone());
            any = true;
        }
    }
    if !any {
        changes.insert(format!("GradualTime{stage}"), value);
    }
}

fn duration_of(recipe: &Recipe, stage: u8) -> f64 {
    openlaser_xml::recipe::DURATION_ALIASES
        .iter()
        .find_map(|alias| attribute(recipe, &format!("{alias}{stage}")))
        .unwrap_or(0.)
}

/// The edits that scale every pierce stage's laser-on time by `time` and
/// its duty by `duty`: the stage's dwell before laser off and its duration
/// (every alias the recipe has, kept equal), and its power.
fn pierce_changes(recipe: &Recipe, time: f64, duty: f64) -> Changes {
    let mut changes = Changes::new();
    for stage in stages_of(recipe) {
        if let Some(power) = attribute(recipe, &format!("DrillPower{stage}")) {
            changes.insert(format!("DrillPower{stage}"), format!("{}", percent(power * duty)));
        }
        if let Some(before) = attribute(recipe, &format!("BeforeLaserOffDelay{stage}")) {
            changes.insert(
                format!("BeforeLaserOffDelay{stage}"),
                format!("{}", (before * time).round().clamp(0., 600_000.)),
            );
        }
        set_duration(recipe, &mut changes, stage, duration_of(recipe, stage) * time);
    }
    changes
}

/// `recipe` with `changes` applied.
fn with(recipe: &Recipe, changes: &Changes) -> Recipe {
    let mut copy = recipe.clone();
    copy.attributes.extend(changes.clone());
    copy
}

/// A thick-plate pierce strategy, from the most energy to the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// The recipe's stages under an extra preheating stage: 5 mm higher,
    /// 30 % duty, a low frequency, as long as the first stage.
    Preheat,
    /// The recipe as it is.
    Recipe,
    /// Every stage glides down to the next height while it pierces; a recipe
    /// that glides already is tried at fixed heights instead.
    Gliding,
    /// Stage heights at 70 %, times at 80 %.
    Lower,
    /// One gliding stage at the lowest stage's height, 70 % of its time.
    Single,
}

/// The strategies, in cutting order.
pub const STRATEGIES: [Strategy; 5] =
    [Strategy::Preheat, Strategy::Recipe, Strategy::Gliding, Strategy::Lower, Strategy::Single];
/// Thick-plate time factors, columns, from the most energy to the least.
pub const STRATEGY_TIMES: [f64; 5] = [1.4, 1.2, 1., 0.85, 0.7];

impl Strategy {
    fn name(self, recipe: &Recipe) -> &'static str {
        match self {
            Self::Gliding if glides(recipe) => "Fixed height",
            Self::Preheat => "Preheat + recipe",
            Self::Recipe => "Recipe",
            Self::Gliding => "Gliding",
            Self::Lower => "Lower, shorter",
            Self::Single => "1 stage",
        }
    }

    /// The edits that turn `recipe`'s staged pierce into this strategy.
    fn changes(self, recipe: &Recipe) -> Changes {
        let stages = stages_of(recipe);
        let mut changes = Changes::new();
        let Some(&top) = stages.last() else { return changes };
        let glide = |changes: &mut Changes, stage: u8| {
            changes.insert(format!("EnableGradualDrill{stage}"), "1".into());
            set_duration(recipe, changes, stage, duration_of(recipe, stage).max(300.));
        };
        match self {
            Self::Recipe => {}
            Self::Preheat => {
                let Some(kind) = kind_for(stages.len() + 1) else {
                    // Five stages already: the longest pierce stands in.
                    return pierce_changes(recipe, 1.3, 1.);
                };
                let new = top + 1;
                for key in STAGE_KEYS {
                    if let Some(v) = recipe.attributes.get(&format!("{key}{top}")) {
                        changes.insert(format!("{key}{new}"), v.clone());
                    }
                }
                let height = attribute(recipe, &format!("DrillHeight{top}")).unwrap_or(5.);
                let frequency = attribute(recipe, &format!("DrillFreq{top}")).unwrap_or(500.);
                changes.insert("ManuType".into(), kind.to_string());
                changes.insert(format!("DrillHeight{new}"), format!("{}", height + 5.));
                changes.insert(format!("DrillPower{new}"), "30".into());
                changes.insert(format!("DrillFreq{new}"), format!("{}", frequency.min(500.)));
                changes.insert(format!("EnableGradualDrill{new}"), "0".into());
                changes.insert(format!("BoltDrill_Enable_{}", new + 1), "0".into());
            }
            Self::Gliding => {
                let fixed = glides(recipe);
                for &stage in &stages {
                    if fixed {
                        changes.insert(format!("EnableGradualDrill{stage}"), "0".into());
                    } else {
                        glide(&mut changes, stage);
                    }
                }
            }
            Self::Lower => {
                for &stage in &stages {
                    if let Some(h) = attribute(recipe, &format!("DrillHeight{stage}")) {
                        changes.insert(
                            format!("DrillHeight{stage}"),
                            format!("{:.1}", (h * 0.7).max(1.)),
                        );
                    }
                }
                changes.extend(pierce_changes(recipe, 0.8, 1.));
            }
            Self::Single => {
                changes.insert("ManuType".into(), kind_for(1).unwrap_or(2).to_string());
                glide(&mut changes, 0);
                let scaled = duration_of(recipe, 0).max(300.) * 0.7;
                set_duration(recipe, &mut changes, 0, scaled);
            }
        }
        changes
    }
}

/// Whether every pierce stage of `recipe` glides already.
fn glides(recipe: &Recipe) -> bool {
    stages_of(recipe).iter().all(|stage| {
        recipe.attributes.get(&format!("EnableGradualDrill{stage}")).is_some_and(|on| on == "1")
    })
}

/// How thick a plate this laser can still cut in this material, roughly:
/// millimetres per kilowatt by material, from the recipe's name.
fn reach_mm(recipe: &Recipe, laser_watts: f64) -> f64 {
    let name = recipe.name.to_lowercase();
    let per_kw = if name.contains("alu") {
        3.5
    } else if name.contains("brass") || name.contains("messing") {
        2.5
    } else if name.contains("copper") || name.contains("kupfer") {
        2.
    } else if ["stainless", "edelstahl", "inox", "v2a", "v4a"].iter().any(|m| name.contains(m)) {
        5.
    } else if name.contains("galvan") || name.contains("verzink") {
        4.
    } else if ["carbon", "baustahl", "mild", "s235", "s355", "steel", "stahl"]
        .iter()
        .any(|m| name.contains(m))
    {
        10.
    } else {
        5.
    };
    per_kw * laser_watts / 1000.
}

/// Whether `recipe` is thick for this laser: at least 60 % of what it can
/// cut in that material. Without a known laser power, from 6 mm.
#[must_use]
pub fn thick(recipe: &Recipe, laser_watts: Option<f64>) -> bool {
    match laser_watts.filter(|w| *w > 0.) {
        Some(watts) if recipe.laser == LaserMode::Fiber => {
            recipe.thickness_mm >= 0.6 * reach_mm(recipe, watts)
        }
        _ => recipe.thickness_mm >= 6.,
    }
}

/// A grid of pierce cells: a pierce and a short cut each, `rows` bottom to
/// top and `columns` left to right, each cell's edits from `cell`.
fn pierce_grid(
    recipe: &Recipe,
    rows: &[String],
    columns: &[String],
    cell: impl Fn(usize, usize) -> Changes,
) -> Result<Coupon> {
    let speed = number(recipe, "CutSpeed")?;
    let thickness = recipe.thickness_mm.max(0.5);
    // Spatter and heat spread with the thickness.
    let pitch = [PIERCE_CUT + thickness.max(4.) + 2., (3. * thickness).max(10.)];
    let margin = thickness.max(6.) + 2.;
    let size = [
        2. * margin + (columns.len() as f64 - 1.) * pitch[0] + PIERCE_CUT,
        2. * margin + (rows.len() as f64 - 1.) * pitch[1],
    ];
    let mut cells = Vec::new();
    for (row, row_name) in rows.iter().enumerate() {
        for (column, column_name) in columns.iter().enumerate() {
            let changes = cell(row, column);
            let cell_recipe = with(recipe, &changes);
            let first = stages_of(&cell_recipe).last().copied().unwrap_or(0);
            let duty = attribute(&cell_recipe, &format!("DrillPower{first}")).unwrap_or(0.);
            let (x, y) = (margin + column as f64 * pitch[0], margin + row as f64 * pitch[1]);
            let label = format!(
                "{}{}: {row_name} · {column_name}",
                char::from(b'A' + u8::try_from(row).unwrap_or(0)),
                column + 1,
            );
            cells.push(Cell {
                view: CutCellView {
                    label: label.clone(),
                    speed,
                    speed_percent: 100.,
                    duty,
                    duty_percent: 100.,
                    peak: None,
                    peak_percent: None,
                    changes,
                },
                layer: label,
                recipe: cell_recipe,
                curve: vec![Curve::Line {
                    start: Point::new(x, y),
                    end: Point::new(x + PIERCE_CUT, y),
                }],
            });
        }
    }
    Ok(Coupon {
        cells,
        outline: outline(size, 3., margin * 0.6),
        size,
        gap: gap_for(thickness),
        strips: false,
    })
}

fn factor(prefix: &str, f: f64) -> String {
    format!("{prefix} ×{}", (f * 100.).round() / 100.)
}

/// The highest pierce duty among `recipe`'s stages.
fn top_pierce_duty(recipe: &Recipe) -> f64 {
    stages_of(recipe)
        .into_iter()
        .filter_map(|stage| attribute(recipe, &format!("DrillPower{stage}")))
        .fold(0., f64::max)
}

/// The pierce coupon for `recipe`. Thin plate: pierce time against pierce
/// duty. Thick plate: strategy against time. Smooth piercing: height
/// against duty. Cut from the most energy to the least; gas and
/// frequencies stay the recipe's.
pub fn pierces(recipe: &Recipe, laser_watts: Option<f64>) -> Result<(Coupon, &'static str)> {
    if smooth(recipe) {
        let height = attribute(recipe, "SmoothPierceDrillHeight").unwrap_or(5.);
        let power = attribute(recipe, "SmoothPierceDrillPower").unwrap_or(50.);
        let heights = [0.6, 0.8, 1., 1.2, 1.4];
        let duties = below_full(PIERCE_DUTIES, power);
        let rows: Vec<String> = heights.iter().map(|f| factor("Height", *f)).collect();
        let columns: Vec<String> = duties.iter().map(|f| factor("Duty", *f)).collect();
        let coupon = pierce_grid(recipe, &rows, &columns, |row, column| {
            [
                ("SmoothPierceDrillHeight".to_owned(), format!("{:.1}", height * heights[row])),
                (
                    "SmoothPierceDrillPower".to_owned(),
                    format!("{}", percent(power * duties[column])),
                ),
            ]
            .into()
        })?;
        return Ok((coupon, "Pierce test, smooth"));
    }
    if stages_of(recipe).is_empty() {
        return Err(Error::Request("the recipe does not pierce".into()));
    }
    if thick(recipe, laser_watts) {
        let rows: Vec<String> = STRATEGIES.iter().map(|s| s.name(recipe).to_owned()).collect();
        let columns: Vec<String> = STRATEGY_TIMES.iter().map(|f| factor("Time", *f)).collect();
        let coupon = pierce_grid(recipe, &rows, &columns, |row, column| {
            let mut changes = STRATEGIES[row].changes(recipe);
            let shaped = with(recipe, &changes);
            changes.extend(pierce_changes(&shaped, STRATEGY_TIMES[column], 1.));
            changes
        })?;
        return Ok((coupon, "Pierce test, thick plate"));
    }
    let duties = below_full(PIERCE_DUTIES, top_pierce_duty(recipe));
    let rows: Vec<String> = PIERCE_TIMES.iter().map(|f| factor("Time", *f)).collect();
    let columns: Vec<String> = duties.iter().map(|f| factor("Duty", *f)).collect();
    let coupon = pierce_grid(recipe, &rows, &columns, |row, column| {
        pierce_changes(recipe, PIERCE_TIMES[row], duties[column])
    })?;
    Ok((coupon, "Pierce test"))
}

/// Residue cleaning factors: height (rows) and power (columns) of the
/// first cleaning test, radius (rows) of the second.
pub const CLEAN_HEIGHTS: [f64; 5] = [0.6, 0.8, 1., 1.3, 1.6];
/// See [`CLEAN_HEIGHTS`].
pub const CLEAN_POWERS: [f64; 5] = [1.4, 1.2, 1., 0.8, 0.6];
/// See [`CLEAN_HEIGHTS`].
pub const CLEAN_RADII: [f64; 5] = [1.5, 1.25, 1., 0.75, 0.5];

/// The residue cleaning coupons for `recipe`, with cleaning switched on:
/// height against power, or radius against spiral turns, the last column
/// without cleaning for comparison.
pub fn cleaning(recipe: &Recipe, spiral: bool) -> Result<(Coupon, &'static str)> {
    if smooth(recipe) || stages_of(recipe).is_empty() {
        return Err(Error::Request("residue cleaning follows staged piercing only".into()));
    }
    let read =
        |key: &str, default: f64| attribute(recipe, key).filter(|v| *v > 0.).unwrap_or(default);
    let on = |changes: &mut Changes| {
        changes.insert("CleanResidue_Enable".into(), "1".into());
    };
    if spiral {
        let radius = read("CleanResidue_WorkR", 2.);
        let turns = read("CleanResidue_SpiralTimes", 2.).round();
        let counts = [turns + 2., turns + 1., turns, (turns - 1.).max(1.), 0.];
        let rows: Vec<String> = CLEAN_RADII.iter().map(|f| factor("Radius", *f)).collect();
        let columns: Vec<String> = counts
            .iter()
            .map(|c| match *c {
                0. => "no cleaning".to_owned(),
                1. => "1 spiral".to_owned(),
                c => format!("{c} spirals"),
            })
            .collect();
        let coupon = pierce_grid(recipe, &rows, &columns, |row, column| {
            let mut changes = Changes::new();
            if counts[column] == 0. {
                changes.insert("CleanResidue_Enable".into(), "0".into());
            } else {
                on(&mut changes);
                changes.insert("CleanResidue_SpiralTimes".into(), format!("{}", counts[column]));
                let radius = format!("{:.2}", radius * CLEAN_RADII[row]);
                changes.insert("CleanResidue_WorkR".into(), radius);
            }
            changes
        })?;
        return Ok((coupon, "Cleaning test, radius and spirals"));
    }
    let height = read("CleanResidue_WorkH", 10.);
    let power = read("CleanResidue_Power", 10.);
    let powers = below_full(CLEAN_POWERS, power);
    let rows: Vec<String> = CLEAN_HEIGHTS.iter().map(|f| factor("Height", *f)).collect();
    let columns: Vec<String> = powers.iter().map(|f| factor("Power", *f)).collect();
    let coupon = pierce_grid(recipe, &rows, &columns, |row, column| {
        let mut changes = Changes::new();
        on(&mut changes);
        changes.insert("CleanResidue_WorkH".into(), format!("{:.1}", height * CLEAN_HEIGHTS[row]));
        changes.insert("CleanResidue_Power".into(), format!("{}", percent(power * powers[column])));
        changes
    })?;
    Ok((coupon, "Cleaning test, height and power"))
}

fn lead(shape: LeadShape, length: f64, radius: f64, angle: f64) -> Lead {
    Lead { shape, length: Millimeters(length), radius: Millimeters(radius), angle: Degrees(angle) }
}

/// A test cut's machining: an arc lead from outside, so the head runs into
/// the cut without stopping, and a seam gap that keeps the part in place.
fn cell_machining(gap: f64) -> Machining {
    Machining {
        leads: Some(Leads {
            entry: Some(lead(LeadShape::LineArc, 1., 1., 90.)),
            exit: None,
            side: Side::Outside,
            closed_only: true,
            clearance: None,
            overrides: Vec::new(),
        }),
        seam: Seam::Gap(Millimeters(gap)),
        ..Machining::default()
    }
}

fn outline_machining() -> Machining {
    Machining {
        leads: Some(Leads {
            entry: Some(lead(LeadShape::Line, 3., 0., 90.)),
            exit: None,
            side: Side::Outside,
            closed_only: true,
            clearance: None,
            overrides: Vec::new(),
        }),
        seam: Seam::Seal,
        ..Machining::default()
    }
}

fn svg(coupon: &Coupon) -> Result<String> {
    let [w, h] = coupon.size;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">"
    );
    let problem = |e: std::fmt::Error| Error::Request(e.to_string());
    for curve in coupon.cells.iter().flat_map(|c| &c.curve).chain(&coupon.outline) {
        match *curve {
            Curve::Line { start, end } => write!(
                svg,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\"/>",
                start.x,
                h - start.y,
                end.x,
                h - end.y
            )
            .map_err(problem)?,
            Curve::Arc { center, radius, sweep, .. } if (sweep.abs() - TAU).abs() < 1e-9 => write!(
                svg,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{radius}\" fill=\"none\" stroke=\"black\"/>",
                center.x,
                h - center.y
            )
            .map_err(problem)?,
            Curve::Arc { .. } => {}
        }
    }
    svg.push_str("</svg>");
    Ok(svg)
}

/// The attribute a calibrated recipe carries: the day its calibration
/// run finished.
pub const CALIBRATED: &str = "OpenLaserCalibrated";

/// A calibration run: a recipe taken through the chosen tests in turn. The
/// first result taken over makes a calibrated copy, each later one goes into
/// it before the next test is staged; the original stays as it is.
#[derive(Clone, Debug)]
pub struct CalibrationRun {
    source: Id,
    copy: Option<Id>,
    steps: Vec<CutCouponKind>,
    step: usize,
}

impl CalibrationRun {
    /// The recipe the tests cut with: the copy once there is one.
    fn working(&self) -> &Id {
        self.copy.as_ref().unwrap_or(&self.source)
    }
}

/// A calibration run as the screen shows it.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CalibrationRunView {
    /// The recipe the run started from.
    pub source: Id,
    /// The calibrated copy, once a test's result was taken over.
    pub copy: Option<Id>,
    /// The recipe the tests cut with: the copy once there is one, else
    /// the source.
    pub working: Id,
    /// The tests in order.
    pub steps: Vec<CutCouponKind>,
    /// The test staged now.
    pub step: usize,
}

/// Request bodies of the calibration run.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationStart {
    /// The recipe to start from, as saved.
    pub recipe: Id,
    /// The tests to run, in any order; every test the recipe allows when
    /// left out.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub steps: Option<Vec<CutCouponKind>>,
}

/// The values the evaluation of the current test found; empty to skip it.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationStep {
    /// Recipe attributes to take over.
    pub changes: std::collections::BTreeMap<String, String>,
}

/// The tests a run takes `recipe` through, in the order each builds on the
/// last: the full speed cut, the pierce, its cleaning, then the slow cuts.
#[must_use]
pub fn calibration_steps(recipe: &Recipe) -> Vec<CutCouponKind> {
    let mut steps = Vec::new();
    if recipe.laser == LaserMode::Fiber {
        if attribute(recipe, "CutHeight").is_some_and(|h| h > 0.) {
            steps.push(CutCouponKind::Focus);
        }
        steps.push(CutCouponKind::Base);
    }
    let staged = !smooth(recipe) && !stages_of(recipe).is_empty();
    if staged || smooth(recipe) {
        steps.push(CutCouponKind::Pierce);
    }
    if staged {
        steps.push(CutCouponKind::Cleaning);
        steps.push(CutCouponKind::CleaningSpiral);
    }
    steps.push(CutCouponKind::Rings);
    steps
}

impl Coordinator {
    /// The calibration run in progress.
    #[must_use]
    pub fn calibration_run(&self) -> Option<CalibrationRunView> {
        self.calibration_run.as_ref().map(|c| CalibrationRunView {
            source: c.source.clone(),
            copy: c.copy.clone(),
            working: c.working().clone(),
            steps: c.steps.clone(),
            step: c.step,
        })
    }

    /// The tests a calibration run can take `recipe` through, in order.
    pub fn calibration_choices(&self, recipe: &Id) -> Result<Vec<CutCouponKind>> {
        Ok(calibration_steps(&self.calibration_source(recipe)?))
    }

    fn calibration_source(&self, recipe: &Id) -> Result<Recipe> {
        let source = self
            .library
            .recipes()
            .find(|r| &r.id == recipe)
            .cloned()
            .ok_or_else(|| Error::Request("choose a cutting recipe to calibrate".into()))?;
        if Some(source.laser) != self.mode
            || source.attributes.get("OpenLaserProcess").is_some_and(|v| v == "engrave")
        {
            return Err(Error::Request(
                "calibration needs a cutting recipe for the active laser".into(),
            ));
        }
        Ok(source)
    }

    /// Starts a calibration run from `recipe` through the chosen tests and
    /// stages the first. Nothing is copied yet: the first result taken over
    /// makes the calibrated copy. A run still going ends; its copy, if any,
    /// stays, as every result in it was judged.
    pub fn start_calibration(&mut self, start: &CalibrationStart) -> Result<()> {
        let source = self.calibration_source(&start.recipe)?;
        let steps: Vec<CutCouponKind> = calibration_steps(&source)
            .into_iter()
            .filter(|k| start.steps.as_ref().is_none_or(|chosen| chosen.contains(k)))
            .collect();
        if steps.is_empty() {
            return Err(Error::Request("choose at least one test this recipe allows".into()));
        }
        self.calibration_run =
            Some(CalibrationRun { source: source.id, copy: None, steps, step: 0 });
        self.publish();
        self.stage_calibration_step()
    }

    /// The run's calibrated copy, made from its source the first time a
    /// result is taken over.
    fn calibration_copy(&mut self) -> Result<Id> {
        let run = self
            .calibration_run
            .as_ref()
            .ok_or_else(|| Error::Refused("no calibration run in progress".into()))?;
        if let Some(copy) = &run.copy {
            return Ok(copy.clone());
        }
        let source = self.calibration_source(&run.source.clone())?;
        let mut copy = source.clone();
        copy.source_sha256 = None;
        copy.file_name = None;
        copy.favourite = false;
        copy.attributes.remove(CALIBRATED);
        let origin = source.file_name.clone().unwrap_or_else(|| source.name.clone());
        format!("Calibrated from: {origin}\n{}", source.note).trim_end().clone_into(&mut copy.note);
        let copy = self.library.add_recipe(copy)?;
        self.library_changed();
        if let Some(run) = self.calibration_run.as_mut() {
            run.copy = Some(copy.id.clone());
        }
        Ok(copy.id)
    }

    /// Takes `changes` into the run's copy, made now if it is the first
    /// result, and marks it calibrated today.
    fn take_into_copy(
        &mut self,
        changes: std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        let copy = self.calibration_copy()?;
        let mut attributes = changes;
        attributes.insert(CALIBRATED.into(), crate::backup::today());
        self.update_recipe(
            &copy,
            crate::coordinator::RecipeChange { attributes, ..Default::default() },
        )?;
        Ok(())
    }

    fn stage_calibration_step(&mut self) -> Result<()> {
        let Some(run) = self.calibration_run.as_ref() else { return Ok(()) };
        let kind = run.steps[run.step];
        let recipe = run.working().clone();
        self.cut_coupon(CutCoupon { recipe, kind, changes: None })
    }

    /// Takes the current test's result into the calibrated copy, made now
    /// if it is the first, and stages the next test; after the last, ends
    /// the run. No changes skips the test. Returns whether a test follows.
    pub fn next_calibration_step(&mut self, step: CalibrationStep) -> Result<bool> {
        let run = self
            .calibration_run
            .clone()
            .ok_or_else(|| Error::Refused("no calibration run in progress".into()))?;
        self.take_into_copy(step.changes)?;
        if run.step + 1 >= run.steps.len() {
            self.calibration_run = None;
            self.publish();
            return Ok(false);
        }
        if let Some(c) = self.calibration_run.as_mut() {
            c.step += 1;
        }
        self.stage_calibration_step()?;
        Ok(true)
    }

    /// Takes `step`'s values into the copy and loads the same test again,
    /// built around them: for a focus test whose best lay at its edge.
    pub fn repeat_calibration_step(&mut self, step: CalibrationStep) -> Result<()> {
        if self.calibration_run.is_none() {
            return Err(Error::Refused("no calibration run in progress".into()));
        }
        self.take_into_copy(step.changes)?;
        self.stage_calibration_step()
    }

    /// Ends the run before its last test. The copy, if a result was taken
    /// over, stays a calibrated recipe with what was judged.
    pub fn cancel_calibration(&mut self) -> Result<()> {
        self.calibration_run = None;
        self.publish();
        Ok(())
    }

    /// The coupon last staged, for its evaluation.
    #[must_use]
    pub fn cut_run(&self) -> Option<CutRunView> {
        self.cut_run.as_ref().map(|run| run.view.clone())
    }

    /// While a staged coupon is paused on a test cut: skips that cut and
    /// every cut with no more energy, and moves the restart point past
    /// them. Returns how many cuts were skipped; none when the paused job
    /// is no coupon or stands on its outline.
    pub fn skip_coupon_cells(&mut self) -> Result<usize> {
        let Some(run) = self.cut_run.as_mut().filter(|r| r.generation == self.draft_generation)
        else {
            return Ok(0);
        };
        let Some(recovery) = self.recovery.as_mut().filter(|r| {
            matches!(
                r.state,
                openlaser_controller::state::ProgramState::Held
                    | openlaser_controller::state::ProgramState::Stopped
            )
        }) else {
            return Ok(0);
        };
        let paused = recovery.last_pause();
        if paused.is_some() && run.skipped_from == paused {
            return Ok(0);
        }
        let count = run.view.cells.len();
        let Some(cell) = recovery.selected_source().filter(|&s| s < count) else { return Ok(0) };
        let cells = dominated(run.view.kind, &run.view.cells, cell);
        recovery.skip_sources(&cells)?;
        run.skipped_from = paused;
        let before = run.view.skipped.len();
        let mut skipped: BTreeSet<usize> = run.view.skipped.iter().copied().collect();
        skipped.extend(&cells);
        run.view.skipped = skipped.into_iter().collect();
        let added = run.view.skipped.len() - before;
        self.publish();
        Ok(added)
    }

    /// The staged coupon's test cut skipped on the screen counts as not cut
    /// through in its evaluation, as one skipped on the pendant does.
    pub(crate) fn skipped_on_screen(&mut self, source: usize) {
        let generation = self.draft_generation;
        let Some(run) = self.cut_run.as_mut().filter(|r| r.generation == generation) else {
            return;
        };
        if source < run.view.cells.len() && !run.view.skipped.contains(&source) {
            run.view.skipped.push(source);
            run.view.skipped.sort_unstable();
        }
    }

    /// Every skipped contour is back in the job, the coupon's test cuts too.
    pub(crate) fn none_skipped(&mut self) {
        if let Some(run) = self.cut_run.as_mut() {
            run.view.skipped.clear();
            run.skipped_from = None;
        }
    }

    /// After a focus test column cut through to its end, readies the next
    /// one: the draft leaves out every other column, and the note says
    /// which focus to set. Only for a real cut, not a dry run or frame.
    /// Once all are cut, nothing is left to cut, so another start cannot
    /// repeat a column.
    pub(crate) fn advance_focus_test(&mut self) {
        let Some(run) = self.cut_run.as_mut().filter(|r| r.generation == self.draft_generation)
        else {
            return;
        };
        let Some(progress) = run.view.focus.as_mut().filter(|p| p.column < GRID) else { return };
        progress.column += 1;
        let column = progress.column;
        let next = progress.values.get(column).copied();
        let cells = run.view.cells.clone();
        let skips = match next {
            Some(_) => focus_skips(&cells, column),
            None => cells
                .iter()
                .map(|c| c.label.clone())
                .chain(std::iter::once(OUTLINE_LAYER.to_owned()))
                .collect(),
        };
        if let Some(draft) = self.draft.as_mut() {
            draft.current.features.skip_layers = skips;
            // The head is parked to set the focus, and a floating origin
            // would go with it: the columns left belong beside the first.
            draft.keep_place();
        }
        self.reprepare();
        match next {
            Some(value) => self.note(
                format!(
                    "Focus test: column {} of {GRID} next. Leave the sheet, park the head, set the focus to {} mm, then Start.",
                    column + 1,
                    mm(value)
                ),
                false,
            ),
            None => self.note(
                "Focus test: all columns cut. Judge the strips, then set the head to the focus found.",
                false,
            ),
        }
    }

    /// Stores a coupon's drawing as a library part tagged as a test, which
    /// the parts lists leave out.
    fn coupon_part(
        &mut self,
        name: &str,
        svg: &str,
        drawing: Drawing,
    ) -> Result<openlaser_library::Part> {
        let part =
            self.library.add_part(&format!("Calibration {name}.svg"), svg.as_bytes(), drawing)?;
        Ok(self.library.update_part(&part.id, |p| {
            if !p.tags.iter().any(|t| t == CALIBRATION_TAG) {
                p.tags.push(CALIBRATION_TAG.to_owned());
            }
        })?)
    }

    /// Stages a cutting calibration coupon in Setup; never moves the
    /// machine or turns on the beam.
    #[allow(clippy::needless_pass_by_value, reason = "the API hands the request over")]
    pub fn cut_coupon(&mut self, request: CutCoupon) -> Result<()> {
        let recipe = self
            .library
            .recipes()
            .find(|r| r.id == request.recipe)
            .cloned()
            .ok_or_else(|| Error::Request("choose a cutting recipe to calibrate".into()))?;
        if Some(recipe.laser) != self.mode
            || recipe.attributes.get("OpenLaserProcess").is_some_and(|v| v == "engrave")
        {
            return Err(Error::Request(
                "calibration needs a cutting recipe for the active laser".into(),
            ));
        }
        let recipe = match &request.changes {
            Some(changes) if !changes.is_empty() => with(&recipe, changes),
            _ => recipe,
        };
        let laser_watts = self
            .bundle
            .as_ref()
            .and_then(|b| b.group("LaserParam", "LGP").ok())
            .and_then(|g| g.get("LaserMaxPower").and_then(|v| v.trim().parse::<f64>().ok()));
        let motion = self.bundle.as_ref().map(|b| Kinematics::of(b)).unwrap_or_default();
        let (coupon, name, focus_values) = coupon_for(&recipe, request.kind, laser_watts, &motion)?;
        let mut contours: Vec<Contour> = coupon
            .cells
            .iter()
            .map(|c| Contour { layer: c.layer.clone(), curves: c.curve.clone() })
            .collect();
        contours.push(Contour { layer: OUTLINE_LAYER.into(), curves: coupon.outline.clone() });
        let drawing = Drawing { contours };
        let svg = svg(&coupon)?;
        self.queue_draft();
        let part = self.coupon_part(name, &svg, drawing)?;
        let source = self.library.job_drawing(std::slice::from_ref(&part.id))?;
        let mut draft = Draft::new(std::sync::Arc::new(source));
        // The test cuts' lead and seam are the job's; only the outline
        // has its own.
        let cells = cell_machining(coupon.gap);
        draft.current.features.leads = cells.leads;
        // Pierce coupons cut open strokes, which have no seam to hold.
        let open = matches!(
            request.kind,
            CutCouponKind::Pierce | CutCouponKind::Cleaning | CutCouponKind::CleaningSpiral
        );
        draft.current.features.seam = if open { Seam::Seal } else { cells.seam };
        draft.current.features.order = CutOrder {
            strategy: OrderStrategy::AsDrawn,
            inner_first: true,
            circles_first: false,
            spread_heat: false,
        };
        // The layer table sets the cutting order: the cells as laid out,
        // then the outline.
        draft.current.features.layers = coupon
            .cells
            .iter()
            .map(|c| Layer {
                name: c.layer.clone(),
                mode: LayerMode::Cut,
                color: None,
                machining: None,
            })
            .chain(std::iter::once(Layer {
                name: OUTLINE_LAYER.into(),
                mode: LayerMode::Cut,
                color: None,
                machining: Some(outline_machining()),
            }))
            .collect();
        draft.current.layers = coupon
            .cells
            .iter()
            .map(|c| LayerChoice { layer: c.layer.clone(), recipe: Some(c.recipe.clone()) })
            .collect();
        self.draft_generation += 1;
        self.cut_run = Some(CutRun::new(
            self.draft_generation,
            CutRunView {
                kind: request.kind,
                title: name.to_owned(),
                recipe: recipe.id.clone(),
                cells: coupon.cells.iter().map(|c| c.view.clone()).collect(),
                skipped: Vec::new(),
                strips: coupon.strips,
                focus: focus_values.clone().map(|values| FocusProgress { column: 0, values }),
            },
        ));
        if let Some(values) = &focus_values {
            let cells: Vec<CutCellView> = coupon.cells.iter().map(|c| c.view.clone()).collect();
            draft.current.features.skip_layers = focus_skips(&cells, 0);
            self.note(
                format!(
                    "Focus test: column 1 of {GRID} next. Set the focus to {} mm, then Start.",
                    mm(values[0])
                ),
                false,
            );
        }
        draft.current.recipe = Some(recipe);
        self.draft = Some(draft);
        self.library_changed();
        self.reprepare();
        Ok(())
    }
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    clippy::unwrap_used,
    reason = "exact values written as the recipe stores them"
)]
mod tests {
    use super::*;

    fn recipe(laser: LaserMode, thickness: f64) -> Recipe {
        let attributes = [
            ("CutSpeed", "70"),
            ("CutPower", "80"),
            ("CutDuty", "60"),
            ("CutPeakCurrent", "100"),
            ("PowerAdjustWithSpeed", "1"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        Recipe {
            id: Id::from("r"),
            name: "Test".into(),
            laser,
            thickness_mm: thickness,
            gas: "Air".into(),
            layer: 1,
            attributes,
            film: None,
            source_sha256: None,
            note: String::new(),
            tags: Vec::new(),
            file_name: None,
            photo: None,
            favourite: false,
            created: 0,
            updated: 0,
        }
    }

    fn value(r: &Recipe, key: &str) -> f64 {
        r.attributes[key].parse().unwrap()
    }

    /// Each ring runs at its speed fraction with duty for its set's energy
    /// per millimetre, never above 100 %, and nothing changes it on the way.
    #[test]
    fn rings_keep_the_energy_of_their_set() {
        let coupon = rings(&recipe(LaserMode::Fiber, 3.), &Kinematics::default()).unwrap();
        assert_eq!(coupon.cells.len(), 25);
        for (i, cell) in coupon.cells.iter().enumerate() {
            let (k, set) = (i / 5, i % 5);
            let speed = value(&cell.recipe, "CutSpeed");
            assert!((speed - 70. * RING_SPEEDS[k]).abs() < 1e-9);
            let duty = value(&cell.recipe, "CutPower");
            assert_eq!(duty, (80. * RING_SPEEDS[k] * RING_ENERGIES[set]).round().min(100.));
            assert_eq!(cell.recipe.attributes["PowerAdjustWithSpeed"], "0");
        }
        // Ring size by ring size: all inner rings first, the fastest last.
        assert!(coupon.cells[..5].iter().all(|c| c.layer.starts_with("R1 ")));
        assert_eq!(coupon.gap, 0.5);
    }

    /// Every ring is large enough for the machine to reach its speed on
    /// it; a recipe too fast for rings on a remnant becomes strips, long
    /// enough to run at speed between the corners.
    #[test]
    fn coupon_parts_are_told_apart_from_the_operators() {
        let none: Vec<String> = Vec::new();
        assert!(is_calibration_part(&[CALIBRATION_TAG.to_owned()], "x.svg"));
        assert!(is_calibration_part(&none, "Kalibrierung Ringtest.svg"));
        assert!(is_calibration_part(&none, "Kalibrierung Reinigungstest Höhe.svg"));
        assert!(!is_calibration_part(&none, "Kalibrierung Halter.svg"));
        assert!(!is_calibration_part(&none, "Ringtest.svg"));
    }

    #[test]
    fn rings_stay_at_or_above_the_minimum_duty() {
        let mut r = recipe(LaserMode::Fiber, 3.);
        r.attributes.insert(duty_key(r.laser).into(), "95".into());
        r.attributes.remove("PWMCurveNodes");
        assert_eq!(duty_floor(&r), None, "no curve");
        r.attributes.insert("PWMCurveNodes".into(), "0,45,45,45,100,100".into());
        r.attributes.insert("PowerAdjustWithSpeed".into(), "0".into());
        assert_eq!(duty_floor(&r), None, "curve off");
        let plain = rings(&r, &Kinematics::default()).unwrap();
        assert!(plain.cells[0].view.duty < 40., "without a floor the test goes under it");
        r.attributes.insert("PowerAdjustWithSpeed".into(), "1".into());
        let floor = duty_floor(&r).unwrap();
        assert!((floor - 42.75).abs() < 1e-9, "{floor}");
        let coupon = rings(&r, &Kinematics::default()).unwrap();
        for row in coupon.cells.chunks(GRID) {
            let duties: Vec<f64> = row.iter().map(|c| c.view.duty).collect();
            assert!(duties.iter().all(|d| *d >= floor - 0.5), "{duties:?}");
            assert!(duties.windows(2).all(|w| w[0] > w[1]), "five distinct, falling: {duties:?}");
        }
        // Full speed keeps the usual range down to ×0.5.
        let fast: Vec<f64> = coupon.cells[4 * GRID..].iter().map(|c| c.view.duty).collect();
        assert_eq!(fast.first(), Some(&100.));
        assert!((fast[GRID - 1] - 47.5).abs() < 1., "{fast:?}");
    }

    #[test]
    fn a_ring_not_through_condemns_only_weaker_rings() {
        let coupon = rings(&recipe(LaserMode::Fiber, 3.), &Kinematics::default()).unwrap();
        let views: Vec<CutCellView> = coupon.cells.iter().map(|c| c.view.clone()).collect();
        // The slowest ring of set 3 (index ring * 5 + set): the slowest rings
        // of sets 3 to 5 go, and the second ring of set 5 with less duty and
        // half the energy; the faster rings of set 3 stay.
        let failed = 2;
        let condemned = dominated(CutCouponKind::Rings, &views, failed);
        assert_eq!(condemned, BTreeSet::from([2, 3, 4, 9]), "{condemned:?}");
        // A middle ring condemns slower rings of weaker sets, never a faster one.
        let middle = 2 * GRID + 1;
        for i in dominated(CutCouponKind::Rings, &views, middle) {
            assert!(views[i].duty <= views[middle].duty + 1e-9, "{}", views[i].label);
            assert!(i % GRID >= 1, "{} has more energy", views[i].label);
        }
        // Other tests do not grade energy: only the cut itself goes.
        assert_eq!(dominated(CutCouponKind::Focus, &views, 7), BTreeSet::from([7]));
    }

    #[test]
    fn coupons_are_sized_from_the_machine_motion() {
        let motion = Kinematics::default();
        let coupon = rings(&recipe(LaserMode::Fiber, 3.), &motion).unwrap();
        assert!(!coupon.strips);
        for cell in &coupon.cells {
            let Curve::Arc { radius, .. } = cell.curve[0] else { unreachable!() };
            assert!(motion.arc_speed(radius) >= cell.view.speed, "{}", cell.layer);
        }
        let mut fast = recipe(LaserMode::Fiber, 1.);
        fast.attributes.insert("CutSpeed".into(), "300".into());
        let strips = rings(&fast, &motion).unwrap();
        assert!(strips.strips);
        assert_eq!(strips.cells.len(), 25);
        assert!(strips.cells[0].layer.starts_with("V1 S1 "));
        let length = |c: &Coupon| match c.cells[0].curve[0] {
            Curve::Line { start, end } => end.x - start.x,
            Curve::Arc { .. } => unreachable!(),
        };
        let needed = 2. * motion.ramp(300.) + 20.;
        assert!(length(&strips) >= needed, "{} < {needed}", length(&strips));
        assert_eq!(length(&base(&recipe(LaserMode::Fiber, 3.), &motion).unwrap()), 40.);
        assert_eq!(length(&base(&fast, &motion).unwrap()), length(&strips));
        // A softer machine needs larger rings for the same recipe.
        let soft = Kinematics { acceleration_time: 0.5, ..motion };
        assert!(soft.radius_for(70.) > motion.radius_for(70.));
    }

    /// Rings grow with the material: spacing and inner radius at least the
    /// thickness, so a 12 mm coupon is larger and holds its rings longer.
    #[test]
    fn thick_material_spreads_the_rings() {
        let thin = rings(&recipe(LaserMode::Fiber, 3.), &Kinematics::default()).unwrap();
        let thick = rings(&recipe(LaserMode::Fiber, 12.), &Kinematics::default()).unwrap();
        assert!(thick.size[0] > thin.size[0] && thick.size[1] > thin.size[1]);
        let radius = |c: &Coupon, i: usize| match c.cells[i].curve[0] {
            Curve::Arc { radius, .. } => radius,
            Curve::Line { .. } => unreachable!(),
        };
        assert_eq!(radius(&thick, 0), 12.);
        assert_eq!(radius(&thick, 5) - radius(&thick, 0), 12.);
        assert_eq!(thick.gap, 1.5);
        // Every ring lies inside the outline.
        for c in [&thin, &thick] {
            for cell in &c.cells {
                let Curve::Arc { center, radius, .. } = cell.curve[0] else { unreachable!() };
                assert!(center.x - radius > 0. && center.x + radius < c.size[0]);
                assert!(center.y - radius > 0. && center.y + radius < c.size[1]);
            }
        }
    }

    /// The base strips vary duty and peak around the recipe at its speed,
    /// and CO2 recipes, which have no peak power, are sent to the rings.
    #[test]
    fn base_strips_vary_duty_and_peak_at_full_speed() {
        let coupon = base(&recipe(LaserMode::Fiber, 3.), &Kinematics::default()).unwrap();
        assert_eq!(coupon.cells.len(), 25);
        let first = &coupon.cells[0].recipe;
        assert_eq!(value(first, "CutSpeed"), 70.);
        assert_eq!(value(first, "CutPower"), 96.);
        assert_eq!(value(first, "CutPeakCurrent"), 100.);
        let last = &coupon.cells[24].recipe;
        assert_eq!(value(last, "CutPower"), 64.);
        // The recipe's peak is already 100 %: the rows step down from
        // there instead of repeating 100 % three times.
        assert_eq!(value(last, "CutPeakCurrent"), 60.);
        let peaks: Vec<f64> =
            (0..5).map(|row| value(&coupon.cells[row * 5].recipe, "CutPeakCurrent")).collect();
        assert_eq!(peaks, [100., 90., 80., 70., 60.]);
        assert!(base(&recipe(LaserMode::Co2, 3.), &Kinematics::default()).is_err());
        let co2 = rings(&recipe(LaserMode::Co2, 3.), &Kinematics::default()).unwrap();
        assert_eq!(value(&co2.cells[4].recipe, "CutDuty"), 5.);
    }

    /// The focus columns stay inside what the head can be set to, shifted
    /// together; their spacing follows the plate.
    #[test]
    fn focus_heights_are_distinct_even_for_a_low_cut_height() {
        assert_eq!(focus_heights(0.3), vec![0.3, 0.4, 0.5, 0.6, 0.7]);
        assert_eq!(focus_heights(1.), vec![0.6, 0.8, 1., 1.2, 1.4]);
        assert_eq!(focus_heights(0.2), vec![0.2, 0.3, 0.4, 0.5, 0.6]);
        assert_eq!(focus_heights(2.), vec![1.2, 1.6, 2., 2.4, 2.8]);
    }

    #[test]
    fn focus_columns_stay_within_the_head_range() {
        let at = |focus: &str, thickness: f64| {
            let mut r = recipe(LaserMode::Fiber, thickness);
            r.attributes.insert("CutHeight".into(), "1".into());
            r.attributes.insert(crate::recipes::setup::FOCUS.into(), focus.into());
            focus_values(&r)
        };
        assert_eq!(at("-1", 3.), [-3., -2., -1., 0., 1.]);
        assert_eq!(at("-5", 3.), [-5., -4., -3., -2., -1.]);
        assert_eq!(at("10", 3.), [6., 7., 8., 9., 10.]);
        assert_eq!(at("0", 1.), [-1., -0.5, 0., 0.5, 1.]);
        assert_eq!(at("-4", 12.), [-5., -3., -1., 1., 3.]);
        assert!(focus(&recipe(LaserMode::Co2, 3.), &Kinematics::default()).is_err());
    }

    fn focus_values(r: &Recipe) -> Vec<f64> {
        focus(r, &Kinematics::default()).unwrap().1
    }

    /// Thick is relative to what this laser cuts in the material.
    #[test]
    fn thickness_counts_against_laser_and_material() {
        let named =
            |name: &str, t: f64| Recipe { name: name.into(), ..recipe(LaserMode::Fiber, t) };
        assert!(!thick(&named("Stainless Steel", 3.), Some(1200.)));
        assert!(thick(&named("Stainless Steel", 6.), Some(1200.)));
        assert!(thick(&named("Aluminum", 3.), Some(1200.)));
        assert!(!thick(&named("Carbon Steel", 6.), Some(1200.)));
        assert!(thick(&named("Carbon Steel", 6.), Some(600.)));
        assert!(thick(&named("Anything", 6.), None));
    }

    /// Preheating adds a stage above the recipe's; one stage drops to the
    /// lowest; the recipe row changes nothing.
    #[test]
    fn strategies_reshape_the_stages() {
        let mut r = recipe(LaserMode::Fiber, 8.);
        for (k, v) in [
            ("ManuType", "4"),
            ("DrillHeight2", "10"),
            ("DrillFreq2", "2000"),
            ("DrillPower2", "80"),
            ("GradualTime2", "500"),
        ] {
            r.attributes.insert(k.into(), v.into());
        }
        let pre = Strategy::Preheat.changes(&r);
        assert_eq!(pre["ManuType"], "6");
        assert_eq!(pre["DrillHeight3"], "15");
        assert_eq!(pre["DrillPower3"], "30");
        assert_eq!(pre["DrillFreq3"], "500");
        assert_eq!(pre["GradualTime3"], "500");
        assert_eq!(Strategy::Single.changes(&r)["ManuType"], "2");
        assert!(Strategy::Recipe.changes(&r).is_empty());
        assert_eq!(stages_of(&with(&r, &pre)), vec![0, 1, 2, 3]);

        // No row repeats the recipe's: one that glides is tried without.
        assert_eq!(Strategy::Gliding.name(&r), "Gliding");
        let gliding = with(&r, &Strategy::Gliding.changes(&r));
        assert_eq!(Strategy::Gliding.name(&gliding), "Fixed height");
        let fixed = Strategy::Gliding.changes(&gliding);
        assert_eq!(fixed["EnableGradualDrill0"], "0");
        assert_eq!(fixed["EnableGradualDrill2"], "0");
    }
}
