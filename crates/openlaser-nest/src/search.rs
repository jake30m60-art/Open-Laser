// SPDX-License-Identifier: GPL-3.0-or-later

use crate::outline::{DIRECTIONS, Ring, Turn, growth, leads, region, turns};
use crate::polygon::{GUARD, MAX_TOTAL_VERTICES, contains, distance, polygon};
use crate::rows::{Laid, Rows};
use crate::tile::Grid;
use crate::{Error, Placement, Request, Sheet, SheetSolution, Solution};
use jagua_rs::entities::{Container, Item, Layout, PlacedItem};
use jagua_rs::geometry::DTransformation;
use jagua_rs::geometry::geo_enums::RotationRange;
use jagua_rs::geometry::shape_modification::ShapeModifyConfig;
use jagua_rs::io::export::int_to_ext_transformation;
use jagua_rs::io::ext_repr::{ExtContainer, ExtItem, ExtQualityZone, ExtSPolygon, ExtShape};
use jagua_rs::io::import::{Importer, ext_to_int_transformation};
use jagua_rs::probs::spp::entities::{SPInstance, SPProblem, SPSolution, Strip};
use openlaser_core::geometry::{Bounds, Contour, Point, Transform};
use openlaser_core::nesting::{NestRotation, NestSettings};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{SeedableRng, seq::SliceRandom};
use sparrow::config::DEFAULT_SPARROW_CONFIG;
use sparrow::eval::lbf_evaluator::LBFEvaluator;
use sparrow::eval::sample_eval::{SampleEval, SampleEvaluator};
use sparrow::sample::search::{SampleConfig, search_placement};
use sparrow::util::listener::DummySolListener;
use sparrow::util::listener::{ReportType, SolutionListener};
use sparrow::util::terminator::Terminator;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Most copies one search places on its own, across every item and sheet;
/// a part wanted more often goes in grids.
pub(crate) const SEARCH_COPIES: usize = 500;
/// Most copies one multi-sheet request may ask for, across every item and
/// sheet: several sheets' worth of small parts, laid out in grids.
pub(crate) const MAX_COPIES: usize = 100_000;
/// Longest search a request may ask for, and the separate bound on shape
/// preparation before it.
const MAX_SEARCH_TIME: Duration = Duration::from_secs(30);
/// Largest machining clearance, in millimetres, a request may add around
/// each part.
const MAX_MACHINING_CLEARANCE: f64 = 1000.;
/// Samples tried for each copy of a first fit across sheets. Sparrow's own
/// construction uses 1000 (`sparrow::consts::LBF_SAMPLE_CONFIG`); fewer keep
/// a many-sheet search within its time.
const SHEET_FIT_SAMPLES: SampleConfig =
    SampleConfig { n_container_samples: 350, n_focussed_samples: 0, n_coord_descents: 3 };
/// Samples tried for each copy of one sheet's randomized first fits, which
/// are repeated many times, so fewer again.
const REPEATED_FIT_SAMPLES: SampleConfig =
    SampleConfig { n_container_samples: 250, n_focussed_samples: 0, n_coord_descents: 3 };
/// Share of the remaining time Sparrow explores before compressing: its own
/// default split (`sparrow::consts::DEFAULT_EXPLORE_TIME_RATIO`, 0.8/0.2).
const EXPLORE_SHARE: f64 = 0.8;
/// Share of the remaining time Sparrow compresses; see [`EXPLORE_SHARE`].
const COMPRESS_SHARE: f64 = 0.2;
/// What Sparrow shrinks a strip to for its next try, as a share of the last
/// (`shrink_step` in its default configuration).
const NEXT_STEP: f32 = 0.999;
/// Largest share of its area a part's region may grow when its outline is
/// simplified for the search: round shapes get far fewer edges.
const SIMPLIFY: f32 = 0.0005;
/// Share of the sheet's width a search must save over straight rows, and at
/// least how many millimetres, for its irregular layout to be taken: less
/// of an offcut is worth nothing, and rows are quicker to clear away.
const WORTH_SEARCHING: (f64, f64) = (0.05, 25.);
/// Share of its extent a part fills to count as square: straight rows are
/// as good as anything a search finds.
const SQUARE: f64 = 0.9;
/// Share of the rows' width a grid of the part's extent must stay within to
/// be taken instead of them.
const WORTH_GRID: f64 = 0.97;
/// Share of its width a layout must save over a regular one, where every
/// part lies straight and all copies of a part the same way.
const WORTH_MIXING: f64 = 0.03;
/// Most parts wanted more than once, and most copies altogether, for which
/// every combination of their orientations is tried.
const LINED_UP: (usize, usize) = (4, 120);
/// Share of the search time for trying them.
const LINE_UP_SHARE: f64 = 0.2;
/// Times each full sheet is compacted and filled up again.
const REFILLS: u32 = 2;
/// Rounds of moving every part towards the sheet's start after a search,
/// and the smallest move worth making, in millimetres.
const SETTLE_ROUNDS: usize = 6;
const SETTLE_STEP: f32 = 0.02;

/// How often a running search shows where it stands.
pub const LIVE_INTERVAL: Duration = Duration::from_millis(200);

/// Shows a search's sheets as they stand and which one just changed, at
/// most every [`LIVE_INTERVAL`].
pub(crate) struct Live<'a> {
    show: &'a (dyn Fn(&[SheetSolution], usize) + Sync),
    last: Option<Instant>,
}

impl<'a> Live<'a> {
    pub(crate) fn new(show: &'a (dyn Fn(&[SheetSolution], usize) + Sync)) -> Self {
        Self { show, last: None }
    }

    /// Whether the last showing is old enough for another.
    fn due(&mut self) -> bool {
        let now = Instant::now();
        if self.last.is_some_and(|last| now - last < LIVE_INTERVAL) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

struct Budget<'a> {
    cancel: &'a AtomicBool,
    deadline: Instant,
    phase: Instant,
    /// Set once there is nothing left to gain.
    done: Option<&'a AtomicBool>,
}

impl<'a> Budget<'a> {
    fn new(cancel: &'a AtomicBool, time: Duration) -> Self {
        let deadline = Instant::now() + time;
        Self { cancel, deadline, phase: deadline, done: None }
    }

    fn left(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
}

impl Terminator for Budget<'_> {
    fn kill(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
            || self.done.is_some_and(|done| done.load(Ordering::Relaxed))
            || Instant::now() >= self.phase.min(self.deadline)
    }
    fn new_timeout(&mut self, timeout: Duration) {
        self.phase = (Instant::now() + timeout).min(self.deadline);
    }
    fn timeout_at(&self) -> Option<jagua_rs::Instant> {
        Some(self.phase.min(self.deadline))
    }
}

struct Evaluation<'a> {
    inner: LBFEvaluator<'a>,
    budget: &'a Budget<'a>,
}

impl SampleEvaluator for Evaluation<'_> {
    fn evaluate_sample(&mut self, dt: DTransformation, upper: Option<SampleEval>) -> SampleEval {
        if self.budget.kill() { SampleEval::Invalid } else { self.inner.evaluate_sample(dt, upper) }
    }
    fn n_evals(&self) -> usize {
        self.inner.n_evals()
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "finite millimetre inputs are bounded to 100 m and padded for f32 conversion"
)]
fn ext(points: &[[f64; 2]], origin: Point) -> ExtShape {
    ExtShape::SimplePolygon(ExtSPolygon(
        points.iter().map(|p| ((p[0] - origin.x) as f32, (p[1] - origin.y) as f32)).collect(),
    ))
}

fn err(error: impl std::fmt::Display) -> Error {
    Error::new(error.to_string())
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "validated dimensions and at most 500 copies fit these conversions"
)]
pub(crate) fn run(
    request: &Request,
    cancel: &AtomicBool,
    progress: &(impl Fn(usize, usize) + Sync),
) -> Result<Solution, Error> {
    let total = validate(request, SEARCH_COPIES)?;
    let whole = request
        .items
        .iter()
        .fold([0, 0], |sum, item| (0..item.quantity).fold(sum, |sum, _| plus(sum, load(item))));
    if !fits(&request.sheet_limit, whole) {
        return Err(Error::new(format!(
            "these copies hold {} contours and {} lines and arcs; one sheet can prepare {} and {}",
            whole[0], whole[1], request.sheet_limit.contours, request.sheet_limit.curves
        )));
    }
    check_cancelled(cancel)?;
    let geometry = geometry(request, cancel, DIRECTIONS)?;
    // Shape preparation has its own bound; the requested duration is search time.
    let mut budget = Budget::new(cancel, request.time_limit);
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(request.seed);
    let mut progress = Progress { callback: progress, most_placed: 0, total };
    let best = initial_search(request, &geometry, &budget, &mut rng, &mut progress);
    check_cancelled(cancel)?;
    let mut best = best.ok_or_else(|| Error::new(format!("no complete layout found ({} of {total} parts placed); try fewer copies, a larger container, less spacing, or different rotations", progress.most_placed)))?;
    if request.rectangular && request.cutouts.is_empty() && !budget.kill() {
        let mut quiet = DummySolListener;
        best = compress(best, &geometry, &mut budget, &mut rng, &mut quiet)?;
        settle(&mut best, &geometry.items, cancel);
    }
    check_cancelled(cancel)?;
    if !best.is_feasible() || best.placed_items.len() != total {
        return Err(Error::new("nesting result failed its collision check".into()));
    }
    solution(request, &best, &geometry, true)
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::new("nesting cancelled".into()))
    } else {
        Ok(())
    }
}

