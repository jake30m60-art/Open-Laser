// How much of the contour being cut is done, drawn behind the head: known to
// the simulation, and told from where the head is while the machine cuts.
import type { Move } from '../api';
import { pathOf } from './svg';
import { along } from './timeline';

type Point = [number, number];

/** How far beside its path the head may be, and how far along it it comes
 *  from one report to the next, in mm. */
const BESIDE = 1, AHEAD = 100;
/** How much nearer a later place has to be than an earlier one, so that a
 *  closed contour does not begin at its end, in mm. */
const NEARER = 0.05;

/** The first `length` mm of what a pass runs, as a drawing path. */
export function trailOf(paths: readonly Move[], length: number): string {
  let d = '';
  for (const path of paths) {
    const walked = along(path), whole = walked[walked.length - 1]!, points = path.points as Point[];
    if (length >= whole) d += pathOf(points, false);
    else if (length > 0) {
      const next = walked.findIndex((at) => at > length), a = points[next - 1]!, b = points[next]!;
      const share = (length - walked[next - 1]!) / (walked[next]! - walked[next - 1]!);
      d += pathOf([...points.slice(0, next), [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share]], false);
    }
    length -= whole;
  }
  return d;
}

/** How far along its pass the head has come, in mm: the place nearest to it
 *  from `before` on. */
export function reached(paths: readonly Move[], before: number, head: Point, ahead = AHEAD): number {
  let nearest = BESIDE, place: number | null = null, offset = 0;
  for (const path of paths) {
    const walked = along(path), points = path.points as Point[];
    for (let i = 1; i < points.length; i++) {
      const from = offset + walked[i - 1]!, to = offset + walked[i]!, span = to - from;
      if (!span || to < before || from > before + ahead) continue;
      const a = points[i - 1]!, b = points[i]!, dx = b[0] - a[0], dy = b[1] - a[1];
      const share = Math.max(Math.max(0, before - from) / span, Math.min(1, ((head[0] - a[0]) * dx + (head[1] - a[1]) * dy) / (span * span)));
      const distance = Math.hypot(head[0] - a[0] - share * dx, head[1] - a[1] - share * dy);
      if (distance < nearest - NEARER) { nearest = distance; place = from + share * span; }
    }
    offset += walked[walked.length - 1]!;
  }
  // Nothing was reported for a while: it may be anywhere further on.
  return place ?? (ahead < Infinity ? reached(paths, before, head, Infinity) : before);
}
