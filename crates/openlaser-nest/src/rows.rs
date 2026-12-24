// SPDX-License-Identifier: GPL-3.0-or-later

//! Copies of one part in straight rows, the way an operator lays them:
//! side by side as close as their outlines allow, every other one or every
//! other row turned round where that interlocks them, and rows of two
//! orientations where those fill the sheet better. It is exact and takes a
//! moment, so a search only has to beat it.

use crate::outline::{Ring, Turn, area, edges, extent};
use crate::search::MAX_COPIES;

/// Space, in millimetres, kept between regions that would only touch, so a
/// check in single precision finds them apart.
const SLACK: f64 = 0.01;
/// Positions tried along one repeat of a row for the row above it.
const SHIFTS: u32 = 24;
/// Heights tried on either side for the turned copy in an alternating row.
const RAISES: i32 = 6;
/// Blocks of rows kept, the densest first, to combine two of them; fewer
/// when a sheet holds many rows, where a combination hardly gains.
const KEPT: usize = 20;
const KEPT_ROWS: usize = 400;
/// Most copies laid out in two arrangements beside each other; with more,
/// a last column of its own hardly gains.
const BESIDE: usize = 600;
/// What a less regular arrangement must save, as a share of the sheet it
/// takes: a row shifted against the next, copies turned round, a second
/// orientation above the first.
const WORTH: f64 = 0.01;
/// The same for copies lined up by a slanted edge instead of as drawn.
const SLANTED: f64 = 0.03;
/// Turns of a part's first direction; any further one is a slanted edge's.
const STRAIGHT_TURNS: usize = 4;

/// One side of an outline as a function of the height across it: between
/// two neighbouring heights it is straight.
struct Side {
    heights: Vec<f64>,
    /// Its place at the lower and the upper end of each interval.
    ends: Vec<[f64; 2]>,
}

impl Side {
    /// The side furthest out along `axis`, by the other axis: `beyond` tells
    /// whether its first place lies further out than its second.
    fn new(ring: &[[f64; 2]], axis: usize, beyond: fn(&f64, &f64) -> bool) -> Self {
        let other = 1 - axis;
        let mut heights: Vec<f64> = ring.iter().map(|p| p[other]).collect();
        heights.sort_by(f64::total_cmp);
        heights.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        let ends = heights
            .windows(2)
            .map(|h| {
                let middle = f64::midpoint(h[0], h[1]);
                let mut best: Option<(f64, [f64; 2])> = None;
                for (a, b) in edges(ring) {
                    let (low, high) = if a[other] <= b[other] { (a, b) } else { (b, a) };
                    if low[other] > middle || high[other] < middle {
                        continue;
                    }
                    let slope = (high[axis] - low[axis]) / (high[other] - low[other]);
                    let at = |y: f64| low[axis] + slope * (y - low[other]);
                    let x = at(middle);
                    if best.is_none_or(|(old, _)| beyond(&x, &old)) {
                        best = Some((x, [at(h[0]), at(h[1])]));
                    }
                }
                best.map_or([0., 0.], |(_, ends)| ends)
            })
            .collect();
        Self { heights, ends }
    }

    fn at(&self, i: usize, height: f64) -> f64 {
        let (low, high) = (self.heights[i], self.heights[i + 1]);
        let [a, b] = self.ends[i];
        a + (b - a) * ((height - low) / (high - low)).clamp(0., 1.)
    }
}

/// How far after `far` the outline behind `near` starts so that the two
/// only touch, `near` raised by `up`; `None` when they pass each other.
fn clearance(far: &Side, near: &Side, up: f64) -> Option<f64> {
    let (mut i, mut j, mut most) = (0, 0, f64::NEG_INFINITY);
    while i < far.ends.len() && j < near.ends.len() {
        let low = far.heights[i].max(near.heights[j] + up);
        let high = far.heights[i + 1].min(near.heights[j + 1] + up);
        if high - low > 1e-9 {
            for y in [low, high] {
                most = most.max(far.at(i, y) - near.at(j, y - up));
            }
        }
        if far.heights[i + 1] <= near.heights[j + 1] + up { i += 1 } else { j += 1 }
    }
    most.is_finite().then_some(most + SLACK)
}

