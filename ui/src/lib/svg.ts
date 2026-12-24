// Polylines as SVG paths, and thumbnails fitted into a box. Drawing
// coordinates have Y up; the SVG has Y down, so paths are flipped.
import type { Curve } from '../api';

export type Polyline = ReadonlyArray<readonly [number, number]> | number[][];

export function pathOf(points: Polyline, flipY = true): string {
  return points.map((p, i) => `${i === 0 ? 'M' : 'L'}${p[0]!.toFixed(2)} ${(flipY ? -p[1]! : p[1]!).toFixed(2)}`).join('');
}

type At = { x: number; y: number };
const on = (c: Extract<Curve, { type: 'arc' }>, share: number): At => {
  const angle = c.start_angle + c.sweep * share;
  return { x: c.center.x + c.radius * Math.cos(angle), y: c.center.y + c.radius * Math.sin(angle) };
};
export const startOf = (c: Curve): At => (c.type === 'line' ? c.start : on(c, 0));
export const endOf = (c: Curve): At => (c.type === 'line' ? c.end : on(c, 1));

/** Lines and arcs as one SVG path, arcs drawn as arcs. */
export function curvesPath(curves: readonly Curve[]): string {
  const put = (p: At): string => `${p.x.toFixed(4)} ${(-p.y).toFixed(4)}`;
  let out = '', last: At | null = null;
  for (const c of curves) {
    const start = startOf(c), end = endOf(c);
    if (!last || Math.hypot(last.x - start.x, last.y - start.y) > 1e-4) out += `M${put(start)}`;
    if (c.type === 'line') out += `L${put(end)}`;
    // A full turn has no direction in SVG, so arcs come in two halves.
    else for (const share of [0.5, 1]) out += `A${c.radius.toFixed(4)} ${c.radius.toFixed(4)} 0 0 ${c.sweep > 0 ? 0 : 1} ${put(on(c, share))}`;
    last = end;
  }
  return out;
}

/** Points on lines and arcs, close enough to frame them. */
export const tracedBy = (curves: readonly Curve[]): number[][] =>
  curves.flatMap((c) => (c.type === 'line' ? [c.start, c.end] : Array.from({ length: 17 }, (_, i) => on(c, i / 16))).map((p) => [p.x, p.y]));

export interface Box { minX: number; minY: number; maxX: number; maxY: number }

export function boxOf(polylines: Polyline[]): Box | null {
  let box: Box | null = null;
  for (const line of polylines) {
    for (const p of line) {
      if (!box) box = { minX: p[0]!, minY: p[1]!, maxX: p[0]!, maxY: p[1]! };
      else {
        box.minX = Math.min(box.minX, p[0]!); box.maxX = Math.max(box.maxX, p[0]!);
        box.minY = Math.min(box.minY, p[1]!); box.maxY = Math.max(box.maxY, p[1]!);
      }
    }
  }
  return box;
}

/** A viewBox (Y flipped) that fits `box` with a margin, in a w:h aspect. */
export function viewBoxFor(box: Box, w: number, h: number, margin = 0.08): string {
  const bw = Math.max(box.maxX - box.minX, 1e-6), bh = Math.max(box.maxY - box.minY, 1e-6);
  let vw = bw * (1 + 2 * margin), vh = bh * (1 + 2 * margin);
  if (vw / vh < w / h) vw = vh * (w / h); else vh = vw * (h / w);
  const cx = (box.minX + box.maxX) / 2, cy = -(box.minY + box.maxY) / 2;
  return `${cx - vw / 2} ${cy - vh / 2} ${vw} ${vh}`;
}

/** A box from the server's bounds. */
export const boxOfBounds = (bounds: { min: { x: number; y: number }; max: { x: number; y: number } }): Box => ({ minX: bounds.min.x, minY: bounds.min.y, maxX: bounds.max.x, maxY: bounds.max.y });
