// Which contours of a part were deleted in Setup, and which lines of its
// sketch draw them.
import type { DraftView } from '../api';
import { fromDrawing, type SourceDrawing } from '../sketch/from-drawing';
import { dist, nearest, polar, shapeOf, sweep, type Shape, type Vec } from '../sketch/geometry';
import type { Id, Sketch } from '../sketch/model';

/** So far the job's drawing may lie from the sketch, in mm: it was cleaned. */
const SAME = 0.05;

/** The contours of the job's part `id` that no copy has on the sheet any
 *  more, by their number in the part. None while nothing of it lies there,
 *  or with several sheets: the others may still have them. */
export function takenOff(draft: DraftView, id: string): number[] {
  const part = draft.parts.find((p) => p.id === id);
  if (!part || (draft.sheets?.pages.length ?? 0) > 1) return [];
  const there = new Set(draft.placed.map((p) => p.source));
  const stock = draft.nesting?.stock;
  if (stock?.kind === 'outline') there.add(stock.contour.source);
  const gone = Array.from({ length: part.contours }, (_, i) => i).filter((i) => !there.has(part.first + i));
  return gone.length < part.contours ? gone : [];
}

/** Places along a shape that together tell it from any other. */
function along(shape: Shape): Vec[] {
  const at = [0.1, 0.35, 0.6, 0.85];
  if (shape.kind === 'line') return at.map((k) => ({ x: shape.a.x + (shape.b.x - shape.a.x) * k, y: shape.a.y + (shape.b.y - shape.a.y) * k }));
  if (shape.kind === 'poly') return at.map((k) => shape.pts[Math.round(k * (shape.pts.length - 1))]!);
  const [from, full] = shape.kind === 'circle' ? [0, 2 * Math.PI] : [shape.start, sweep(shape.start, shape.end)];
  return at.map((k) => polar(shape.c, shape.r, from + full * k));
}

/** The curves of `sketch` that draw the contours `gone` of `drawing`. */
export function curvesOf(sketch: Sketch, drawing: SourceDrawing, gone: readonly number[]): Id[] {
  const meant = new Set(gone);
  const shapes = (off: boolean): Shape[] => {
    const part = fromDrawing({ contours: drawing.contours.filter((_, i) => meant.has(i) === off) });
    return part.entities.map((e) => shapeOf(part, e));
  };
  const off = shapes(true);
  let on: Shape[] | null = null;
  const away = (from: Shape[], p: Vec): number => from.reduce((d, s) => Math.min(d, dist(p, nearest(s, p))), Infinity);
  return sketch.entities.filter((e) => {
    if (e.construction) return false;
    const spots = along(shapeOf(sketch, e));
    if (!spots.every((p) => away(off, p) <= SAME)) return false;
    // Two contours can touch or lie on each other: what stays is not touched.
    on ??= shapes(false);
    return !spots.every((p) => away(on!, p) <= SAME);
  }).map((e) => e.id);
}
