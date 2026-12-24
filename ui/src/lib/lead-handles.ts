// The drag handles on a selection's straight leads: one at the free end of
// each lead-in and lead-out, turning and stretching it about where it meets
// the contour.
import type { Features, Lead, PreviewContour, Spot } from '../api';
import { scoped } from './drawing-layers';
import { leadLookup, type LeadRole } from './lead-overrides';
import { selectionsOf } from './selection-machining';
import type { Point } from './transform';

export type LeadHandle = {
  which: LeadRole;
  target: Spot;
  definition: Lead;
  /** Where the lead meets the contour. */
  anchor: Point;
  /** The lead's free end, where the handle is drawn. */
  end: Point;
  /** 1 or -1: which way a positive angle turns this lead. */
  side: number;
};

/** Twice the signed area of a ring; positive when it runs counterclockwise. */
const signedArea = (ring: number[][]): number =>
  ring.reduce((sum, a, i) => { const b = ring[(i + 1) % ring.length]!; return sum + a[0]! * b[1]! - b[0]! * a[1]!; }, 0);

/** The handles for every straight lead on the contours drawn from `chosen`.
 *  Edits on the drawing are kept with the job's leads, so without those
 *  there is nothing to drag. */
export function leadHandlesOf(contours: readonly PreviewContour[], chosen: ReadonlySet<number>, features: Features): LeadHandle[] {
  if (!features.leads) return [];
  const definitionFor = leadLookup(features.leads), entries = selectionsOf(features);
  return contours.filter(c => c.sources.some(i => chosen.has(i))).flatMap(c => {
    const target = c.lead_target;
    if (!target) return [];
    // The leads the contour is cut with: its own, its layer's or the job's.
    const own = entries.get(c.sources[0]!);
    const leads = own?.own.includes('leads') ? own.machining.leads : scoped(features, c.layer).leads;
    const body = c.paths.filter(p => p.kind !== 'lead_in' && p.kind !== 'lead_out').flatMap(p => p.points);
    const inside = (own?.inner ?? null) !== null || leads?.side === 'auto' ? c.inner : leads?.side === 'inside';
    const side = (signedArea(body) >= 0) === inside ? 1 : -1;
    return (['entry', 'exit'] as const).flatMap((which): LeadHandle[] => {
      const definition = definitionFor(target, which, leads);
      if (definition?.shape !== 'line') return [];
      const path = c.paths.find(p => p.kind === (which === 'entry' ? 'lead_in' : 'lead_out'));
      if (!path || path.points.length < 2) return [];
      const first = path.points[0]! as Point;
      const last = path.points.at(-1)! as Point;
      const [anchor, end] = which === 'entry' ? [last, first] : [first, last];
      return [{ which, target, definition, side, anchor, end }];
    });
  });
}

/** The lead a handle dragged to `point` describes. */
export function draggedLead(handle: LeadHandle, point: Point): Lead {
  const [x, y] = handle.anchor;
  const turn = Math.atan2(point[1] - y, point[0] - x) - Math.atan2(handle.end[1] - y, handle.end[0] - x);
  const sign = handle.which === 'entry' ? -handle.side : handle.side;
  return {
    ...handle.definition,
    length: Math.hypot(point[0] - x, point[1] - y),
    angle: handle.definition.angle + turn * 180 / Math.PI * sign,
  };
}