/// The part's region in one allowed turn, its extent starting at zero.
struct Shape {
    turn: Turn,
    /// What was taken off the turned region to start it at zero.
    low: [f64; 2],
    size: [f64; 2],
    left: Side,
    right: Side,
    bottom: Side,
    top: Side,
    /// The same region half a turn round, where that is allowed.
    turned: Option<usize>,
}

impl Shape {
    fn new(ring: &[[f64; 2]], turn: Turn, turned: Option<usize>) -> Self {
        let mut ring: Ring = ring.iter().map(|p| turn.apply(*p)).collect();
        let [x, y, right, top] = extent(&ring);
        for p in &mut ring {
            *p = [p[0] - x, p[1] - y];
        }
        Self {
            turn,
            low: [x, y],
            size: [right - x, top - y],
            left: Side::new(&ring, 0, f64::lt),
            right: Side::new(&ring, 0, f64::gt),
            bottom: Side::new(&ring, 1, f64::lt),
            top: Side::new(&ring, 1, f64::gt),
            turned,
        }
    }
}

/// A copy in a row: its shape and where its extent starts.
#[derive(Clone, Copy, Debug)]
struct Cell {
    shape: usize,
    x: f64,
    y: f64,
}

/// Copies side by side, the whole group repeated every `pitch`.
#[derive(Clone, Debug)]
struct Row {
    cells: Vec<Cell>,
    pitch: f64,
    height: f64,
}

/// Rows above each other, every second one like the first.
struct Block {
    rows: [Row; 2],
    /// The rise from a first to a second row, and on to the next first.
    up: [f64; 2],
    /// How far second rows start to the right.
    shift: f64,
    /// Area each copy takes.
    share: f64,
    /// How irregular the block looks, as a factor on what it takes.
    odd: f64,
    /// The copies a lane repeats: right end of its first and the step.
    lanes: Vec<Vec<[f64; 2]>>,
}

impl Block {
    fn start(&self, row: usize) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "a few rows on one sheet")]
        let pairs = (row / 2) as f64;
        pairs * (self.up[0] + self.up[1]) + if row % 2 == 1 { self.up[0] } else { 0. }
    }

    /// The height of the first `count` rows together.
    fn height(&self, count: usize) -> f64 {
        (count.saturating_sub(2)..count)
            .map(|row| self.start(row) + self.rows[row % 2].height)
            .fold(0., f64::max)
    }

    /// Rows that fit in `height`.
    fn most(&self, height: f64) -> usize {
        let mut rows = 0;
        while rows < MAX_COPIES && self.height(rows + 1) <= height + 1e-9 {
            rows += 1;
        }
        rows
    }

    fn offset(&self, row: usize) -> f64 {
        if row % 2 == 1 { self.shift } else { 0. }
    }
}

/// One copy of a finished arrangement: its turn, and where the turned
/// region's own coordinates start.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Laid {
    pub(crate) turn: Turn,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// Every way of laying one part in rows on one size of sheet.
pub(crate) struct Rows {
    shapes: Vec<Shape>,
    blocks: Vec<Block>,
    size: [f64; 2],
}

/// Two blocks above each other: how many rows of each.
type Choice = [(usize, usize); 2];

/// Some copies laid out by one choice, and the width they take.
#[derive(Clone, Copy, Debug)]
struct Part {
    choice: usize,
    copies: usize,
    width: f64,
    odd: f64,
}