/// A part on its own lies in straight rows. Among others, one wanted often
/// fills whole sheets that way first; what is left, with every other part,
/// is searched on the sheets still free.
pub(crate) fn run_sheets(
    request: &Request,
    sheets: &[Sheet],
    cancel: &AtomicBool,
    progress: &(impl Fn(usize, usize) + Sync),
    live: &mut Live<'_>,
) -> Result<Vec<SheetSolution>, Error> {
    if sheets.is_empty() {
        return Err(Error::new("choose at least one sheet to nest on".into()));
    }
    let total = validate(request, MAX_COPIES)?;
    check_cancelled(cancel)?;
    let mut tiling = Tiling {
        request,
        sheets,
        left: sheets.iter().map(|s| s.count).collect(),
        remaining: request.items.iter().map(|i| i.quantity).collect(),
        done: Vec::new(),
        total,
        straight: BTreeMap::new(),
    };
    let mut bulk: Vec<usize> = (0..request.items.len())
        .filter(|&i| crate::tile::bulk(&request.items[i], request, total, SEARCH_COPIES))
        .collect();
    bulk.sort_by(|a, b| {
        crate::tile::area(&request.items[*b]).total_cmp(&crate::tile::area(&request.items[*a]))
    });
    // Copies the search takes: every other part, then each one's rest.
    let mut searched: usize = (0..request.items.len())
        .filter(|i| !bulk.contains(i))
        .map(|i| request.items[i].quantity)
        .sum();
    for &id in &bulk {
        // Rectangles wanted edge to edge stay in grids to the last copy.
        let shared = (!crate::tile::flush(&request.items[id], request)).then_some(searched);
        searched += tiling.fill(id, shared, cancel, progress, live)?;
    }
    let mut ids: Vec<usize> =
        (0..request.items.len()).filter(|&i| tiling.remaining[i] > 0).collect();
    let plain = sheets.iter().all(plain);
    if let ([id], true) = (&ids[..], plain) {
        let id = *id;
        tiling.fill(id, None, cancel, progress, live)?;
        if tiling.remaining[id] == 0 {
            tiling.improve(id, cancel, live)?;
            return Ok(tiling.done);
        }
        if tiling.straight(id, cancel)?.is_none() && tiling.left.contains(&Some(0)) {
            return Err(Error::sheets_full(tiling.placed(), total));
        }
        ids.retain(|&i| tiling.remaining[i] > 0);
        searched = tiling.remaining[id];
    }
    if searched > SEARCH_COPIES {
        let mut straight = false;
        for &id in &bulk {
            straight |= tiling.straight(id, cancel)?.is_some();
        }
        return Err(if straight || tiling.left.contains(&Some(0)) {
            Error::sheets_full(tiling.placed(), total)
        } else {
            Error::new(format!(
                "more than {SEARCH_COPIES} copies need a rectangular sheet without cutouts"
            ))
        });
    }
    if searched == 0 {
        return Ok(tiling.done);
    }
    tiling.search(&ids, cancel, progress, live)
}

/// Whether a sheet is a rectangle with nothing cut from it.
fn plain(sheet: &Sheet) -> bool {
    sheet.rectangular && sheet.cutouts.is_empty()
}

/// Item numbers of a rest request's own back to the original request's.
fn renumber(sheet: &mut SheetSolution, ids: &[usize]) {
    for placement in &mut sheet.layout.placements {
        placement.item = ids[placement.item];
    }
}

/// One part laid straight on one kind of plain sheet: in rows along its true
/// outline, or in a grid of its extent, whichever takes less of the sheet.
struct Straight {
    /// The part alone, on this sheet.
    request: Request,
    geometry: Geometry,
    rows: Option<Rows>,
    grid: Option<Grid>,
    /// A full sheet.
    full: Vec<Laid>,
}

impl Straight {
    /// `None` when the sheet holds no copy or is no plain rectangle.
    fn new(
        request: &Request,
        sheet: &Sheet,
        id: usize,
        cancel: &AtomicBool,
    ) -> Result<Option<Self>, Error> {
        if !plain(sheet) {
            return Ok(None);
        }
        let item = &request.items[id];
        let request = Request {
            stock: sheet.stock.clone(),
            cutouts: Vec::new(),
            rectangular: true,
            items: vec![item.clone()],
            settings: NestSettings { margin: sheet.margin, ..request.settings },
            ..request.clone()
        };
        let geometry = geometry(&request, cancel, DIRECTIONS)?;
        let grid = Grid::new(&request, sheet, item);
        // At zero spacing rectangles touch, for a cut they share.
        let rows = if crate::tile::flush(item, &request) {
            None
        } else {
            Rows::new(&geometry.region(0), &geometry.turns[0], geometry.size())
        };
        let mut straight = Self { request, geometry, rows, grid, full: Vec::new() };
        let rows = straight.rows.as_ref().and_then(Rows::full);
        let rows = rows.filter(|copies| straight.clear(copies));
        let grid = straight.in_grid(usize::MAX).unwrap_or_default();
        straight.full = rows.filter(|rows| rows.len() >= grid.len()).unwrap_or(grid);
        let (limit, copy) = (&straight.request.sheet_limit, load(item));
        let most = (limit.contours / copy[0].max(1)).min(limit.curves / copy[1].max(1));
        straight.full.truncate(most);
        Ok((!straight.full.is_empty()).then_some(straight))
    }

    /// The first `copies` of the grid, or as many as it has.
    fn in_grid(&self, copies: usize) -> Option<Vec<Laid>> {
        let placed = self.grid.as_ref()?.place(0, copies);
        Some(placed.iter().map(|p| self.geometry.laid(p)).collect())
    }

    /// Whether the copies keep clear of each other. Rows repeat, so the
    /// first of very many stand for all.
    fn clear(&self, copies: &[Laid]) -> bool {
        self.geometry.layout(0, &copies[..copies.len().min(SEARCH_COPIES)]).is_some()
    }

    /// Up to a full sheet of copies, on the least of its width.
    fn lay(&self, copies: usize) -> Vec<Laid> {
        if copies >= self.full.len() {
            return self.full.clone();
        }
        let grid = self.in_grid(copies).filter(|laid| laid.len() == copies);
        let rows =
            self.rows.as_ref().and_then(|rows| rows.plan(copies)).filter(|laid| self.clear(laid));
        match (grid, rows) {
            // The grid ignores which way copies lie, so rows come first.
            (Some(grid), Some(rows)) => {
                if self.width(&grid) < self.width(&rows) * WORTH_GRID {
                    grid
                } else {
                    rows
                }
            }
            (Some(laid), None) | (None, Some(laid)) => laid,
            (None, None) => self.full[..copies].to_vec(),
        }
    }

    /// How far across the sheet the copies reach, leads included.
    fn width(&self, copies: &[Laid]) -> f64 {
        let placed: Vec<_> = copies.iter().map(|&copy| self.geometry.placed(0, copy)).collect();
        reach(&self.request.items, placed.iter()).map_or(0., |end| end - self.geometry.origin.x)
    }
}

/// Sheets laid out straight so far.
struct Tiling<'a> {
    request: &'a Request,
    sheets: &'a [Sheet],
    /// Sheets of each kind still free, `None` for as many as needed.
    left: Vec<Option<usize>>,
    /// Copies of each item still to place.
    remaining: Vec<usize>,
    done: Vec<SheetSolution>,
    total: usize,
    /// Straight layouts by item and kind of sheet, once worked out.
    straight: BTreeMap<(usize, usize), Option<Straight>>,
}

