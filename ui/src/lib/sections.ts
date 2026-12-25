// Large format: a job longer than the table, cut in sections while the sheet
// is pushed on between them. What the tool on Setup, the card on Run and both
// drawings work out from the job. The server divides it and finds the sheet.
import type { DraftView, Preview, SectionView, SectionsView } from '../api';
import { drawnContours } from './viewer-geometry';
import { boxOf, pathOf, type Box } from './svg';

export type Point = [number, number];

/** How far the crosses' distance may be off before it is worth another look. */
export const DISTANCE_WORTH_A_LOOK = 0.3;

/** How a drawing goes onto the table: as it is, turned, divided, turned and
 *  divided, or not at all. */
export type TableFit = 'fits' | 'turned' | 'divide' | 'turn-divide' | 'too-wide';

/** A drawing is divided along the table's Y only: its X must fit. */
export function tableFit([width, height]: Point, [x, y]: Point): TableFit {
  if (width <= x && height <= y) return 'fits';
  if (height <= x && width <= y) return 'turned';
  if (width <= x) return 'divide';
  return height <= x ? 'turn-divide' : 'too-wide';
}

const drawings = new WeakMap<Preview, Box | null>();
/** The whole drawing's extent, every section of it, without leads. */
export function drawingBox(preview: Preview | null | undefined): Box | null {
  if (!preview) return null;
  let box = drawings.get(preview);
  if (box === undefined) {
    box = boxOf(drawnContours(preview).flatMap((c) => c.paths.filter((p) => p.kind !== 'travel').map((p) => p.points)));
    drawings.set(preview, box);
  }
  return box;
}

/** What a drawing larger than the table needs; null when it fits as it lies. */
export type Outsize = Exclude<TableFit, 'fits'>;
export function outsizeOf(preview: Preview | null | undefined, bed: Box | null): Outsize | null {
  const box = bed && drawingBox(preview);
  const fit = box ? tableFit([box.maxX - box.minX, box.maxY - box.minY], [bed.maxX - bed.minX, bed.maxY - bed.minY]) : 'fits';
  return fit === 'fits' ? null : fit;
}

/** The free strip beside the parts a cross of this size needs: its room to
 *  the sheet's edge (2 mm) and to the next cut (3 mm), as the server places
 *  them, and one more for the cut's own width. */
export const crossRoom = (size = 10): number => size + 6;

/** What the sheet under way needs next. */
export type SectionStep = { kind: 'cut' } | { kind: 'find'; cross: 0 | 1 } | { kind: 'finished' };

/** Nothing for a job that is cut in one piece. */
export function sectionStep(s: SectionsView | null | undefined): SectionStep | null {
  if (!s || s.sections.length < 2) return null;
  if (s.done >= s.sections.length) return { kind: 'finished' };
  if (s.done > 0 && !s.aligned) return { kind: 'find', cross: s.found[0] ? 1 : 0 };
  return { kind: 'cut' };
}

/** The cross the head is at, or nearer to: the one a press takes. */
export function crossAt(s: SectionsView, [x, y]: readonly number[]): 0 | 1 {
  if (!s.targets) return 0;
  const [left, right] = s.targets.map((at) => Math.hypot(at[0] - x!, at[1] - y!));
  return right! < left! ? 1 : 0;
}

/** Whether the head is about at a cross, as when the sheet only needs moving
 *  a little to lie right under it. */
export function atCross(s: SectionsView, [x, y]: readonly number[]): boolean {
  return !!s.targets?.some((at) => Math.hypot(at[0] - x!, at[1] - y!) < 60);
}

/** How far the sheet has to be pushed towards the front before its crosses are
 *  looked for; none once it lies about where they are. */
export const toPush = (s: SectionsView): number => (Math.abs(s.push ?? 0) >= 1 ? s.push! : 0);

/** Where the boundaries lie, measured from the drawing's lower end. */
export const boundariesOf = (sections: SectionView[]): number[] =>
  sections.slice(0, -1).map((section) => section.to - sections[0]!.from);

/** The shortest section one gets by moving a boundary. */
export const SHORTEST = 50;

const clamp = (v: number, low: number, high: number): number => Math.max(low, Math.min(high, v));

/** What moves with a section taken by its number: its two boundaries, and at
 *  an end of the drawing the one it has. */
export const boundariesBeside = (sections: SectionView[], section: number): number[] =>
  [section - 1, section].filter((i) => i >= 0 && i < sections.length - 1);

/** Boundaries moved along by `by`, in the drawing's own Y: one, or both of a
 *  section. None gets shorter than `SHORTEST` or longer than the machine
 *  reaches: the others give way, and it ends where they no longer can. */
