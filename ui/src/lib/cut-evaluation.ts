// What a calibration coupon's judged cuts suggest for the recipe.
//
// Each test cut gets a cut pattern from a list and a quality from 1 to 10
// (the pattern's default, adjustable). The optimisation uses the quality
// only: along a row of the coupon the energy rises or falls step by step,
// so where the quality peaks is the setting to use, whatever the defects
// are called. The pattern adds what quality cannot say: that a cut did not
// go through at all, and hints at causes outside the test (gas, focus).
import type { CutCellView, CutCouponKind, CutRunView } from '../api';

/** A cut pattern the operator can see on the part. */
export type Pattern = string;

/** The texts are keys: the screen shows them in the operator's language. */
export type PatternInfo = {
  /** Shown on the button. */
  name: string;
  /** What it looks like. */
  looks: string;
  /** The quality it starts with. */
  quality: number;
  /** Causes worth checking besides the energy. */
  hint: string;
};

/** The cut patterns, from best to worst. The causes are the common ones, not certain. */
export const PATTERNS: Record<string, PatternInfo> = {
  clean: { name: 'Burr-free', looks: 'Clean lower edge, fine even striations.', quality: 10, hint: '' },
  fine_burr: { name: 'Fine, sharp burr', looks: 'A small sharp burr that wipes off easily.', quality: 7, hint: 'Often a little too little energy or gas pressure.' },
  striations: { name: 'Striations trailing far back', looks: 'Striations slant clearly backwards, rough edge.', quality: 6, hint: 'Typical of too much speed or too little energy.' },
  beaded: { name: 'Beaded burr', looks: 'Round beads along the lower edge, stuck fast.', quality: 5, hint: 'Often too much heat; check gas pressure and focus as well.' },
  melted: { name: 'Melted or discoloured', looks: 'Rounded upper edge, heat tint, burnt edge.', quality: 4, hint: 'Too much energy for this speed.' },
  heavy_dross: { name: 'Heavy dross', looks: 'A lot of dross underneath, hard to remove; the part sticks.', quality: 2, hint: 'At the limit: too little energy, or gas and focus are off.' },
  fail: { name: 'Not through', looks: 'The cut is not continuous; the part hangs on.', quality: 0, hint: 'Too little energy.' },
};

/** The cut patterns in the order the screen offers them. */
export const PATTERN_ORDER: Pattern[] = ['clean', 'fine_burr', 'striations', 'beaded', 'melted', 'heavy_dross', 'fail'];

/** What a pierce looks like, judged at the hole and the short cut after it. */
export const PIERCE_PATTERNS: Record<string, PatternInfo> = {
  clean: { name: 'Clean through', looks: 'A small round hole; the cut starts cleanly.', quality: 10, hint: '' },
  spatter: { name: 'Spatter on top', looks: 'Spatter around the hole on the upper side.', quality: 6, hint: 'Often too much power too early or too low; preheating or more height in the first stage often helps.' },
  crater: { name: 'Large crater', looks: 'A large or uneven hole with a raised rim.', quality: 5, hint: 'Too much energy or too long: pierce shorter or with less duty.' },
  start_dross: { name: 'Cut starts with dross', looks: 'The cut begins with burr or dross.', quality: 6, hint: 'The pierce is not quite through, or cleaning is missing.' },
  welded: { name: 'Dross welded on below', looks: 'A beard of dross underneath, fast to the sheet.', quality: 3, hint: 'At the limit: a little more time, or test the cleaning.' },
  nozzle: { name: 'Spatter on the nozzle', looks: 'Spatter on the nozzle or the protective window afterwards.', quality: 2, hint: 'Pierced too low: more height in the first stage, or preheat.' },
  fail: { name: 'Not through', looks: 'No hole goes through; the cut does not either.', quality: 0, hint: 'Too little energy.' },
};
const PIERCE_ORDER: Pattern[] = ['clean', 'spatter', 'crater', 'start_dross', 'welded', 'nozzle', 'fail'];

/** What residue cleaning leaves at the pierce. */
export const CLEAN_PATTERNS: Record<string, PatternInfo> = {
  clean: { name: 'Clean pierce', looks: 'No dross at the pierce; the cut starts cleanly.', quality: 10, hint: '' },
  residue: { name: 'Dross left over', looks: 'Dross stays at the pierce.', quality: 6, hint: 'Cleaning too weak, too high, or its radius too small.' },
  crater: { name: 'Crater grown', looks: 'Cleaning has widened the hole.', quality: 5, hint: 'Cleaning too strong or too low.' },
  spatter: { name: 'Spatter spread', looks: 'Spatter spread around the pierce.', quality: 5, hint: 'Too low, or too much power while cleaning.' },
  start_bad: { name: 'Poor start of the cut', looks: 'The cut still starts with dross.', quality: 4, hint: 'The pierce itself is the bottleneck: run the pierce test first.' },
  fail: { name: 'Not through', looks: 'The pierce is not through.', quality: 0, hint: 'Nothing to do with the cleaning: run the pierce test.' },
};
const CLEAN_ORDER: Pattern[] = ['clean', 'residue', 'crater', 'spatter', 'start_bad', 'fail'];