impl Tiling<'_> {
    /// Searches what is left of the items `ids` on the sheets still free: a
    /// request of its own, its items numbered anew.
    fn search(
        mut self,
        ids: &[usize],
        cancel: &AtomicBool,
        progress: &(impl Fn(usize, usize) + Sync),
        live: &mut Live<'_>,
    ) -> Result<Vec<SheetSolution>, Error> {
        let (request, sheets, total) = (self.request, self.sheets, self.total);
        let rest = Request {
            items: ids
                .iter()
                .map(|&i| crate::Item { quantity: self.remaining[i], ..request.items[i].clone() })
                .collect(),
            ..request.clone()
        };
        let free: Vec<Sheet> = sheets
            .iter()
            .zip(&self.left)
            .map(|(sheet, left)| Sheet { count: *left, ..sheet.clone() })
            .collect();
        let before = self.placed();
        let reached = AtomicUsize::new(before);
        let found = {
            let shown = &self.done;
            let outer = live.show;
            let show = |found: &[SheetSolution], changed: usize| {
                let mut all = shown.clone();
                all.extend(found.iter().cloned().map(|mut s| {
                    renumber(&mut s, ids);
                    s
                }));
                outer(&all, shown.len() + changed);
            };
            let mut inner = Live::new(&show);
            let counted = |placed: usize, _: usize| {
                reached.fetch_max(before + placed, Ordering::Relaxed);
                progress(before + placed, total);
            };
            search_both(&rest, &free, cancel, &counted, &mut inner)
        };
        match found {
            Ok(found) => {
                for mut sheet in found {
                    renumber(&mut sheet, ids);
                    self.done.push(sheet);
                }
                Ok(self.done)
            }
            Err(e) if e.sheets_full => Err(Error::sheets_full(reached.into_inner(), total)),
            Err(e) => Err(e),
        }
    }

    fn placed(&self) -> usize {
        self.total - self.remaining.iter().sum::<usize>()
    }

    /// The first kind of sheet with one left that holds item `id`, and how
    /// it lies there.
    fn straight(
        &mut self,
        id: usize,
        cancel: &AtomicBool,
    ) -> Result<Option<(usize, &Straight)>, Error> {
        let kinds = (0..self.sheets.len()).filter(|&kind| self.left[kind] != Some(0));
        for kind in kinds.collect::<Vec<_>>() {
            check_cancelled(cancel)?;
            if !self.straight.contains_key(&(id, kind)) {
                let laid = Straight::new(self.request, &self.sheets[kind], id, cancel)?;
                self.straight.insert((id, kind), laid);
            }
            if matches!(self.straight.get(&(id, kind)), Some(Some(_))) {
                let laid = self.straight.get(&(id, kind)).and_then(Option::as_ref);
                return Ok(laid.map(|laid| (kind, laid)));
            }
        }
        Ok(None)
    }

    /// Fills sheets with straight rows of item `id` and returns the copies
    /// left. With `searched`, the copies a search already takes, a rest
    /// smaller than one sheet stays for that search while it keeps within
    /// [`SEARCH_COPIES`].
    fn fill(
        &mut self,
        id: usize,
        searched: Option<usize>,
        cancel: &AtomicBool,
        progress: &(impl Fn(usize, usize) + Sync),
        live: &mut Live<'_>,
    ) -> Result<usize, Error> {
        while self.remaining[id] > 0 {
            check_cancelled(cancel)?;
            let rest = self.remaining[id];
            let Some((kind, straight)) = self.straight(id, cancel)? else { break };
            if rest < straight.full.len() && searched.is_some_and(|s| s + rest <= SEARCH_COPIES) {
                break;
            }
            let laid = straight.lay(rest);
            let placements: Vec<_> = laid
                .iter()
                .map(|&copy| Placement { item: id, ..straight.geometry.placed(0, copy) })
                .collect();
            let count = placements.len();
            self.done.push(crate::tile::sheet(self.request, &self.sheets[kind], kind, placements)?);
            if let Some(left) = &mut self.left[kind] {
                *left -= 1;
            }
            self.remaining[id] -= count;
            progress(self.placed(), self.total);
            if live.due() {
                (live.show)(&self.done, self.done.len() - 1);
            }
        }
        Ok(self.remaining[id])
    }

    /// Searches for a clearly narrower arrangement of the last sheet, which
    /// holds only item `id`. Straight rows stand unless it is worth it.
    fn improve(
        &mut self,
        id: usize,
        cancel: &AtomicBool,
        live: &mut Live<'_>,
    ) -> Result<(), Error> {
        let Some(last) = self.done.last() else { return Ok(()) };
        let kind = last.sheet;
        let copies = last.layout.placements.len();
        let Some(Some(straight)) = self.straight.get(&(id, kind)) else { return Ok(()) };
        if straight.rows.is_none() || copies >= straight.full.len() {
            return Ok(());
        }
        let (geometry, request) = (&straight.geometry, &straight.request);
        if copies > SEARCH_COPIES || geometry.squareness(0) >= SQUARE {
            return Ok(());
        }
        let Some(rows) = straight.rows.as_ref().and_then(|rows| rows.plan(copies)) else {
            return Ok(());
        };
        let Some(layout) = geometry.layout(0, &rows) else { return Ok(()) };
        let shown: Vec<_> = last.layout.placements.iter().map(|p| geometry.laid(p)).collect();
        let width = straight.width(&shown);
        let worth = width * (1. - WORTH_SEARCHING.0).min(1. - WORTH_SEARCHING.1 / width);
        if worth < geometry.least_width(&[copies]) {
            return Ok(());
        }
        let mut budget = Budget::new(cancel, request.time_limit);
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(request.seed);
        let mut earlier = self.done.clone();
        earlier.pop();
        let mut compacting = Compacting {
            earlier,
            input: request,
            geometry,
            sheet: kind,
            below: worth,
            waiting: None,
            live,
        };
        let found = compress(layout, geometry, &mut budget, &mut rng, &mut compacting);
        check_cancelled(cancel)?;
        let Ok(mut found) = found else { return Ok(()) };
        settle(&mut found, &geometry.items, cancel);
        let mut found = solution(request, &found, geometry, false)?;
        let laid: Vec<_> = found.placements.iter().map(|p| geometry.laid(p)).collect();
        if straight.width(&laid) < worth {
            for placement in &mut found.placements {
                placement.item = id;
            }
            if let Some(last) = self.done.last_mut() {
                last.layout = found;
            }
        }
        Ok(())
    }
}

/// The search twice, at once where the computer has the threads for it:
/// once for a regular layout, once with every part free to turn and lined
/// up by any of its long edges. The second must save sheets, or clearly
/// more of the last one, to be taken.
fn search_both(
    request: &Request,
    sheets: &[Sheet],
    cancel: &AtomicBool,
    progress: &(impl Fn(usize, usize) + Sync),
    live: &mut Live<'_>,
) -> Result<Vec<SheetSolution>, Error> {
    let spare = std::thread::available_parallelism()
        .is_ok_and(|threads| threads.get() >= 4 * crate::SEARCH_THREADS);
    let time_limit = if spare { request.time_limit } else { request.time_limit / 2 };
    let request = &Request { time_limit, ..request.clone() };
    let turned = Request { seed: request.seed.wrapping_add(1), ..request.clone() };
    let mixed = || {
        let mut quiet = Live::new(&|_, _| {});
        search_sheets(&turned, sheets, cancel, &|_, _| {}, &mut quiet, DIRECTIONS)
    };
    let (regular, mixed) = std::thread::scope(|scope| {
        let other = spare.then(|| {
            scope.spawn(|| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(crate::SEARCH_THREADS)
                    .build()
                    .map_err(err)?
                    .install(mixed)
            })
        });
        let regular = search_sheets(request, sheets, cancel, progress, live, 1);
        let mixed = match other {
            Some(other) => other.join().unwrap_or_else(|_| Err(err("a nesting worker stopped"))),
            None => mixed(),
        };
        (regular, mixed)
    });
    check_cancelled(cancel)?;
    match (regular, mixed) {
        (Ok(regular), Ok(mixed)) => {
            Ok(if saves(request, sheets, &mixed, &regular) { mixed } else { regular })
        }
        (Err(_), Ok(found)) | (Ok(found), Err(_)) => Ok(found),
        (Err(e), Err(_)) => Err(e),
    }
}

/// Whether one result needs fewer sheets than another, or clearly less of
/// the last one.
fn saves(
    request: &Request,
    sheets: &[Sheet],
    found: &[SheetSolution],
    than: &[SheetSolution],
) -> bool {
    if found.len() != than.len() {
        return found.len() < than.len();
    }
    let (Some(last), Some(other)) = (found.last(), than.last()) else { return false };
    if last.sheet != other.sheet || !plain(&sheets[last.sheet]) {
        return false;
    }
    let start = sheets[last.sheet].stock.bounds().map_or(0., |b| b.min.x);
    let cost = |all: &[SheetSolution], last: &SheetSolution| {
        let end = reach(&request.items, last.layout.placements.iter()).unwrap_or(start);
        (end - start) * if regular(request, all) { 1. } else { 1. + WORTH_MIXING }
    };
    cost(found, last) < cost(than, other)
}