export function movedBoundaries(sections: SectionView[], longest: number, moved: number[], by: number): number[] {
  const at = sections.slice(0, -1).map((section) => section.to);
  if (!moved.length) return at;
  const low = sections[0]!.from, high = sections.at(-1)!.to;
  const shortest = Math.min(SHORTEST, ...sections.map((section) => section.to - section.from));
  for (const i of moved) {
    const before = i + 1, behind = at.length - i;
    by = clamp(by, Math.max(low + before * shortest, high - behind * longest) - at[i]!,
      Math.min(low + before * longest, high - behind * shortest) - at[i]!);
  }
  for (const i of moved) at[i]! += by;
  for (let i = moved[0]! - 1; i >= 0; i--) at[i] = clamp(at[i]!, at[i + 1]! - longest, at[i + 1]! - shortest);
  for (let i = moved.at(-1)! + 1; i < at.length; i++) at[i] = clamp(at[i]!, at[i - 1]! + shortest, at[i - 1]! + longest);
  return at;
}

/** Boundaries dragged by `by`: the first of them stops at whole millimetres
 *  from the drawing's lower end, as they are read and typed. */
export function draggedBoundaries(sections: SectionView[], longest: number, moved: number[], by: number): number[] {
  const at = moved.length ? boundariesOf(sections)[moved[0]!]! : 0;
  return movedBoundaries(sections, longest, moved, Math.round(at + by) - at);
}

/** Whether boundaries lie where the sections have them. */
export const sameBoundaries = (sections: SectionView[], at: number[]): boolean =>
  at.every((y, i) => Math.abs(y - (sections[i]?.to ?? Infinity)) < 1e-6);

/** The sections with their boundaries where they are being dragged to. The
 *  crosses go along until the server has placed them anew. */
export function withBoundaries(s: SectionsView, at: number[]): SectionsView {
  if (at.length !== s.sections.length - 1) return s;
  const sections = s.sections.map((section, i) => {
    const to = at[i] ?? section.to, off = to - section.to;
    const along = (mark: Point): Point => [mark[0], mark[1] + off];
    return { ...section, from: at[i - 1] ?? section.from, to, marks: section.marks && ([along(section.marks[0]), along(section.marks[1])] as [Point, Point]) };
  });
  return { ...s, sections };
}

/** The extent of everything cut, crosses included, or nothing while it is not worked out. */
export function sectionsBox(sections: SectionView[]): Box | null {
  return boxOf(sections.flatMap((s) => [...s.paths, ...(s.marks ? [s.marks] : [])]));
}

/** How far from a boundary a cross may lie, as the server has it. */
const MARK_REACH = 60;
/** The strip at a boundary where its crosses can lie, with some sheet beside the work. */
export function crossZone(sections: SectionView[], boundary: number): Box | null {
  const box = sectionsBox(sections), at = sections[boundary]?.to;
  return box && at !== undefined ? { minX: box.minX - 40, maxX: box.maxX + 40, minY: at - MARK_REACH, maxY: at + MARK_REACH } : null;
}

/** What a job cuts, as lines for a small picture: every section of a divided one. */
export function cutLines(draft: DraftView | null | undefined): Point[][] | null {
  const sections = sectionsOf(draft)?.sections ?? [];
  if (sections.length > 1) return sections.flatMap((section) => section.paths);
  return draft?.preview?.contours.flatMap((c) => c.paths.filter((p) => p.kind === 'cut').map((p) => p.points)) ?? null;
}

/** What the other sections cut, as one path each: cut already, and still to come. */
export function otherSections(s: SectionsView): { done: string; ahead: string } {
  const drawn = (keep: (index: number) => boolean) =>
    s.sections.map((section, i) => (keep(i) && i !== s.active ? section.paths.map((p) => pathOf(p, false)).join('') : '')).join('');
  return { done: drawn((i) => i < s.done), ahead: drawn((i) => i >= s.done) };
}

/** How much farther back the right cross lies than the left one, once the
 *  sheet is found: what to push it straight by. Engraved they lie level. */
export const crossesTilt = (s: SectionsView): number | null => (s.aligned && s.targets ? s.targets[1][1] - s.targets[0][1] : null);

/** A cross `size` millimetres wide. */
export const crossPath = ([x, y]: readonly number[], size: number): string =>
  `M${x! - size / 2} ${y}h${size}M${x} ${y! - size / 2}v${size}`;

let last: { job: number; sections: SectionView[] } | null = null;
/** The open job's sections; while the job is worked out anew, those before. */
export function sectionsOf(draft: Pick<DraftView, 'sections' | 'generation' | 'error'> | null | undefined): SectionsView | null {
  const now = draft?.sections ?? null;
  if (!now) return null;
  if (now.sections.length) { last = { job: draft!.generation, sections: now.sections }; return now; }
  return draft!.error === 'preparing geometry' && last?.job === draft!.generation ? { ...now, sections: last.sections } : now;
}
