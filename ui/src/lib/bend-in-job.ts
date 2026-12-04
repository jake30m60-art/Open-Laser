// A bend relief laid from the Prepare tab: two picks on a part's edges in
// the job give the bend line; it is mapped back into the part's own drawing,
// cut into torsion slots there, and the part is replaced in the job, as the
// sketch does when it saves an edited part.
import { api } from '../api/client';
import type { DraftView, PickView, Transform } from '../api';
import { bendRelief, type BendOptions } from '../sketch/bend-relief';
import { toDxf } from '../sketch/dxf';
import { fromDrawing } from '../sketch/from-drawing';
import { addEntity, addPoint, isSketch } from '../sketch/model';
import { supersede } from './supersede';

type Point = [number, number];

/** The point in a placed copy's own coordinates: the inverse of its transform. */
export function unplace([a, b, c, d, e, f]: Transform, [x, y]: Point): Point {
  const det = a * d - b * c;
  const [u, v] = [x - e, y - f];
  return [(d * u - c * v) / det, (a * v - b * u) / det];
}

/** The part and copy two picks lie on, or why they cannot make one bend line. */
export function bendTarget(draft: DraftView, first: PickView, second: PickView): { part: string; a: Point; b: Point } | { error: string } {
  const p = draft.placed[first.owner], q = draft.placed[second.owner];
  if (!p || !q) return { error: 'Pick the edges of a part.' };
  const part = draft.parts.find((x) => p.source >= x.first && p.source < x.first + x.contours);
  if (!part || q.copy !== p.copy || !(q.source >= part.first && q.source < part.first + part.contours)) {
    return { error: 'Both ends of the bend line must lie on the same part.' };
  }
  const a = unplace(p.transform, first.point), b = unplace(q.transform, second.point);
  if (Math.hypot(b[0] - a[0], b[1] - a[1]) < 1) return { error: 'Pick the two ends of the bend line apart.' };
  return { part: part.id, a, b };
}

/** Cuts the bend into the part and puts the changed part in the job. */
export async function bendPart(draft: DraftView, part: string, a: Point, b: Point, options: BendOptions): Promise<{ slots: number; narrowest: number }> {
  const { name, drawing, sketch } = await api.partDrawing(part);
  const base = isSketch(sketch) ? structuredClone(sketch) : fromDrawing(drawing);
  const line = addEntity(base, { kind: 'line', a: addPoint(base, a[0], a[1]), b: addPoint(base, b[0], b[1]) });
  const result = bendRelief(base, line, options);
  if ('error' in result) throw new Error(result.error);
  const bytes = new TextEncoder().encode(toDxf(result.sketch));
  const fileName = `${name.replace(/[\\/:*?"<>|]/g, ' ').trim() || 'Part'}.dxf`;
  const { id } = await api.importPart(fileName, bytes.buffer as ArrayBuffer);
  await api.savePartSketch(id, result.sketch);
  await api.replaceDraftPart(part, id, draft.revision);
  await supersede(part, id);
  return { slots: result.slots, narrowest: result.narrowest };
}
