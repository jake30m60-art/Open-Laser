// What a contour's machining does where it is hard to see on the drawing:
// how its end meets its start, how long its leads came out, how wide a joint
// is. Read off the prepared paths, so it is what will be cut.
import type { Features, PreviewContour } from '../api';
import { leadFor } from './lead-overrides';

type At = [number, number];
type Line = readonly (readonly number[])[];

export interface CutDetail {
  start: At;
  leadIn: At[] | null;
  leadOut: At[] | null;
  /** The cut itself, from its start to its end. */
  cut: At[];
  joints: At[][];
  /** The stretch cut twice, or the one left standing. */
  seam: { kind: 'overcut' | 'gap'; points: At[]; length: number } | null;
}

export const lengthOf = (points: Line): number =>
  points.slice(1).reduce((sum, p, i) => sum + Math.hypot(p[0]! - points[i]![0]!, p[1]! - points[i]![1]!), 0);

/** The last `length` of a line, in its own direction. */
export function tailOf(points: Line, length: number): At[] {
  const out: At[] = [];
  let left = length;
  for (let i = points.length - 1; i >= 0; i--) {
    const [x, y] = points[i] as At;
    const last = out[0];
    if (last) {
      const step = Math.hypot(last[0] - x, last[1] - y);
      if (step >= left) {
        const k = step > 0 ? left / step : 0;
        out.unshift([last[0] + (x - last[0]) * k, last[1] + (y - last[1]) * k]);
        return out;
      }
      left -= step;
    }
    out.unshift([x, y]);
  }
  return out;
}

/** The detail of `contour`, whose own settings are `features`. */
export function cutDetail(contour: PreviewContour, features: Features): CutDetail {
  const of = (kind: string) => contour.paths.filter((p) => p.kind === kind).map((p) => p.points as At[]);
  const cut = contour.paths.filter((p) => p.kind === 'cut' || p.kind === 'joint' || p.kind === 'film').flatMap((p) => p.points as At[]);
  const { seam } = features, end = cut.at(-1);
  let shown: CutDetail['seam'] = null;
  if (contour.closed && end && typeof seam !== 'string') {
    if ('overcut' in seam && seam.overcut > 0) shown = { kind: 'overcut', points: tailOf(cut, seam.overcut), length: seam.overcut };
    else if ('gap' in seam && seam.gap > 0) shown = { kind: 'gap', points: [end, contour.start as At], length: seam.gap };
  }
  return { start: contour.start as At, leadIn: of('lead_in')[0] ?? null, leadOut: of('lead_out').at(-1) ?? null, cut, joints: of('joint'), seam: shown };
}

/** The set length of a lead that came out shorter for want of room, else null. */
export function shortened(contour: PreviewContour, features: Features, role: 'entry' | 'exit', points: Line | null): number | null {
  const lead = contour.lead_target ? leadFor(features.leads, contour.lead_target, role) : features.leads?.[role] ?? null;
  if (!lead || lead.shape !== 'line' || !points) return null;
  return lengthOf(points) < lead.length - 0.02 ? lead.length : null;
}

/** `points` moved sideways by `by`, away from `from`, to show a second pass
 *  beside the first. */
export function beside(points: At[], by: number, from: At | null): At[] {
  if (points.length < 2) return points;
  const a = points[0]!, b = points.at(-1)!;
  const side = from && (b[0] - a[0]) * (from[1] - a[1]) - (b[1] - a[1]) * (from[0] - a[0]) > 0 ? 1 : -1;
  return points.map((p, i) => {
    const q = points[Math.max(0, i - 1)]!, r = points[Math.min(points.length - 1, i + 1)]!;
    const dx = r[0] - q[0], dy = r[1] - q[1], d = Math.hypot(dx, dy) || 1;
    return [p[0] + side * dy / d * by, p[1] - side * dx / d * by];
  });
}