/** The patterns a test offers, and their order. */
export function patternsFor(kind: CutCouponKind): { info: Record<string, PatternInfo>; order: Pattern[] } {
  if (kind === 'pierce') return { info: PIERCE_PATTERNS, order: PIERCE_ORDER };
  if (kind === 'cleaning' || kind === 'cleaning_spiral') return { info: CLEAN_PATTERNS, order: CLEAN_ORDER };
  return { info: PATTERNS, order: PATTERN_ORDER };
}

/** How one test cut came out. */
export type Rating = { pattern: Pattern; quality: number };

/** Cells to a row and a column. */
export const GRID = 5;

/** The ratings a run starts with: every skipped cut did not go through. */
export function initialRatings(run: CutRunView): Array<Rating | null> {
  return run.cells.map((_, i) => (run.skipped.includes(i) ? { pattern: 'fail', quality: 0 } : null));
}

/** A rating from a pattern, with its default quality. */
export function rate(pattern: Pattern, kind: CutCouponKind = 'rings'): Rating {
  return { pattern, quality: patternsFor(kind).info[pattern]?.quality ?? 0 };
}

/** The time a pierce or cleaning cell takes, then its power: both only to
 *  compare cells of one coupon. A cell without cleaning takes none. */
function effort(changes: Record<string, string | undefined>): [number, number] {
  const n = (key: string) => Number(changes[key]) || 0;
  if (changes['CleanResidue_Enable'] === '0') return [0, 0];
  if (changes['CleanResidue_Enable']) return [n('CleanResidue_SpiralTimes') * n('CleanResidue_WorkR'), n('CleanResidue_Power')];
  let time = 0, power = n('SmoothPierceDrillPower');
  for (let bank = 0; bank < 5; bank++) {
    // The three names of a stage's duration hold one value.
    time += Math.max(...['DrillDelay', 'GradualTime', 'FocusGradualTime'].map((name) => n(`${name}${bank}`))) + n(`BeforeLaserOffDelay${bank}`);
    power += n(`DrillPower${bank}`);
  }
  return [time, power];
}

/**
 * The pierce and cleaning tests' choice: the best rated cell; on a tie the
 * one that takes less time, then less power, then the later one. Null until
 * a cell went through.
 */
export function bestCell(ratings: Array<Rating | null>, cells: Array<Pick<CutCellView, 'changes'>> = []): number | null {
  let best: number | null = null;
  const better = (i: number, than: number) => {
    const quality = ratings[i]!.quality - ratings[than]!.quality;
    if (quality !== 0) return quality > 0;
    const [time, power] = effort(cells[i]?.changes ?? {});
    const [bestTime, bestPower] = effort(cells[than]?.changes ?? {});
    return time !== bestTime ? time < bestTime : power <= bestPower;
  };
  ratings.forEach((r, i) => {
    if (r && r.pattern !== 'fail' && (best === null || better(i, best))) best = i;
  });
  return best;
}

/**
 * Where along one row the quality peaks, as a value on `xs` (the row's
 * duty in % of the recipe's): the best rated cut, moved toward its better
 * neighbour by a parabola through the three, never past a neighbour and
 * never toward one that did not go through. Null when nothing in the row
 * cut through.
 */
export function peak(xs: number[], ratings: Array<Rating | null>): number | null {
  let best = -1;
  ratings.forEach((r, i) => {
    if (r && r.pattern !== 'fail' && (best < 0 || r.quality > ratings[best]!.quality)) best = i;
  });
  if (best < 0) return null;
  const q = (i: number) => {
    const r = ratings[i];
    return r && r.pattern !== 'fail' ? r.quality : null;
  };
  const [left, right] = [best - 1, best + 1];
  const ql = left >= 0 ? q(left) : null, qr = right < xs.length ? q(right) : null;
  if (ql === null || qr === null) return xs[best]!;
  const denominator = ql - 2 * q(best)! + qr;
  if (denominator >= 0) return xs[best]!;
  // Vertex of the parabola through three equally spaced points, as a step
  // fraction toward the right neighbour; the steps are not equal in duty,
  // so it moves along the nearer side's spacing.
  const t = 0.5 * (ql - qr) / denominator;
  const toward = t > 0 ? right : left;
  return xs[best]! + Math.min(0.5, Math.abs(t)) * (xs[toward]! - xs[best]!);
}

export type RowResult = { speed: number; duty: number | null };

export type CurveSuggestion = {
  /** Duty curve nodes for `PWMCurveNodes`: speed % and duty %, pairs. */
  nodes: string;
  /** Per ring size: the speed and the best duty in % of the recipe's, or null when nothing cut through. */
  rows: RowResult[];
};

/**
 * The ring test's duty curve: per ring size (speed), where the quality
 * peaks; never falling as the speed rises and 100 % at full speed. Null
 * until a ring is rated.
 */
