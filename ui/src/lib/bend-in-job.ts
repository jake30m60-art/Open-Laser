// A bend line picked on the job: which part and copy a tap lies on, and
// where in the part's own drawing. The bend session in the Prepare tab
// builds on these.
import type { DraftView, PickView, Transform } from '../api';

type Point = [number, number];

/** The point in a placed copy's own coordinates: the inverse of its transform. */
export function unplace([a, b, c, d, e, f]: Transform, [x, y]: Point): Point {
  const det = a * d - b * c;
  const [u, v] = [x - e, y - f];
  return [(d * u - c * v) / det, (a * v - b * u) / det];
}

/** The job part a drawing contour belongs to. */
export function partOf(draft: DraftView, source: number): DraftView['parts'][number] | undefined {
  return draft.parts.find((x) => source >= x.first && source < x.first + x.contours);
}

/** The part and copy two picks lie on, or why they cannot make one bend line. */
export function bendTarget(draft: DraftView, first: PickView, second: PickView): { part: string; a: Point; b: Point } | { error: string } {
  const p = draft.placed[first.owner], q = draft.placed[second.owner];
  if (!p || !q) return { error: 'Pick the edges of a part.' };
  const part = partOf(draft, p.source);
  if (!part || q.copy !== p.copy || !(q.source >= part.first && q.source < part.first + part.contours)) {
    return { error: 'Both ends of the bend line must lie on the same part.' };
  }
  const a = unplace(p.transform, first.point), b = unplace(q.transform, second.point);
  if (Math.hypot(b[0] - a[0], b[1] - a[1]) < 1) return { error: 'Pick the two ends of the bend line apart.' };
  return { part: part.id, a, b };
}
