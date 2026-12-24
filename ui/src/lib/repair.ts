// Repairing a drawing, wherever it is: the open sketch, a part, or a part of
// the open job. The server works out the repair; this puts what it did into
// words and says where on the drawing to look.
import type { Contour, RepairView } from '../api';
import { t } from '../i18n/index';
import { endOf, startOf } from './svg';
import { quantity } from './units.svelte';

export interface RepairOptions {
  /** How far smoothing may leave the drawn lines, in mm: 0 for none, absent
   *  for what suits the drawing. */
  smoothing?: number;
  /** Whether wide gaps are closed too. */
  wide?: boolean;
}

/** A drawing the repair window works on. */
export interface Repairable {
  /** The drawing as it is. */
  contours: Contour[];
  /** What repairing it this way does. */
  ask(options: RepairOptions): Promise<RepairView>;
  /** What can be done with the result; the last is what is usually meant. */
  ways: { label: string; run(view: RepairView, options: RepairOptions): Promise<void> }[];
  /** Those of its contours that are one curve, only written as short lines. */
  exact?: readonly number[];
  /** Whether dimensions and constraints hang on its lines. */
  related?: boolean;
}

/** How many lines, arcs and curves the drawing has before and after. */
export function counted({ contours, exact = [] }: Pick<Repairable, 'contours' | 'exact'>, view: RepairView): [number, number] {
  const single = new Set(exact), size = (at: number): number => (single.has(at) ? 1 : contours[at]?.curves.length ?? 0);
  const before = contours.reduce((n, _, at) => n + size(at), 0);
  return [before, before - view.removed.reduce((n, at) => n + size(at), 0) + view.added.reduce((n, c) => n + c.curves.length, 0)];
}

export const changes = (view: RepairView): boolean => view.removed.length > 0 || view.added.length > 0;

/** How strongly to smooth, by what suits the drawing. */
export type Strength = 'off' | 'fine' | 'fit' | 'strong';
export const strengthOf = (strength: Strength, suggested: number): number =>
  strength === 'off' ? 0 : strength === 'fine' ? suggested / 2 : strength === 'fit' ? suggested : Math.max(1.5 * suggested, 0.1);

const mm = (value: number): string => quantity(value, 'mm', value < 0.1 ? 3 : 2);
export const widest = (gaps: readonly { size: number }[]): string => mm(Math.max(...gaps.map((gap) => gap.size)));

/** From this many lines and arcs on, a drawing is slow to edit. */
const MANY = 150;

/** Why a drawing is worth repairing, in words; null when it is fine as it is. */
export function worthwhile(drawing: Pick<Repairable, 'contours' | 'exact'>, view: RepairView): string | null {
  const [before, after] = counted(drawing, view);
  if (before >= MANY && after <= before * 0.6) return t('This drawing is made of {0} short strokes. Repaired, it is {1} clean lines and arcs.', before, after);
  return view.gaps.length || view.wide.length || view.duplicates.length || view.split || view.unresolved.length
    ? t('This drawing has gaps, lines drawn twice or lines that cross. They can be repaired.') : null;
}

/** What was done, a line for each kind of repair. */
export function done(drawing: Pick<Repairable, 'contours' | 'exact'>, view: RepairView): string[] {
  const { smoothed, gaps, duplicates, split, specks } = view;
  const [before, after] = counted(drawing, view);
  return [
    smoothed === 1 ? t('1 jagged contour smoothed') : smoothed ? t('{0} jagged contours smoothed', smoothed) : '',
    smoothed ? t('{0} strokes became {1} lines and arcs', before, after) : '',
    gaps.length === 1 ? t('1 gap closed ({0})', widest(gaps)) : gaps.length ? t('{0} gaps closed (up to {1})', gaps.length, widest(gaps)) : '',
    duplicates.length === 1 ? t('1 line drawn twice removed') : duplicates.length ? t('{0} lines drawn twice removed', duplicates.length) : '',
    split === 1 ? t('1 contour crossing itself taken apart') : split ? t('{0} contours crossing themselves taken apart', split) : '',
    specks.length === 1 ? t('1 tiny loop removed ({0})', widest(specks)) : specks.length ? t('{0} tiny loops removed (up to {1})', specks.length, widest(specks)) : '',
  ].filter(Boolean);
}

/** Whether a contour's ends do not meet. */
export function isOpen(contour: Contour): boolean {
  const first = contour.curves[0], last = contour.curves.at(-1);
  if (!first || !last) return false;
  const a = startOf(first), b = endOf(last);
  return Math.hypot(a.x - b.x, a.y - b.y) > 1e-3;
}

/** Where the repair shows best: at the widest gap closed or, when lines were
 *  smoothed, where most of the strokes that went lie within `span` mm. */
export function tellingSpot(contours: readonly Contour[], view: RepairView, span: number): { x: number; y: number } | null {
  if (!view.smoothed) {
    const marks = [...view.gaps, ...view.duplicates, ...view.wide];
    if (marks.length) return marks.reduce((a, b) => (b.size > a.size ? b : a)).at;
  }
  const joints = view.removed.flatMap((i) => contours[i]?.curves.map(startOf) ?? []);
  const cells = new Map<string, { n: number; x: number; y: number }>();
  for (const p of joints) {
    const key = `${Math.floor(p.x / span)},${Math.floor(p.y / span)}`;
    const cell = cells.get(key) ?? { n: 0, x: 0, y: 0 };
    cells.set(key, { n: cell.n + 1, x: cell.x + p.x, y: cell.y + p.y });
  }
  const best = [...cells.values()].reduce<{ n: number; x: number; y: number } | null>((a, b) => (!a || b.n > a.n ? b : a), null);
  if (!best) return null;
  // A joint near the middle of the fullest square: there is a line there.
  const middle = { x: best.x / best.n, y: best.y / best.n };
  return joints.reduce((a, b) => (Math.hypot(b.x - middle.x, b.y - middle.y) < Math.hypot(a.x - middle.x, a.y - middle.y) ? b : a));
}