export function ringCurve(run: CutRunView, ratings: Array<Rating | null>): CurveSuggestion | null {
  const rows: RowResult[] = [];
  for (let row = 0; row * GRID < run.cells.length; row++) {
    const cells = run.cells.slice(row * GRID, row * GRID + GRID);
    const rated = ratings.slice(row * GRID, row * GRID + GRID);
    rows.push({ speed: cells[0]!.speed_percent, duty: peak(cells.map((c) => c.duty_percent), rated) });
  }
  if (rows.every((r) => r.duty === null)) return null;
  const points: Array<[number, number]> = [];
  let floor = 0;
  for (const r of rows) {
    if (r.duty === null || r.speed >= 100) continue;
    const duty = Math.max(floor, Math.min(100, Math.round(r.duty)));
    floor = duty;
    points.push([Math.round(r.speed), duty]);
  }
  const start = points.length ? points[0]![1] : 100;
  const nodes: Array<[number, number]> = [[0, start], ...points.filter(([x]) => x > 0), [100, 100]];
  return { nodes: nodes.map(([x, y]) => `${x},${y}`).join(','), rows };
}

export type BaseSuggestion = { index: number; duty: number; peak: number };

/**
 * The base test's choice: the strip whose neighbourhood rates best, so a
 * little drift in sheet or nozzle still cuts well; on a tie the one nearest
 * the recipe's own values. Only strips at most one point below the best are
 * proposed: good neighbours do not make up for a burr. A neighbour nobody
 * judged, or beyond the edge, counts like the average of those judged, as
 * nothing is known of it.
 * Null until a strip cut through.
 */
export function baseChoice(run: CutRunView, ratings: Array<Rating | null>): BaseSuggestion | null {
  const judged = ratings.filter((r) => r !== null).map((r) => (r.pattern === 'fail' ? 0 : r.quality));
  const average = judged.reduce((a, b) => a + b, 0) / Math.max(1, judged.length), top = Math.max(0, ...judged);
  const quality = (i: number) => {
    const r = ratings[i];
    return !r ? average : r.pattern === 'fail' ? 0 : r.quality;
  };
  let best: { index: number; score: number; distance: number } | null = null;
  run.cells.forEach((cell, index) => {
    const r = ratings[index];
    if (!r || r.pattern === 'fail' || r.quality < top - 1) return;
    const row = Math.floor(index / GRID), column = index % GRID;
    let sum = 0, count = 0;
    for (let y = row - 1; y <= row + 1; y++) {
      for (let x = column - 1; x <= column + 1; x++) {
        const outside = y < 0 || y >= GRID || x < 0 || x >= GRID;
        // The strip itself counts double: its own cut matters most.
        const weight = y === row && x === column ? 2 : 1;
        sum += weight * (outside ? average : quality(y * GRID + x));
        count += weight;
      }
    }
    const score = sum / count;
    // On a tie the setting nearer the recipe: by value, or for the focus
    // test, whose cells all run the recipe's duty, by place in the grid.
    const middle = (GRID - 1) / 2;
    const distance = run.kind === 'focus'
      ? Math.abs(row - middle) + Math.abs(column - middle)
      : Math.abs(cell.duty_percent - 100) + Math.abs((cell.peak_percent ?? 100) - 100);
    if (!best || score > best.score + 1e-9 || (Math.abs(score - best.score) <= 1e-9 && distance < best.distance)) {
      best = { index, score, distance };
    }
  });
  if (!best) return null;
  const index = (best as { index: number }).index;
  const cell = run.cells[index]!;
  return { index, duty: cell.duty, peak: cell.peak ?? 0 };
}

/**
 * Hints from the patterns as a whole: a defect that shows on most cuts,
 * whatever their energy, points away from duty and speed. Keys, like the
 * patterns' texts.
 */
export function hints(ratings: Array<Rating | null>, kind: CutCouponKind = 'rings'): string[] {
  const rated = ratings.filter((r): r is Rating => r !== null && r.pattern !== 'fail');
  if (rated.length < 5) return [];
  if (kind === 'pierce' || kind === 'cleaning' || kind === 'cleaning_spiral') {
    const share = (p: Pattern) => rated.filter((r) => r.pattern === p).length / rated.length;
    const out: string[] = [];
    if (kind === 'pierce' && share('nozzle') + share('spatter') >= 0.6) {
      out.push('Spatter almost everywhere: try preheating and greater heights with the pierce test for thick plate.');
    }
    if (!rated.some((r) => r.pattern === 'clean')) {
      out.push('No pierce was clean: the suggestion takes the best one; a second test after the change is worth it.');
    }
    return out;
  }
  const out: string[] = [];
  const share = (p: Pattern) => rated.filter((r) => r.pattern === p).length / rated.length;
  if (kind !== 'focus' && share('beaded') + share('heavy_dross') >= 0.6) {
    out.push('Dross or beads almost everywhere, even with little energy: check gas pressure, focus or nozzle rather than the duty cycle.');
  }
  if (kind !== 'focus' && share('fine_burr') >= 0.6) {
    out.push('A fine burr almost everywhere, even with much energy: raise the gas pressure or lower the focus.');
  }
  if (!rated.some((r) => r.pattern === 'clean')) {
    out.push('No cut was free of burr: the suggestion takes the best one; a second test after the change is worth it.');
  }
  return out;
}