/// Whether every part lies straight, and all copies of a part the same way
/// or turned right round.
fn regular(request: &Request, found: &[SheetSolution]) -> bool {
    let mut first: Vec<Option<Turn>> = vec![None; request.items.len()];
    let straight: Vec<Vec<Turn>> = request
        .items
        .iter()
        .map(|item| {
            outer_polygon(item)
                .map(|outline| turns(&outline, request.settings.rotation, 1))
                .unwrap_or_default()
        })
        .collect();
    found.iter().flat_map(|sheet| &sheet.layout.placements).all(|placement| {
        let [cos, sin, ..] = placement.transform.0;
        let turn = Turn { sin, cos };
        straight[placement.item].iter().any(|t| t.same(turn))
            && first[placement.item].get_or_insert(turn).along(turn)
    })
}

/// How far to the right placed parts reach, leads included.
fn reach<'a>(
    items: &[crate::Item],
    placements: impl Iterator<Item = &'a Placement>,
) -> Option<f64> {
    placements
        .flat_map(|p| {
            let item = &items[p.item];
            item.contours.iter().chain(&item.leads).filter_map(|c| p.transform.contour(c).bounds())
        })
        .map(|b| b.max.x)
        .reduce(f64::max)
}

/// Bounded first-fit placement across sheets, largest parts first. Every sheet
/// shares the same quantity accounting and the same cancellation/deadline.
/// Free rotation lines each part up in up to `directions` ways.
fn search_sheets(
    request: &Request,
    sheets: &[Sheet],
    cancel: &AtomicBool,
    progress: &(impl Fn(usize, usize) + Sync),
    live: &mut Live<'_>,
    directions: usize,
) -> Result<Vec<SheetSolution>, Error> {
    let total = validate(request, SEARCH_COPIES)?;
    let inputs: Vec<Request> = sheets
        .iter()
        .map(|sheet| Request {
            stock: sheet.stock.clone(),
            cutouts: sheet.cutouts.clone(),
            rectangular: sheet.rectangular,
            settings: NestSettings { margin: sheet.margin, ..request.settings },
            ..request.clone()
        })
        .collect();
    let geometries = inputs
        .iter()
        .map(|input| geometry(input, cancel, directions))
        .collect::<Result<Vec<_>, _>>()?;
    let mut geometries = geometries;
    let mut budget = Budget::new(cancel, request.time_limit);
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(request.seed);
    if directions == 1 {
        line_up(&mut geometries, sheets, &inputs, &budget, &mut rng);
    }
    let stocks = Stocks { sheets, inputs: &inputs, geometries: &geometries };
    let order = largest_first(&geometries[0]);
    let mut open = FirstFit::default();
    let begun = Instant::now();
    open.fill(&order, &stocks, &budget, &mut rng, |open, placed, sheet| {
        progress(placed, total);
        if live.due() {
            (live.show)(&stocks.standing(open), sheet);
        }
    })
    .map_err(|(placed, id, unplaced)| match unplaced {
        Unplaced::OutOfTime => time_limit_reached(placed, total),
        Unplaced::TooLarge => Error::new(format!(
            "the part of {} fits on none of the sheets left; add a larger sheet",
            named(&request.items[id])
        )),
        Unplaced::OutOfSheets => Error::sheets_full(placed, total),
    })?;
    let fitting = begun.elapsed();
    // Sheets chosen first, a remnant say, fill up first.
    open.sort();
    repack(&mut open, &stocks, &budget, &mut rng, fitting, live);
    check_cancelled(cancel)?;
    let last = open.layouts.len() - 1;
    let kind = open.kinds[last];
    // Every sheet before the last stays as it is while the last compacts.
    let earlier = stocks.standing_before(&open, last);
    let (geometry, input) = (&geometries[kind], &inputs[kind]);
    let below = f64::INFINITY;
    let mut compacting =
        Compacting { earlier, input, geometry, sheet: kind, below, waiting: None, live };
    compress_last(&mut open.layouts[last], geometry, input, &mut budget, &mut rng, &mut compacting);
    check_cancelled(cancel)?;
    stocks.finished(open)
}

/// Gives all copies of a part the same orientation, up to half turns, where
/// a few parts are wanted more than once. Quick first fits tell which
/// combination takes the least; without one that fits, parts stay free.
fn line_up(
    geometries: &mut [Geometry],
    sheets: &[Sheet],
    inputs: &[Request],
    budget: &Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
) {
    let copies: usize = geometries[0].items.iter().map(|(_, quantity)| quantity).sum();
    let several: Vec<(usize, Vec<Turn>)> = (0..geometries[0].items.len())
        .filter(|&id| geometries[0].items[id].1 > 1)
        .map(|id| (id, geometries[0].ways(id)))
        .filter(|(_, ways)| ways.len() > 1)
        .collect();
    if several.is_empty() || several.len() > LINED_UP.0 || copies > LINED_UP.1 {
        return;
    }
    let until = Instant::now() + budget.left().mul_f64(LINE_UP_SHARE);
    let order = largest_first(&geometries[0]);
    let mut best: Option<(usize, f32, Vec<Geometry>)> = None;
    let combinations: usize = several.iter().map(|(_, ways)| ways.len()).product();
    for mut combination in 0..combinations {
        let mut tried = geometries.to_vec();
        for (id, ways) in &several {
            for geometry in &mut tried {
                geometry.keep(*id, ways[combination % ways.len()]);
            }
            combination /= ways.len();
        }
        let stocks = Stocks { sheets, inputs, geometries: &tried };
        let mut open = FirstFit::default();
        if open.fill(&order, &stocks, budget, rng, |_, _, _| {}).is_ok() {
            let (count, width) =
                (open.layouts.len(), open.layouts.last().map_or(0., occupied_width));
            if best.as_ref().is_none_or(|(c, w, _)| count < *c || count == *c && width < *w) {
                best = Some((count, width, tried));
            }
        }
        if Instant::now() >= until {
            break;
        }
    }
    if let Some((_, _, tried)) = best {
        geometries.clone_from_slice(&tried);
    }
}

/// Compacts each full sheet and fills it up with copies from later ones,
/// which are then filled anew, so that the last holds less or is saved.
/// Each sheet gets an equal share of the time left; `fitting` is what
/// filling all of them took.
fn repack(
    open: &mut FirstFit,
    stocks: &Stocks<'_>,
    budget: &Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
    fitting: Duration,
    live: &mut Live<'_>,
) {
    let mut at = 0;
    while at + 1 < open.layouts.len() {
        let left = u32::try_from(open.layouts.len() - at).unwrap_or(u32::MAX);
        let share = (budget.left() / left).saturating_sub(fitting);
        if budget.kill() || share < fitting {
            return;
        }
        if plain(&stocks.sheets[open.kinds[at]])
            && let Some(better) = open.refilled(at, stocks, budget, share, rng)
        {
            *open = better;
            if live.due() {
                (live.show)(&stocks.standing(open), at);
            }
        }
        at += 1;
    }
}

/// Every requested copy, as its item index, largest area first.
fn largest_first(geometry: &Geometry) -> Vec<usize> {
    let mut order: Vec<usize> = geometry
        .items
        .iter()
        .enumerate()
        .flat_map(|(i, (_, q))| std::iter::repeat_n(i, *q))
        .collect();
    order.sort_by(|a, b| {
        geometry.items[*b].0.shape_cd.area.total_cmp(&geometry.items[*a].0.shape_cd.area)
    });
    order
}

fn time_limit_reached(placed: usize, total: usize) -> Error {
    Error::new(format!("the search time was enough for {placed} of {total} parts; search longer"))
}

/// Why a copy found no sheet.
enum Unplaced {
    /// The search ran out of time.
    OutOfTime,
    /// It does not fit even on an empty sheet.
    TooLarge,
    /// Every chosen sheet is in use and none has room.
    OutOfSheets,
}

/// The sheets of a first-fit placement so far.
#[derive(Clone, Default)]
struct FirstFit {
    layouts: Vec<Layout>,
    /// Which requested sheet each layout is.
    kinds: Vec<usize>,
    /// Each sheet's contours and curves, kept within what preparation accepts.
    loads: Vec<[usize; 2]>,
    /// Sheets from the first that take no more copies.
    closed: usize,
}

impl FirstFit {
    /// Places copies in the given order; `each` hears of every one, with the
    /// number placed and the sheet it went on. An error names how many were
    /// placed before, the item without a place and why.
    fn fill(
        &mut self,
        order: &[usize],
        stocks: &Stocks<'_>,
        budget: &Budget<'_>,
        rng: &mut Xoshiro256PlusPlus,
        mut each: impl FnMut(&Self, usize, usize),
    ) -> Result<(), (usize, usize, Unplaced)> {
        for (placed, &id) in order.iter().enumerate() {
            if budget.kill() {
                return Err((placed, id, Unplaced::OutOfTime));
            }
            let sheet = self.place(stocks, id, budget, rng).map_err(|why| (placed, id, why))?;
            each(self, placed + 1, sheet);
        }
        Ok(())
    }

