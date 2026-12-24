// The lines of a sketch as the repair works on them, and the repaired ones
// back into it. A sketch keeps its lines one by one, so each is a contour of
// its own there; what is not touched stays the line it was.
import type { Contour, Curve } from '../api';
import { appendDrawing } from './append-drawing';
import { sampled } from './curves';
import { angleOf, dist, sweep } from './geometry';
import { clone, endsOf, merge, point, remove, type Entity, type Id, type Sketch } from './model';

export interface Singles {
  contours: Contour[];
  /** The entity each contour is. */
  of: Id[];
  /** Those that are splines or ellipses, only written as short lines. */
  exact: number[];
}

function curvesOf(sketch: Sketch, e: Entity): Curve[] {
  const line = (start: { x: number; y: number }, end: { x: number; y: number }): Curve[] =>
    dist(start, end) < 1e-9 ? [] : [{ type: 'line', start: { x: start.x, y: start.y }, end: { x: end.x, y: end.y } }];
  if (e.kind === 'line') return line(point(sketch, e.a), point(sketch, e.b));
  if (e.kind === 'circle' || e.kind === 'arc') {
    const c = point(sketch, e.c), center = { x: c.x, y: c.y };
    if (e.kind === 'circle') return [{ type: 'arc', center, radius: e.r, start_angle: 0, sweep: 2 * Math.PI }];
    const a = point(sketch, e.a), from = angleOf(c, a);
    return [{ type: 'arc', center, radius: dist(c, a), start_angle: from, sweep: sweep(from, angleOf(c, point(sketch, e.b))) }];
  }
  const points = sampled(sketch, e);
  return points.slice(1).flatMap((p, i) => line(points[i]!, p));
}

export function singles(sketch: Sketch): Singles {
  const out: Singles = { contours: [], of: [], exact: [] };
  for (const e of sketch.entities) {
    if (e.construction) continue;
    const curves = curvesOf(sketch, e);
    if (!curves.length) continue;
    if (e.kind !== 'line' && e.kind !== 'circle' && e.kind !== 'arc') out.exact.push(out.contours.length);
    out.contours.push({ layer: e.layer ?? '0', curves });
    out.of.push(e.id);
  }
  return out;
}

const place = (p: { x: number; y: number }): string => `${Math.round(p.x * 1e5)},${Math.round(p.y * 1e5)}`;

/** The sketch with `added` in the place of the entities `gone`; what met
 *  before meets again. */
export function withRepaired(sketch: Sketch, gone: readonly Id[], added: readonly Contour[]): Sketch {
  const next = clone(sketch);
  remove(next, gone);
  const ends = new Map<string, Id>();
  for (const e of next.entities) if (!e.construction) for (const id of endsOf(e) ?? []) ends.set(place(point(next, id)), id);
  const fresh = new Set(appendDrawing(next, { contours: added.map((c) => ({ layer: c.layer, curves: c.curves })) }));
  const met = next.entities.filter((e) => fresh.has(e.id)).flatMap((e) => endsOf(e) ?? []);
  for (const id of new Set(met)) {
    const old = ends.get(place(point(next, id)));
    if (old !== undefined) merge(next, id, old);
  }
  return next;
}
