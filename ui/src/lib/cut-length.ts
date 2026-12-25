import type { DraftView } from '../api';

/** How far the laser cuts, in mm: with several passes every contour counts as often as it is cut. */
export function cutLength(draft: DraftView): number | null | undefined {
  const passes = draft.features.passes ?? 1;
  return (passes > 1 ? draft.compiled?.usage.cut : null) ?? draft.preview?.length_mm;
}