    /// Puts the sheets in the order their kinds were chosen.
    fn sort(&mut self) {
        let mut order: Vec<usize> = (0..self.kinds.len()).collect();
        order.sort_by_key(|&i| self.kinds[i]);
        self.layouts = order.iter().map(|&i| self.layouts[i].clone()).collect();
        self.loads = order.iter().map(|&i| self.loads[i]).collect();
        self.kinds.sort_unstable();
    }

    /// The same copies with sheet `at` compacted and filled up from the
    /// later ones, those filled anew; `None` when no copy moved up.
    fn refilled(
        &self,
        at: usize,
        stocks: &Stocks<'_>,
        budget: &Budget<'_>,
        time: Duration,
        rng: &mut Xoshiro256PlusPlus,
    ) -> Option<Self> {
        let geometry = &stocks.geometries[self.kinds[at]];
        let request = &stocks.inputs[self.kinds[at]];
        let mut waiting = vec![0usize; geometry.items.len()];
        for placed in self.layouts[at + 1..].iter().flat_map(|l| l.placed_items.values()) {
            waiting[placed.item_id] += 1;
        }
        let before: usize = waiting.iter().sum();
        let mut order = largest_first(geometry);
        order.dedup();
        let mut next = self.clone();
        for _ in 0..REFILLS {
            let mut quiet = DummySolListener;
            let mut own = Budget::new(budget.cancel, time / REFILLS);
            let layout = &mut next.layouts[at];
            compress_last(layout, geometry, request, &mut own, rng, &mut quiet);
            layout.swap_container(geometry.stock.clone());
            let mut moved = false;
            for &id in &order {
                let copy = load(&request.items[id]);
                while waiting[id] > 0
                    && fits(&request.sheet_limit, plus(next.loads[at], copy))
                    && place_one(&mut next.layouts[at], &geometry.items[id].0, budget, rng)
                {
                    next.loads[at] = plus(next.loads[at], copy);
                    waiting[id] -= 1;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        if waiting.iter().sum::<usize>() == before {
            return None;
        }
        next.layouts.truncate(at + 1);
        next.kinds.truncate(at + 1);
        next.loads.truncate(at + 1);
        next.closed = at + 1;
        let rest: Vec<usize> =
            order.iter().flat_map(|&id| std::iter::repeat_n(id, waiting[id])).collect();
        next.fill(&rest, stocks, budget, rng, |_, _, _| {}).ok()?;
        next.sort();
        (next.layouts.len() <= self.layouts.len()).then_some(next)
    }

    /// Places one copy of item `id` on the chosen sheets in their order: for
    /// each kind, its open sheets first, then a new one while any are left.
    /// A remnant listed first therefore fills before a full sheet is started.
    /// Returns the index of the sheet it went on.
    fn place(
        &mut self,
        stocks: &Stocks<'_>,
        id: usize,
        budget: &Budget<'_>,
        rng: &mut Xoshiro256PlusPlus,
    ) -> Result<usize, Unplaced> {
        let request = &stocks.inputs[0];
        let copy = load(&request.items[id]);
        let mut left = false;
        for (kind, sheet) in stocks.sheets.iter().enumerate() {
            let item = &stocks.geometries[kind].items[id].0;
            for index in (self.closed..self.layouts.len()).filter(|i| self.kinds[*i] == kind) {
                if fits(&request.sheet_limit, plus(self.loads[index], copy))
                    && place_one(&mut self.layouts[index], item, budget, rng)
                {
                    self.loads[index] = plus(self.loads[index], copy);
                    return Ok(index);
                }
            }
            let opened = self.kinds.iter().filter(|k| **k == kind).count();
            if sheet.count.is_some_and(|count| opened >= count) {
                continue;
            }
            left = true;
            if budget.kill() {
                return Err(Unplaced::OutOfTime);
            }
            let mut layout = Layout::new(stocks.geometries[kind].stock.clone());
            if place_one(&mut layout, item, budget, rng) {
                self.layouts.push(layout);
                self.kinds.push(kind);
                self.loads.push(copy);
                return Ok(self.layouts.len() - 1);
            }
        }
        Err(if budget.kill() {
            Unplaced::OutOfTime
        } else if left {
            Unplaced::TooLarge
        } else {
            Unplaced::OutOfSheets
        })
    }
}

/// Each requested sheet's request and geometry.
struct Stocks<'a> {
    sheets: &'a [Sheet],
    inputs: &'a [Request],
    geometries: &'a [Geometry],
}

impl Stocks<'_> {
    fn show(&self, layout: &Layout, kind: usize) -> SheetSolution {
        so_far(&self.inputs[kind], layout.placed_items.values(), &self.geometries[kind], kind)
    }

    /// Every sheet as it stands, for showing.
    fn standing(&self, open: &FirstFit) -> Vec<SheetSolution> {
        self.standing_before(open, open.layouts.len())
    }

    fn standing_before(&self, open: &FirstFit, end: usize) -> Vec<SheetSolution> {
        (0..end).map(|i| self.show(&open.layouts[i], open.kinds[i])).collect()
    }

    /// The finished sheets, each checked, with every requested copy placed.
    fn finished(&self, open: FirstFit) -> Result<Vec<SheetSolution>, Error> {
        let items = &self.inputs[0].items;
        let mut counts = vec![0usize; items.len()];
        let mut sheets = Vec::new();
        for (layout, kind) in open.layouts.into_iter().zip(open.kinds) {
            if layout.placed_items.is_empty() {
                continue;
            }
            if !layout.is_feasible() {
                return Err(Error::new("a sheet failed its collision check".into()));
            }
            let geometry = &self.geometries[kind];
            let layout = solution(&self.inputs[kind], &layout, geometry, false)?;
            for placement in &layout.placements {
                counts[placement.item] += 1;
            }
            sheets.push(SheetSolution { sheet: kind, layout });
        }
        if counts.iter().zip(items).any(|(count, item)| *count != item.quantity) {
            return Err(Error::new("multi-sheet nesting lost a requested copy".into()));
        }
        Ok(sheets)
    }
}

/// Every sheet before the last is full. Compress the last one towards its
/// start with the remaining time, so its offcut is left in one piece; a
/// failed compression keeps the first-fit layout.
fn compress_last(
    layout: &mut Layout,
    geometry: &Geometry,
    input: &Request,
    budget: &mut Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
    listener: &mut impl SolutionListener,
) {
    if !input.rectangular || !input.cutouts.is_empty() || budget.kill() {
        return;
    }
    if let Ok(compressed) = compress(layout.clone(), geometry, budget, rng, listener) {
        *layout = compressed;
        settle(layout, &geometry.items, budget.cancel);
    }
}

/// Moves every part as far towards the sheet's start as it goes, then down,
/// the first ones first: a search leaves them loose where that costs no
/// width, and an operator wants them lined up and the offcut in one piece.
fn settle(layout: &mut Layout, items: &[(Item, usize)], cancel: &AtomicBool) {
    for _ in 0..SETTLE_ROUNDS {
        let mut order: Vec<_> = layout
            .placed_items
            .iter()
            .map(|(key, placed)| (key, placed.shape.bbox.x_min + placed.shape.bbox.y_min / 8.))
            .collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut moved = 0f32;
        for (key, _) in order {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let placed = layout.remove_item(key);
            let item = &items[placed.item_id].0;
            let mut at = placed.d_transf;
            for direction in [(-1., 0.), (0., -1.), (-1., 0.)] {
                let (next, by) = slide(layout, item, at, direction);
                (at, moved) = (next, moved.max(by));
            }
            layout.place_item(item, at);
        }
        if moved < SETTLE_STEP * 2. {
            return;
        }
    }
}

/// The furthest place in one direction a part still lies clear, and how far
/// that is. Steps halve once they collide; a long one may pass another part.
fn slide(
    layout: &Layout,
    item: &Item,
    from: DTransformation,
    (dx, dy): (f32, f32),
) -> (DTransformation, f32) {
    let mut evaluator = LBFEvaluator::new(layout, item);
    let (rotation, (x, y)) = (from.rotation(), from.translation());
    let at = |by: f32| DTransformation::new(rotation, (x + dx * by, y + dy * by));
    let (mut gone, mut step) = (0f32, 256f32);
    while step >= SETTLE_STEP {
        let clear =
            matches!(evaluator.evaluate_sample(at(gone + step), None), SampleEval::Clear { .. });
        if clear { gone += step } else { step /= 2. }
    }
    (at(gone), gone)
}

/// Keeps the tightest arrangement a search has found without overlaps, and
/// ends the search once there is nothing left to gain.
struct Keeping<'a, L> {
    inner: &'a mut L,
    best: Option<SPSolution>,
    /// No arrangement is narrower than this.
    least: f32,
    done: &'a AtomicBool,
}

