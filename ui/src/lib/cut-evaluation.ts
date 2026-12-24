// What a calibration coupon's judged cuts suggest for the recipe.
//
// Each test cut gets a cut pattern from a list and a quality from 1 to 10
// (the pattern's default, adjustable). The optimisation uses the quality
// only: along a row of the coupon the energy rises or falls step by step,
// so where the quality peaks is the setting to use, whatever the defects
// are called. The pattern adds what quality cannot say: that a cut did not
// go through at all, and hints at causes outside the test (gas, focus).
import type { CutCouponKind, CutRunView } from '../api';

/** A cut pattern the operator can see on the part. */
export type Pattern = string;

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
  clean: { name: 'Gratfrei', looks: 'Unterkante sauber, feine gleichmäßige Riefen.', quality: 10, hint: '' },
  fine_burr: { name: 'Feiner, spitzer Grat', looks: 'Kleiner scharfer Grat, lässt sich leicht abstreifen.', quality: 7, hint: 'Häufig etwas zu wenig Energie oder zu wenig Gasdruck.' },
  striations: { name: 'Riefen stark nachlaufend', looks: 'Riefen deutlich schräg nach hinten, Kante rau.', quality: 6, hint: 'Typisch für zu schnell bzw. zu wenig Energie.' },
  beaded: { name: 'Kugeliger Grat', looks: 'Runde Perlen an der Unterkante, haften fest.', quality: 5, hint: 'Häufig zu viel Wärme; auch Gasdruck und Fokuslage prüfen.' },
  melted: { name: 'Angeschmolzen / verfärbt', looks: 'Oberkante verrundet, Anlauffarben, Kante verbrannt.', quality: 4, hint: 'Zu viel Energie für diese Geschwindigkeit.' },
  heavy_dross: { name: 'Dicke Schlacke', looks: 'Viel Schlacke unten, schwer zu entfernen, Teil klebt.', quality: 2, hint: 'Grenzbereich: zu wenig Energie, oder Gas und Fokus passen nicht.' },
  fail: { name: 'Nicht durch', looks: 'Schnitt nicht durchgehend, Teil hängt fest.', quality: 0, hint: 'Zu wenig Energie.' },
};

/** The cut patterns in the order the screen offers them. */
export const PATTERN_ORDER: Pattern[] = ['clean', 'fine_burr', 'striations', 'beaded', 'melted', 'heavy_dross', 'fail'];

/** What a pierce looks like, judged at the hole and the short cut after it. */
export const PIERCE_PATTERNS: Record<string, PatternInfo> = {
  clean: { name: 'Sauber durch', looks: 'Kleines rundes Loch, der Strich läuft sauber an.', quality: 10, hint: '' },
  spatter: { name: 'Spritzer oben', looks: 'Spritzer rund um das Loch auf der Oberseite.', quality: 6, hint: 'Häufig zu viel Leistung zu früh oder zu niedrig; Vorwärmen oder mehr Höhe in der ersten Stufe helfen oft.' },
  crater: { name: 'Großer Krater', looks: 'Loch groß oder unrund, Rand aufgeworfen.', quality: 5, hint: 'Zu viel Energie oder zu lange: kürzer oder weniger Duty.' },
  start_dross: { name: 'Anschnitt mit Schlacke', looks: 'Der Strich beginnt mit Grat oder Schlacke.', quality: 6, hint: 'Einstich knapp nicht ganz durch oder Reinigung fehlt.' },
  welded: { name: 'Schlacke unten verschweißt', looks: 'Unten ein Schlackebart, fest am Blech.', quality: 3, hint: 'Grenzbereich: etwas mehr Zeit, oder Reinigung testen.' },
  nozzle: { name: 'Düse verspritzt', looks: 'Spritzer an Düse oder Schutzglas danach.', quality: 2, hint: 'Zu niedrig eingestochen: mehr Höhe in der ersten Stufe oder Vorwärmen.' },
  fail: { name: 'Nicht durch', looks: 'Kein Loch durch, der Strich schneidet nicht durch.', quality: 0, hint: 'Zu wenig Energie.' },
};
const PIERCE_ORDER: Pattern[] = ['clean', 'spatter', 'crater', 'start_dross', 'welded', 'nozzle', 'fail'];