impl Rows {
    /// Rows for a part's `region` in the allowed `turns` on a usable area of
    /// `size`; `None` when it fits in no turn.
    pub(crate) fn new(region: &[[f64; 2]], turns: &[Turn], size: [f64; 2]) -> Option<Self> {
        // On the very edge a copy would touch it.
        let size = size.map(|side| side - 2. * SLACK);
        let shapes: Vec<Shape> = turns
            .iter()
            .map(|&turn| {
                let round = turns.iter().position(|t| t.same(turn.half()));
                Shape::new(region, turn, round)
            })
            .collect();
        let mut rows = Self { shapes, blocks: Vec::new(), size };
        let taken = area(region).abs();
        let mut blocks: Vec<Block> = Vec::new();
        for at in 0..rows.shapes.len() {
            let shape = &rows.shapes[at];
            if shape.size[0] > size[0] || shape.size[1] > size[1] {
                continue;
            }
            let Some(plain) = rows.plain(at) else { continue };
            blocks.extend(rows.blocks(&plain, &plain));
            if let Some(turned) = shape.turned {
                blocks.extend(rows.plain(turned).iter().flat_map(|o| rows.blocks(&plain, o)));
                // Each pair once: the turned shape would only repeat it.
                if turned > at {
                    for raise in -RAISES..=RAISES {
                        let raise = f64::from(raise) / f64::from(RAISES + 1) * shape.size[1];
                        let Some(pair) = rows.pair(at, turned, raise) else { continue };
                        // Loosely fitting pairs only cost time further on.
                        let each = pair.pitch * pair.height / 2.;
                        if pair.height <= size[1]
                            && each < plain.pitch * plain.height * (1. - WORTH)
                        {
                            blocks.extend(rows.blocks(&pair, &pair));
                        }
                    }
                }
            }
        }
        // Less than the part's own area would mean copies on top of each other.
        blocks.retain(|block| block.share >= taken * 0.99);
        blocks.sort_by(|a, b| (a.share * a.odd).total_cmp(&(b.share * b.odd)));
        let most = blocks.iter().map(|block| block.most(size[1])).max().unwrap_or(0);
        // Beside the densest, plain rows stay: a few copies lie best in them.
        let mut dense = (KEPT_ROWS / most.max(1)).clamp(4, KEPT);
        blocks.retain(|block| {
            let kept = dense > 0;
            dense = dense.saturating_sub(1);
            kept || block.odd <= 1.
        });
        for block in &mut blocks {
            let count = block.most(size[1]);
            block.lanes = (0..count)
                .map(|row| {
                    let from = block.offset(row);
                    let row = &block.rows[row % 2];
                    row.cells
                        .iter()
                        .map(|cell| [from + cell.x + rows.shapes[cell.shape].size[0], row.pitch])
                        .collect()
                })
                .collect();
        }
        rows.blocks = blocks;
        (!rows.blocks.is_empty()).then_some(rows)
    }

    /// Copies of one shape, each as close to the last as it goes.
    fn plain(&self, shape: usize) -> Option<Row> {
        let s = &self.shapes[shape];
        let pitch = clearance(&s.right, &s.left, 0.)?;
        Some(Row { cells: vec![Cell { shape, x: 0., y: 0. }], pitch, height: s.size[1] })
    }

    /// Copies alternately upright and turned, the turned ones `raise` higher.
    fn pair(&self, upright: usize, turned: usize, raise: f64) -> Option<Row> {
        let (a, b) = (&self.shapes[upright], &self.shapes[turned]);
        let to = clearance(&a.right, &b.left, raise)?;
        let back = clearance(&b.right, &a.left, -raise)?;
        let own = clearance(&a.right, &a.left, 0.)?.max(clearance(&b.right, &b.left, 0.)?);
        let pitch = (to + back).max(own);
        let (low, start) = (raise.min(0.), to.min(0.));
        let cells = vec![
            Cell { shape: upright, x: -start, y: -low },
            Cell { shape: turned, x: to - start, y: raise - low },
        ];
        let height = (a.size[1] - low).max(b.size[1] + raise - low);
        (pitch > 0.).then_some(Row { cells, pitch, height })
    }

    /// How far above `lower` the row `upper` starts, `shift` to the right.
    fn rise(&self, lower: &Row, upper: &Row, shift: f64) -> f64 {
        let mut rise = 0f64;
        for a in &lower.cells {
            for b in &upper.cells {
                let (below, above) = (&self.shapes[a.shape], &self.shapes[b.shape]);
                let mut side = b.x + shift - a.x;
                side -= ((side + above.size[0]) / lower.pitch).floor() * lower.pitch;
                while side < below.size[0] {
                    if let Some(up) = clearance(&below.top, &above.bottom, side) {
                        rise = rise.max(up + a.y - b.y);
                    }
                    side += lower.pitch;
                }
            }
        }
        rise
    }

    /// The two rows stacked in turn: level, and shifted against each other
    /// where that brings them closer.
    fn blocks(&self, first: &Row, second: &Row) -> impl Iterator<Item = Block> {
        [false, true].into_iter().filter_map(move |shifted| self.block(first, second, shifted))
    }