impl<L: SolutionListener> SolutionListener for Keeping<'_, L> {
    fn report(&mut self, report: ReportType, solution: &SPSolution, instance: &SPInstance) {
        if matches!(report, ReportType::ExplFeas | ReportType::CmprFeas) {
            self.best = Some(solution.clone());
            if solution.strip.width * NEXT_STEP <= self.least {
                self.done.store(true, Ordering::Relaxed);
            }
        }
        self.inner.report(report, solution, instance);
    }
}

/// Shows the last sheet each time compaction finds a tighter arrangement
/// without overlaps, beside the sheets already full.
struct Compacting<'a, 'b> {
    earlier: Vec<SheetSolution>,
    input: &'b Request,
    geometry: &'b Geometry,
    sheet: usize,
    /// The width a strip must fall below to be worth showing.
    below: f64,
    /// Found too soon after the last showing; shown once that is due.
    waiting: Option<SheetSolution>,
    live: &'b mut Live<'a>,
}

impl SolutionListener for Compacting<'_, '_> {
    fn report(&mut self, report: ReportType, solution: &SPSolution, _: &SPInstance) {
        if matches!(report, ReportType::ExplFeas | ReportType::CmprFeas)
            && f64::from(solution.strip.width) < self.below
        {
            let placed = solution.layout_snapshot.placed_items.values();
            self.waiting = Some(so_far(self.input, placed, self.geometry, self.sheet));
        }
        if self.waiting.is_some() && self.live.due() {
            let mut sheets = self.earlier.clone();
            sheets.extend(self.waiting.take());
            (self.live.show)(&sheets, sheets.len() - 1);
        }
    }
}

fn place_one(
    layout: &mut Layout,
    item: &Item,
    budget: &Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
) -> bool {
    if budget.kill() {
        return false;
    }
    let evaluator = Evaluation { inner: LBFEvaluator::new(layout, item), budget };
    let (sample, _) = search_placement(layout, item, None, evaluator, SHEET_FIT_SAMPLES, rng);
    if let Some((dt, SampleEval::Clear { .. })) = sample {
        layout.place_item(item, dt);
        true
    } else {
        false
    }
}

struct Progress<'a> {
    callback: &'a (dyn Fn(usize, usize) + Sync),
    most_placed: usize,
    total: usize,
}

impl Progress<'_> {
    fn placed(&mut self, count: usize) {
        self.most_placed = self.most_placed.max(count);
        (self.callback)(self.most_placed, self.total);
    }
}

fn initial_search(
    request: &Request,
    geometry: &Geometry,
    budget: &Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
    progress: &mut Progress<'_>,
) -> Option<Layout> {
    let mut order = largest_first(geometry);
    let mut best = current_layout(
        &geometry.stock,
        &geometry.items,
        &geometry.item_origins,
        geometry.origin,
        request.settings.rotation,
    );
    let mut best_width = best.as_ref().map_or(f32::INFINITY, occupied_width);
    progress.placed(if best.is_some() { progress.total } else { 0 });
    let mut attempt = 0;
    while !budget.kill() {
        if best.is_some() && request.rectangular {
            break;
        }
        let mut layout = Layout::new(geometry.stock.clone());
        if attempt > 0 {
            order.shuffle(rng);
        }
        fill_layout(&mut layout, &geometry.items, &order, budget, rng, progress);
        if layout.placed_items.len() == progress.total && layout.is_feasible() {
            let width = occupied_width(&layout);
            if width < best_width {
                best_width = width;
                best = Some(layout);
            }
            if request.rectangular {
                break;
            }
        }
        attempt += 1;
    }
    best
}

fn fill_layout(
    layout: &mut Layout,
    items: &[(Item, usize)],
    order: &[usize],
    budget: &Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
    progress: &mut Progress<'_>,
) {
    for &id in order {
        if budget.kill() {
            break;
        }
        let item = &items[id].0;
        let evaluator = Evaluation { inner: LBFEvaluator::new(layout, item), budget };
        let (sample, _) =
            search_placement(layout, item, None, evaluator, REPEATED_FIT_SAMPLES, rng);
        if let Some((dt, SampleEval::Clear { .. })) = sample {
            layout.place_item(item, dt);
        } else {
            break;
        }
        progress.placed(layout.placed_items.len());
    }
}

fn solution(
    request: &Request,
    layout: &Layout,
    geometry: &Geometry,
    complete: bool,
) -> Result<Solution, Error> {
    let placements: Vec<_> =
        layout.placed_items.values().map(|placed| geometry.placement(placed)).collect();
    let mut counts = vec![0; request.items.len()];
    for placement in &placements {
        check_placement(request, placement)?;
        counts[placement.item] += 1;
    }
    if complete && counts.iter().zip(&request.items).any(|(a, item)| *a != item.quantity) {
        return Err(Error::new("nesting result lost a requested copy".into()));
    }
    Ok(Solution { placements, coverage: coverage(request, &counts) })
}

/// Checks one copy's own curves and leads against the stock's.
fn check_placement(request: &Request, placement: &Placement) -> Result<(), Error> {
    let item = &request.items[placement.item];
    let moved: Vec<_> =
        item.contours.iter().chain(&item.leads).map(|c| placement.transform.contour(c)).collect();
    crate::check_region(&request.stock, &request.cutouts, &moved, request.settings.margin)
}

/// A sheet as a running search has it, for showing only: every copy clear
/// of the others, not yet checked against the stock's own curves.
fn so_far<'a>(
    request: &Request,
    placed: impl Iterator<Item = &'a PlacedItem>,
    geometry: &Geometry,
    sheet: usize,
) -> SheetSolution {
    let placements: Vec<_> = placed.map(|placed| geometry.placement(placed)).collect();
    let mut counts = vec![0; request.items.len()];
    for placement in &placements {
        counts[placement.item] += 1;
    }
    SheetSolution { sheet, layout: Solution { coverage: coverage(request, &counts), placements } }
}

/// The share of the usable stock that `counts` copies of each item cover.
#[allow(
    clippy::cast_precision_loss,
    reason = "at most 500 item quantities are exactly representable"
)]
fn coverage(request: &Request, counts: &[usize]) -> f64 {
    let area: f64 =
        request.items.iter().zip(counts).map(|(i, q)| crate::tile::area(i) * *q as f64).sum();
    let available = (request.stock.signed_area().abs()
        - request.cutouts.iter().map(|c| c.signed_area().abs()).sum::<f64>())
    .max(area);
    if available > 0. { (area / available).clamp(0., 1.) } else { 0. }
}

fn validate(request: &Request, most: usize) -> Result<usize, Error> {
    request.settings.validate().map_err(Error::new)?;
    let copies = || Error::new(format!("nest between 1 and {most} parts at a time"));
    let total = request
        .items
        .iter()
        .try_fold(0usize, |sum, item| sum.checked_add(item.quantity))
        .ok_or_else(copies)?;
    if total == 0
        || total > most
        || request.items.iter().any(|i| i.quantity == 0 || i.contours.is_empty())
    {
        return Err(copies());
    }
    if request.time_limit.is_zero()
        || request.time_limit > MAX_SEARCH_TIME
        || !request.machining_clearance.is_finite()
        || !(0. ..=MAX_MACHINING_CLEARANCE).contains(&request.machining_clearance)
    {
        return Err(Error::new("invalid nesting time or machining clearance".into()));
    }
    if request.items.iter().any(|item| !fits(&request.sheet_limit, load(item))) {
        return Err(Error::new(format!(
            "one part has more than {} contours or {} lines and arcs",
            request.sheet_limit.contours, request.sheet_limit.curves
        )));
    }
    Ok(total)
}

/// The contours and curves one copy of `item` adds to a sheet.
fn load(item: &crate::Item) -> [usize; 2] {
    [item.contours.len(), item.contours.iter().map(|c| c.curves.len()).sum()]
}

fn fits(limit: &crate::SheetLimit, load: [usize; 2]) -> bool {
    load[0] <= limit.contours && load[1] <= limit.curves
}

fn plus(a: [usize; 2], b: [usize; 2]) -> [usize; 2] {
    [a[0].saturating_add(b[0]), a[1].saturating_add(b[1])]
}

#[derive(Clone)]
struct Geometry {
    stock: Container,
    items: Vec<(Item, usize)>,
    /// Where the usable stock's coordinates start in the drawing.
    origin: Point,
    item_origins: Vec<Point>,
    /// The turns each item may take, the exact ones behind the search's.
    turns: Vec<Vec<Turn>>,
}

impl Geometry {
    /// An item's region from its own origin, as the search sees it.
    fn region(&self, id: usize) -> Ring {
        let item = &self.items[id].0;
        let (x, y) = item.shape_orig.pre_transform.translation();
        item.shape_cd
            .vertices
            .iter()
            .map(|p| [f64::from(p.0) - f64::from(x), f64::from(p.1) - f64::from(y)])
            .collect()
    }