/** What residue cleaning leaves at the pierce. */
export const CLEAN_PATTERNS: Record<string, PatternInfo> = {
  clean: { name: 'Einstich sauber', looks: 'Keine Schlacke am Einstich, Strich läuft sauber an.', quality: 10, hint: '' },
  residue: { name: 'Schlacke-Rest', looks: 'Am Einstich bleibt Schlacke liegen.', quality: 6, hint: 'Reinigung zu schwach, zu hoch oder Radius zu klein.' },
  crater: { name: 'Krater größer geworden', looks: 'Die Reinigung hat das Loch aufgeweitet.', quality: 5, hint: 'Reinigung zu stark oder zu tief.' },
  spatter: { name: 'Spritzer verteilt', looks: 'Spritzer rund um den Einstich verteilt.', quality: 5, hint: 'Zu tief oder zu viel Leistung beim Reinigen.' },
  start_bad: { name: 'Anschnitt schlecht', looks: 'Der Strich läuft trotzdem mit Schlacke an.', quality: 4, hint: 'Der Einstich selbst ist der Engpass: erst den Einstichtest.' },
  fail: { name: 'Nicht durch', looks: 'Der Einstich ist nicht durch.', quality: 0, hint: 'Hat mit der Reinigung nichts zu tun: Einstichtest.' },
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

/**
 * The pierce and cleaning tests' choice: the best rated cell; on a tie the
 * later one, which pierces shorter or with less energy. Null until a cell
 * went through.
 */
export function bestCell(ratings: Array<Rating | null>): number | null {
  let best: number | null = null;
  ratings.forEach((r, i) => {
    if (!r || r.pattern === 'fail') return;
    if (best === null || r.quality >= ratings[best]!.quality) best = i;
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
 * the recipe's own values. Unrated strips count as nothing. Null until a
 * strip cut through.
 */
export function baseChoice(run: CutRunView, ratings: Array<Rating | null>): BaseSuggestion | null {
  const quality = (i: number) => {
    const r = ratings[i];
    return r && r.pattern !== 'fail' ? r.quality : 0;
  };
  let best: { index: number; score: number; distance: number } | null = null;
  run.cells.forEach((cell, index) => {
    const r = ratings[index];
    if (!r || r.pattern === 'fail') return;
    const row = Math.floor(index / GRID), column = index % GRID;
    let sum = 0, count = 0;
    for (let y = row - 1; y <= row + 1; y++) {
      for (let x = column - 1; x <= column + 1; x++) {
        if (y < 0 || y >= GRID || x < 0 || x >= GRID) continue;
        // The strip itself counts double: its own cut matters most.
        const weight = y === row && x === column ? 2 : 1;
        sum += weight * quality(y * GRID + x);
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
 * whatever their energy, points away from duty and speed.
 */
export function hints(ratings: Array<Rating | null>, kind: CutCouponKind = 'rings'): string[] {
  const rated = ratings.filter((r): r is Rating => r !== null && r.pattern !== 'fail');
  if (rated.length < 5) return [];
  if (kind === 'pierce' || kind === 'cleaning' || kind === 'cleaning_spiral') {
    const share = (p: Pattern) => rated.filter((r) => r.pattern === p).length / rated.length;
    const out: string[] = [];
    if (kind === 'pierce' && share('nozzle') + share('spatter') >= 0.6) {
      out.push('Fast überall Spritzer: mit dem Einstichtest für dickes Blech Vorwärmen und größere Höhen probieren.');
    }
    if (!rated.some((r) => r.pattern === 'clean')) {
      out.push('Kein Einstich war sauber: der Vorschlag nimmt den besten, ein zweiter Test nach der Änderung lohnt sich.');
    }
    return out;
  }
  const out: string[] = [];
  const share = (p: Pattern) => rated.filter((r) => r.pattern === p).length / rated.length;
  if (kind !== 'focus' && share('beaded') + share('heavy_dross') >= 0.6) {
    out.push('Fast überall Schlacke oder kugeliger Grat, auch bei wenig Energie: eher Gasdruck, Fokuslage oder Düse prüfen als Duty Cycle.');
  }
  if (kind !== 'focus' && share('fine_burr') >= 0.6) {
    out.push('Fast überall feiner Grat, auch bei viel Energie: Gasdruck erhöhen oder Fokus tiefer legen.');
  }
  if (!rated.some((r) => r.pattern === 'clean')) {
    out.push('Kein Schnitt war gratfrei: der Vorschlag nimmt den besten, ein zweiter Test nach der Änderung lohnt sich.');
  }
  return out;
}