    fn block(&self, first: &Row, second: &Row, shifted: bool) -> Option<Block> {
        let pitch = first.pitch;
        let same = self.rise(first, first, 0.);
        let up = |shift: f64| {
            let to = self.rise(first, second, shift);
            [to, self.rise(second, first, -shift).max(same - to)]
        };
        let sum = |shift: f64| up(shift).iter().sum::<f64>();
        let level = sum(0.);
        let step = pitch / f64::from(SHIFTS);
        let (mut shift, mut least) = (0., level * (1. - WORTH));
        if shifted {
            for k in 1..SHIFTS {
                let tried = f64::from(k) * step;
                let total = sum(tried);
                if total < least - 1e-9 {
                    (shift, least) = (tried, total);
                }
            }
            if shift <= 0. {
                return None;
            }
            let mut step = step / 2.;
            while step > 0.02 {
                for tried in [shift - step, shift + step] {
                    let total = sum(tried);
                    if total < least - 1e-9 {
                        (shift, least) = (tried, total);
                    }
                }
                step /= 2.;
            }
        }
        let up = up(shift);
        #[allow(clippy::cast_precision_loss, reason = "one or two copies in a repeat")]
        let copies = (first.cells.len() + second.cells.len()) as f64;
        let share = pitch * (up[0] + up[1]) / copies;
        let turned = first.cells.len() > 1 || first.cells[0].shape != second.cells[0].shape;
        let slanted = first.cells[0].shape >= STRAIGHT_TURNS;
        let odd = 1.
            + if turned { WORTH } else { 0. }
            + if shift > 0. { WORTH } else { 0. }
            + if slanted { SLANTED } else { 0. };
        (up[0] > 0. && up[1] > 0. && share.is_finite()).then(|| Block {
            rows: [first.clone(), second.clone()],
            up,
            shift: shift.rem_euclid(pitch),
            share,
            odd,
            lanes: Vec::new(),
        })
    }