    /// The turns of an item that differ by more than half a turn, one each.
    fn ways(&self, id: usize) -> Vec<Turn> {
        let mut ways: Vec<Turn> = Vec::new();
        for turn in &self.turns[id] {
            if !ways.iter().any(|way| way.along(*turn)) {
                ways.push(*turn);
            }
        }
        ways
    }

    /// Leaves an item only the turns along `way`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "angles for the search; placements use the exact turns"
    )]
    fn keep(&mut self, id: usize, way: Turn) {
        self.turns[id].retain(|turn| turn.along(way));
        self.items[id].0.allowed_rotation =
            RotationRange::Discrete(self.turns[id].iter().map(|t| t.angle() as f32).collect());
    }

    /// The share of its extent an item fills, lined up by its longest edges.
    fn squareness(&self, id: usize) -> f64 {
        let turn = self.turns[id].first().copied().unwrap_or(Turn::NONE);
        let ring: Ring = self.region(id).iter().map(|p| turn.apply(*p)).collect();
        let [x, y, right, top] = crate::outline::extent(&ring);
        crate::outline::area(&ring).abs() / ((right - x) * (top - y))
    }

    /// The least width any arrangement of `copies` of each item can take:
    /// their area over the sheet's height, or the widest one in its
    /// narrowest turn.
    #[allow(clippy::cast_precision_loss, reason = "at most 500 copies of each item")]
    fn least_width(&self, copies: &[usize]) -> f64 {
        let area: f64 = self
            .items
            .iter()
            .zip(copies)
            .map(|((item, _), &copies)| f64::from(item.shape_cd.area) * copies as f64)
            .sum();
        let [_, height] = self.size();
        (0..self.items.len())
            .filter(|&id| copies[id] > 0)
            .map(|id| {
                let region = self.region(id);
                self.turns[id]
                    .iter()
                    .map(|turn| {
                        let ring: Ring = region.iter().map(|p| turn.apply(*p)).collect();
                        let [x, _, right, _] = crate::outline::extent(&ring);
                        right - x
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(area / height, f64::max)
    }

    /// Width and height of a plain rectangular sheet's usable area.
    fn size(&self) -> [f64; 2] {
        let area = self.stock.outer_cd.bbox;
        [f64::from(area.width()), f64::from(area.height())]
    }

    /// How a placement lies: its turn and where its region starts.
    fn laid(&self, placement: &Placement) -> Laid {
        let [cos, sin, _, _, x, y] = placement.transform.0;
        let origin = self.item_origins[placement.item.min(self.item_origins.len() - 1)];
        Laid {
            turn: Turn { sin, cos },
            x: x - self.origin.x + cos * origin.x - sin * origin.y,
            y: y - self.origin.y + sin * origin.x + cos * origin.y,
        }
    }

    /// The rigid transform that lays an item as `copy` says.
    fn placed(&self, item: usize, copy: Laid) -> Placement {
        let (Turn { sin, cos }, origin) = (copy.turn, self.item_origins[item]);
        Placement {
            item,
            transform: Transform([
                cos,
                sin,
                -sin,
                cos,
                self.origin.x + copy.x - cos * origin.x + sin * origin.y,
                self.origin.y + copy.y - sin * origin.x - cos * origin.y,
            ]),
        }
    }

    /// Where the search placed a copy, at the exact turn behind its own.
    fn placement(&self, placed: &PlacedItem) -> Placement {
        let item = &self.items[placed.item_id].0;
        let found = int_to_ext_transformation(&placed.d_transf, &item.shape_orig.pre_transform);
        let (sin, cos) = f64::from(found.rotation()).sin_cos();
        let off = |turn: &Turn| (turn.sin - sin).hypot(turn.cos - cos);
        let turn = self.turns[placed.item_id]
            .iter()
            .copied()
            .min_by(|a, b| off(a).total_cmp(&off(b)))
            .filter(|turn| off(turn) < 1e-4)
            .unwrap_or(Turn { sin, cos });
        let (x, y) = found.translation();
        self.placed(placed.item_id, Laid { turn, x: f64::from(x), y: f64::from(y) })
    }

    /// Copies of one item laid out on an empty sheet, `None` when any two
    /// of them, or one and the sheet's edge, come too close.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "positions on one sheet, padded for f32 conversion"
    )]
    fn layout(&self, id: usize, copies: &[Laid]) -> Option<Layout> {
        let item = &self.items[id].0;
        let mut layout = Layout::new(self.stock.clone());
        for copy in copies {
            let external =
                DTransformation::new(copy.turn.angle() as f32, (copy.x as f32, copy.y as f32));
            layout.place_item(
                item,
                ext_to_int_transformation(&external, &item.shape_orig.pre_transform),
            );
        }
        layout.is_feasible().then_some(layout)
    }
}

/// The part of the stock a region may lie in, and where its coordinates
/// start in the drawing. A region already holds half the spacing, so the
/// stock's edge only keeps the rest of the margin.
#[allow(
    clippy::cast_possible_truncation,
    reason = "validated coordinates are padded for f32 conversion"
)]
fn usable(request: &Request, vertices: &mut usize) -> Result<(Container, Point), Error> {
    let importer = Importer::new(DEFAULT_SPARROW_CONFIG.cde_config, None, None, None);
    let bounds = request.stock.bounds().ok_or_else(|| Error::new("empty sheet".into()))?;
    let inset = request.settings.margin - request.settings.spacing / 2.;
    if request.rectangular && request.cutouts.is_empty() {
        let origin = Point::new(bounds.min.x + inset, bounds.min.y + inset);
        let size =
            [bounds.max.x - bounds.min.x - 2. * inset, bounds.max.y - bounds.min.y - 2. * inset];
        if size[0] <= 0. || size[1] <= 0. {
            return Err(Error::new("the edge margin leaves nothing of the sheet".into()));
        }
        let shape = ExtShape::Rectangle {
            x_min: 0.,
            y_min: 0.,
            width: size[0] as f32,
            height: size[1] as f32,
        };
        *vertices += 4;
        let stock = importer
            .import_container(&ExtContainer { id: 0, shape, zones: Vec::new() })
            .map_err(err)?;
        return Ok((stock, origin));
    }
    let inset = inset.max(0.);
    let origin = bounds.min;
    let outline = crate::outline::shrunk(&polygon(&request.stock)?, inset)?;
    let holes = request
        .cutouts
        .iter()
        .map(|c| region(&polygon(c)?, &[], inset + GUARD))
        .collect::<Result<Vec<_>, Error>>()?;
    *vertices += outline.len() + holes.iter().map(Vec::len).sum::<usize>();
    if *vertices > MAX_TOTAL_VERTICES {
        return Err(too_detailed());
    }
    let stock = importer
        .import_container(&ExtContainer {
            id: 0,
            shape: ext(&outline, origin),
            zones: holes
                .iter()
                .map(|p| ExtQualityZone { quality: 0, shape: ext(p, origin) })
                .collect(),
        })
        .map_err(err)?;
    Ok((stock, origin))
}

fn geometry(request: &Request, cancel: &AtomicBool, directions: usize) -> Result<Geometry, Error> {
    let deadline = Instant::now() + MAX_SEARCH_TIME;
    let mut vertices = 0;
    let (stock, origin) = usable(request, &mut vertices)?;
    let mut shapes = Shapes {
        importer: Importer::new(DEFAULT_SPARROW_CONFIG.cde_config, Some(SIMPLIFY), None, None),
        grow: growth(request.settings.spacing, request.machining_clearance),
        rotation: request.settings.rotation,
        directions,
        cache: BTreeMap::new(),
    };
    let mut geometry =
        Geometry { stock, items: vec![], origin, item_origins: vec![], turns: vec![] };
    for (id, input) in request.items.iter().enumerate() {
        check_cancelled(cancel)?;
        if Instant::now() >= deadline {
            return Err(too_detailed());
        }
        let points = outer_polygon(input)?;
        vertices += points.len();
        if vertices > MAX_TOTAL_VERTICES {
            return Err(too_detailed());
        }
        let [x, y, _, _] = crate::outline::extent(&points);
        let item_origin = Point::new(x, y);
        let leads = leads(&points, beside(input, &points))?;
        let (item, turns) = shapes.import(id, &points, &leads, item_origin)?;
        geometry.items.push((item, input.quantity));
        geometry.item_origins.push(item_origin);
        geometry.turns.push(turns);
    }
    Ok(geometry)
}

fn too_detailed() -> Error {
    Error::new("the parts are too detailed to nest at once; take fewer".into())
}

/// Outline and leads on a fine grid: equal for copies of one part.
type ShapeKey = Vec<Vec<(i64, i64)>>;

struct Shapes {
    importer: Importer,
    /// How far a region reaches beyond its part.
    grow: f64,
    rotation: NestRotation,
    /// Most ways free rotation lines a part up.
    directions: usize,
    cache: BTreeMap<ShapeKey, (Item, Vec<Turn>)>,
}

impl Shapes {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "angles for the search; placements use the exact turns"
    )]
    fn import(
        &mut self,
        id: usize,
        points: &[[f64; 2]],
        leads: &[Ring],
        origin: Point,
    ) -> Result<(Item, Vec<Turn>), Error> {
        let (outline, points) = canonical(points, origin, true);
        let mut key = vec![outline];
        let mut paths = Vec::new();
        for lead in leads {
            let (lead, path) = canonical(lead, origin, false);
            key.push(lead);
            paths.push(path);
        }
        if let Some((item, turns)) = self.cache.get(&key) {
            let mut item = item.clone();
            item.id = id;
            return Ok((item, turns.clone()));
        }
        let turns = turns(&points, self.rotation, self.directions);
        let region = region(&points, &paths, self.grow)?;
        let item = self
            .importer
            .import_item(&ExtItem {
                id: id.try_into().map_err(err)?,
                shape: ext(&region, Point::ORIGIN),
                allowed_orientations: Some(
                    turns.iter().map(|t| t.angle().to_degrees() as f32).collect(),
                ),
                min_quality: None,
            })
            .map_err(|_| {
                Error::new("the outline of a part cannot be nested; check its drawing".into())
            })?;
        self.cache.insert(key, (item.clone(), turns.clone()));
        Ok((item, turns))
    }
}

/// The outline a part is nested by: its largest closed contour or, for one
/// made of several side by side, such as grouped letters, the hull of all.
fn outer_polygon(input: &crate::Item) -> Result<Ring, Error> {
    let closed = || input.contours.iter().filter(|c| c.is_closed());
    let outer = closed()
        .max_by(|a, b| a.signed_area().abs().total_cmp(&b.signed_area().abs()))
        .ok_or_else(|| Error::new(format!("the part of {} has no closed outline", named(input))))?;
    let mut points = polygon(outer)?;
    let boundary: Vec<Point> = points.iter().copied().map(Into::into).collect();
    let mut several = false;
    for other in closed().filter(|c| !std::ptr::eq(*c, outer) && !within(&boundary, c)) {
        several = true;
        points.extend(polygon(other)?);
    }
    Ok(if several { crate::outline::hull(points) } else { points })
}

/// Paths that take room beside a part's outline: its leads and any open
/// line drawn beyond it.
fn beside<'a>(
    input: &'a crate::Item,
    outline: &[[f64; 2]],
) -> impl Iterator<Item = &'a Contour> + use<'a> {
    let boundary: Vec<Point> = outline.iter().copied().map(Into::into).collect();
    let open = input.contours.iter().filter(move |c| !c.is_closed() && !within(&boundary, c));
    input.leads.iter().chain(open)
}

/// Whether a contour stays inside a boundary, up to what [`GUARD`] covers:
/// a line may end on the outline, and an arc bows out of its own chords.
fn within(boundary: &[Point], contour: &Contour) -> bool {
    contour
        .curves
        .iter()
        .flat_map(|c| (0..=8).map(|k| c.point(f64::from(k) / 8.)))
        .all(|p| contains(boundary, p) || distance(boundary, p) <= GUARD)
}

/// A part by its size, as the operator knows it.
fn named(item: &crate::Item) -> String {
    let bounds = item.contours.iter().filter_map(Contour::bounds).reduce(Bounds::union);
    let [width, height] = bounds.map_or([0.; 2], |b| [b.max.x - b.min.x, b.max.y - b.min.y]);
    format!("{width:.0} × {height:.0} mm")
}

// A 0.0001 mm quantization is covered by the 0.05 mm collision guard. Normalize
// translation and vertex order so copies reuse one expensive offset/surrogate.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "coordinates are bounded to 100 m and padded by the collision guard"
)]
fn canonical(points: &[[f64; 2]], origin: Point, closed: bool) -> (Vec<(i64, i64)>, Ring) {
    let mut key: Vec<_> = points
        .iter()
        .map(|p| {
            (
                ((p[0] - origin.x) * 10_000.).round() as i64,
                ((p[1] - origin.y) * 10_000.).round() as i64,
            )
        })
        .collect();
    if closed {
        let first = key.iter().enumerate().min_by_key(|(_, p)| **p).map_or(0, |(i, _)| i);
        key.rotate_left(first);
    }
    let normalized = key.iter().map(|&(x, y)| [x as f64 / 10_000., y as f64 / 10_000.]).collect();
    (key, normalized)
}

fn occupied_width(layout: &Layout) -> f32 {
    layout.placed_items.values().map(|p| p.shape.bbox.x_max).fold(0., f32::max)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "finite input coordinates are bounded and conversion is padded"
)]
fn current_layout(
    stock: &Container,
    items: &[(Item, usize)],
    origins: &[Point],
    stock_origin: Point,
    rotation: NestRotation,
) -> Option<Layout> {
    if rotation == NestRotation::Across || items.iter().any(|(_, quantity)| *quantity != 1) {
        return None;
    }
    let mut layout = Layout::new(stock.clone());
    for ((item, _), origin) in items.iter().zip(origins) {
        let external = DTransformation::new(
            0.,
            ((origin.x - stock_origin.x) as f32, (origin.y - stock_origin.y) as f32),
        );
        let transform = ext_to_int_transformation(&external, &item.shape_orig.pre_transform);
        if !matches!(
            LBFEvaluator::new(&layout, item).evaluate_sample(transform, None),
            SampleEval::Clear { .. }
        ) {
            return None;
        }
        layout.place_item(item, transform);
    }
    layout.is_feasible().then_some(layout)
}

#[allow(clippy::cast_possible_truncation, reason = "remaining time is bounded to 30 seconds")]
fn compress(
    mut layout: Layout,
    geometry: &Geometry,
    budget: &mut Budget<'_>,
    rng: &mut Xoshiro256PlusPlus,
    listener: &mut impl SolutionListener,
) -> Result<Layout, Error> {
    let stock = &geometry.stock;
    let mut copies = vec![0; geometry.items.len()];
    for placed in layout.placed_items.values() {
        copies[placed.item_id] += 1;
    }
    let least = geometry.least_width(&copies) as f32;
    let bbox = stock.outer_orig.shape.bbox;
    let strip = Strip::new(
        bbox.height(),
        DEFAULT_SPARROW_CONFIG.cde_config,
        ShapeModifyConfig {
            offset: stock.outer_orig.modify_config.offset,
            ..ShapeModifyConfig::default()
        },
        bbox.width(),
    )
    .map_err(err)?;
    // Rebuild under the same rectangular container identity as SPProblem.
    layout.swap_container(strip.into());
    if !layout.is_feasible() {
        return Err(Error::new("rectangular warm start failed its collision check".into()));
    }
    let items = geometry.items.iter().zip(copies).map(|((item, _), n)| (item.clone(), n));
    let instance = SPInstance::new(items.collect(), strip);
    // Start from a strip fitted to the first fit, as Sparrow does after its
    // own construction. From the whole sheet, it shrinks by a tenth of a
    // percent per step and spends the search loosening a tight first fit.
    let mut start = SPProblem::new(instance.clone());
    start.restore(&SPSolution {
        strip,
        layout_snapshot: layout.save(),
        time_stamp: jagua_rs::Instant::now(),
    });
    start.fit_strip();
    let initial = start.save();
    let fitted = initial.strip.width;
    if fitted * NEXT_STEP <= least {
        return Ok(layout);
    }
    let done = AtomicBool::new(false);
    let mut keeping = Keeping { inner: listener, best: None, least, done: &done };
    let mut budget = Budget { done: Some(&done), ..Budget::new(budget.cancel, budget.left()) };
    let remaining = budget.deadline.saturating_duration_since(Instant::now());
    let mut config = DEFAULT_SPARROW_CONFIG;
    config.expl_cfg.time_limit = remaining.mul_f64(EXPLORE_SHARE);
    config.cmpr_cfg.time_limit = remaining.mul_f64(COMPRESS_SHARE);
    config.expl_cfg.separator_config.n_workers = crate::SEARCH_THREADS;
    config.cmpr_cfg.separator_config.n_workers = crate::SEARCH_THREADS;
    // Sparrow panics when it finds no place at all for a part in a strip it
    // shrank. What it had found until then stands.
    let optimized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sparrow::optimizer::optimize(
            instance,
            rng.clone(),
            &mut keeping,
            &mut budget,
            &config.expl_cfg,
            &config.cmpr_cfg,
            Some(&initial),
        )
    }));
    let result = match (optimized, keeping.best) {
        (Ok(result), _) => result.map_err(err)?,
        (Err(_), Some(best)) => best,
        (Err(_), None) => return Ok(layout),
    };
    let candidate = Layout::from_snapshot(&result.layout_snapshot);
    if candidate.is_feasible() && result.strip.width <= fitted { Ok(candidate) } else { Ok(layout) }
}