    /// Copies of a choice whose right end stays within `width`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a finite, non-negative count of copies in one row"
    )]
    fn count(&self, choice: &Choice, width: f64) -> usize {
        self.lanes(choice)
            .filter(|lane| lane[0] <= width + 1e-9)
            .map(|lane| ((width - lane[0]) / lane[1] + 1e-9).floor() as usize + 1)
            .sum()
    }

    fn lanes(&self, choice: &Choice) -> impl Iterator<Item = &[f64; 2]> {
        choice
            .iter()
            .flat_map(|&(block, rows)| self.blocks[block].lanes[..rows].iter().flatten())
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// The least width that holds `copies` of a choice, if the sheet does.
    fn width(&self, choice: &Choice, copies: usize) -> Option<f64> {
        let (mut low, mut high) = (0., self.size[0]);
        if self.count(choice, high) < copies {
            return None;
        }
        while high - low > 1e-4 {
            let middle = f64::midpoint(low, high);
            if self.count(choice, middle) >= copies { high = middle } else { low = middle }
        }
        Some(high)
    }

    /// For every number of copies up to `most`, the least width that holds
    /// them, once by width alone and once weighed by how regular it looks.
    fn widths(&self, choices: &[Choice], most: usize) -> [Vec<Part>; 2] {
        let none = Part { choice: usize::MAX, copies: 0, width: f64::INFINITY, odd: 1. };
        let mut least = [vec![none; most], vec![none; most]];
        for (at, choice) in choices.iter().enumerate() {
            let held = self.count(choice, self.size[0]).min(most);
            let Some(width) = self.width(choice, held).filter(|_| held > 0) else { continue };
            let mut ends: Vec<f64> = self
                .lanes(choice)
                .flat_map(|&[first, step]| {
                    std::iter::successors(Some(first), move |x| Some(x + step))
                        .take_while(|x| *x <= width + 1e-9)
                })
                .collect();
            ends.sort_by(f64::total_cmp);
            let odd = self.odd(choice);
            for (n, &width) in ends.iter().take(held).enumerate() {
                let part = Part { choice: at, copies: n + 1, width, odd };
                if width < least[0][n].width - 1e-6 {
                    least[0][n] = part;
                }
                if width * odd < least[1][n].width * least[1][n].odd - 1e-6 {
                    least[1][n] = part;
                }
            }
        }
        least
    }

    /// Every pair of blocks and how the height divides between them.
    fn choices(&self) -> impl Iterator<Item = Choice> + '_ {
        self.blocks.iter().enumerate().flat_map(move |(a, lower)| {
            (1..=lower.lanes.len()).flat_map(move |rows| {
                let left = self.size[1] - lower.height(rows) - SLACK;
                std::iter::once([(a, rows), (a, 0)]).chain(
                    self.blocks.iter().enumerate().filter(move |(b, _)| *b != a).filter_map(
                        move |(b, upper)| {
                            let more = upper.most(left).min(upper.lanes.len());
                            (more > 0).then_some([(a, rows), (b, more)])
                        },
                    ),
                )
            })
        })
    }

    /// Most copies one sheet holds.
    pub(crate) fn full(&self) -> Option<Vec<Laid>> {
        let choices: Vec<Choice> = self.choices().collect();
        let most = choices.iter().map(|choice| self.count(choice, self.size[0])).max()?;
        // Another block beside the first may take a few more.
        let more = if most < BESIDE { most + most / 4 + 1 } else { most };
        let least = self.widths(&choices, more);
        (most..=more).rev().find_map(|copies| self.lay(&choices, &least, copies))
    }

    /// How irregular a choice looks, as a factor on the width it takes.
    fn odd(&self, [lower, upper]: &Choice) -> f64 {
        let odd = self.blocks[lower.0].odd;
        if upper.1 > 0 { odd.max(self.blocks[upper.0].odd) + WORTH } else { odd }
    }

    /// `copies` on one sheet, taking the least of its width.
    pub(crate) fn plan(&self, copies: usize) -> Option<Vec<Laid>> {
        let choices: Vec<Choice> = self.choices().collect();
        let least = self.widths(&choices, copies);
        self.lay(&choices, &least, copies)
    }

    /// The best way for `copies` in one arrangement, or in two beside each
    /// other: whole columns and a last one turned to fit, say.
    fn lay(&self, choices: &[Choice], least: &[Vec<Part>; 2], copies: usize) -> Option<Vec<Laid>> {
        let mut best: Option<(f64, Part, Option<Part>)> = None;
        for least in least {
            let first = if copies > BESIDE { copies } else { 1 };
            for n in first..=copies {
                let one = least[n - 1];
                let two = (n < copies).then(|| least[copies - n - 1]);
                let (width, odd) = match two {
                    None => (one.width, one.odd),
                    Some(two) if two.choice != one.choice => {
                        (one.width + SLACK + two.width, one.odd.max(two.odd) + WORTH)
                    }
                    Some(_) => continue,
                };
                if width <= self.size[0] + 1e-6
                    && best.is_none_or(|(cost, ..)| width * odd < cost - 1e-6)
                {
                    best = Some((width * odd, one, two));
                }
            }
        }
        // The larger block first: the offcut beside the other stays whole.
        let (_, one, two) = best?;
        let (first, second) = match two {
            Some(two) if two.copies > one.copies => (two, Some(one)),
            _ => (one, two),
        };
        let mut laid = self.set(&choices[first.choice], first, 0.);
        if let Some(second) = second {
            laid.extend(self.set(&choices[second.choice], second, first.width + SLACK));
        }
        (laid.len() == copies).then_some(laid)
    }

    /// The copies of one arrangement, `start` from the sheet's edge.
    fn set(&self, choice: &Choice, part: Part, start: f64) -> Vec<Laid> {
        let mut laid = Vec::new();
        let mut from = 0.;
        for &(block, rows) in choice {
            let block = &self.blocks[block];
            for at in 0..rows {
                let row = &block.rows[at % 2];
                for cell in &row.cells {
                    let shape = &self.shapes[cell.shape];
                    let mut x = block.offset(at) + cell.x;
                    let y = from + block.start(at) + cell.y;
                    while x + shape.size[0] <= part.width + 1e-6 {
                        let copy = Laid {
                            turn: shape.turn,
                            x: start + x - shape.low[0] + SLACK,
                            y: y - shape.low[1] + SLACK,
                        };
                        laid.push(([x, y, x + shape.size[0]], copy));
                        x += row.pitch;
                    }
                }
            }
            from += block.height(rows) + SLACK;
        }
        // More fit than wanted: leave out the furthest right, topmost first.
        laid.sort_by(|(a, _), (b, _)| a[2].total_cmp(&b[2]).then(a[1].total_cmp(&b[1])));
        laid.truncate(part.copies);
        laid.sort_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        laid.into_iter().map(|(_, copy)| copy).collect()
    }
}
