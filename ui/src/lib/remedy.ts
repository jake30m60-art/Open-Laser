// What to do about a refusal, for the ones whose own words only say what is
// wrong. Matched on the server's English text; the first match wins.
import type { Features } from '../api';
import { t } from '../i18n/index';

/** A tool that can be taken out of the job to get past an error. */
export type RemedyTool = 'fly' | 'common' | 'joints' | 'cooling' | 'kerf' | 'seam' | 'leads' | 'bridges' | 'start';

export interface Remedy {
  /** What to do, in one or two short sentences. */
  text: string;
  /** The tool whose settings the error is about. */
  tool: RemedyTool | null;
}

const TOOLS: Array<[RegExp, RemedyTool]> = [
  [/^flying cut:/, 'fly'], [/^common edges:/, 'common'], [/^joints:/, 'joints'], [/^cooling:/, 'cooling'],
  [/^kerf:|kerf compensation leaves/, 'kerf'], [/^seam:/, 'seam'], [/^(edited )?(entry|exit) lead:/, 'leads'],
  [/^bridges?\b[^:]*:/, 'bridges'], [/^start:/, 'start'],
];

const FIXES: Array<[RegExp, () => string]> = [
  [/cross or touch, so which is inside/, () => t('Move the parts apart. If they are meant to share an edge, switch on common edges. Double lines go with “Repair drawing…”.')],
  [/crosses itself$/, () => t('Use “Repair drawing…”, or correct the line in the sketch.')],
  [/is not (closed|continuous)$/, () => t('Use “Repair drawing…”: it closes small gaps.')],
  [/(has no geometry|has a degenerate curve|contour has degenerate geometry)$/, () => t('Delete this contour, or use “Repair drawing…”.')],
  [/kerf compensation leaves/, () => t('This shape is narrower than the cut. Set a smaller kerf, or leave the shape out.')],
  [/two cuts on one line are only/, () => t('Switch micro joints off, or choose contours that lie further apart.')],
  [/none of the selected contours can fly/, () => t('Switch on flying circles, or flying contours with arcs.')],
  [/^flying cut: the overcut must be/, () => t('Enter 0 to 2 mm.')],
  [/^flying cut: the run-up must be/, () => t('Enter 0 to 50 mm; 3 mm is a good start.')],
  [/the tolerance must be above 0 and at most 1 mm/, () => t('Enter for example 0.01 mm.')],
  [/no compatible shared spans/, () => t('Lay the parts edge to edge first, for example with nesting at a spacing of 0.')],
  [/a shared span has incompatible/, () => t('Give both parts the same layer and the same tools.')],
  [/an arc needs a positive radius/, () => t('Enter for example a radius of 1 mm and an angle of 90°.')],
  [/^(edited )?(entry|exit) lead: the length must be positive/, () => t('Enter for example 2 mm, or switch the lead off.')],
  [/^joints: the count must be/, () => t('Enter at least 1, for example 2 per contour.')],
  [/^joints: the spacing must be/, () => t('Enter a spacing larger than the joint, for example 100 mm.')],
  [/^joints: the width must be/, () => t('Enter for example 0.4 mm.')],
  [/^joints: the slow speed must be/, () => t('Enter a speed above 0, or switch it off.')],
  [/^cooling: the dwell must be/, () => t('Enter for example 300 ms.')],
  [/^cooling: the corner angle/, () => t('Enter for example 60°.')],
  [/^kerf: the width must be/, () => t('Enter the width of the cut, for example 0.2 mm.')],
  [/^bridges: the width must be/, () => t('Enter for example 2 mm.')],
  [/the seam length must be shorter than the contour/, () => t('The overcut or gap is longer than this contour. Enter a smaller value.')],
  [/^start: contour .* no longer exists|the point on contour .* removed or made ambiguous/, () => t('Set the start point again.')],
  [/^order: a manual order must list every/, () => t('Open the machining order and sort again.')],
  [/channel (edge|opening|leaves)|bridged geometry is invalid|channel leaves/, () => t('Set the bridge at a straight spot, or make it narrower.')],
  [/the drawing exceeds the .* budget|more than .* curves$/, () => t('Simplify it with “Repair drawing…”, or split the parts over more sheets.')],
  [/leaves machine travel|leaves .* travel at|outside (the bed|travel limits)|does not fit on the bed/, () => t('Move the origin or the part, or turn the sheet.')],
  [/must be positive$/, () => t('Enter a value above 0.')],
  [/machine files have no|missing setting/, () => t('Import the complete backup.xml in Settings.')],
  [/(corrupt|unsupported .* file)$/, () => t('Import the file again, or take it from your backup.')],
  [/(No space left|not enough space|os error 112)/i, () => t('The drive is full. Free some space, then try again.')],
  [/(Permission denied|Access is denied|os error 5\b)/i, () => t('Windows denies access. Close programs that use this file, then try again.')],
  [/(Failed to fetch|NetworkError|Load failed)/, () => t('OpenLaser is not answering. Check that the program is still open.')],
];

export function remedy(raw: string | null | undefined): Remedy | null {
  if (!raw) return null;
  const tool = TOOLS.find(([pattern]) => pattern.test(raw))?.[1] ?? null;
  const text = FIXES.find(([pattern]) => pattern.test(raw))?.[1]();
  return text || tool ? { text: text ?? '', tool } : null;
}

/** Settings with one tool switched off. */
function off<M extends object>(settings: M, tool: RemedyTool): M {
  if (!(tool in settings)) return settings;
  if (tool === 'seam') return { ...settings, seam: 'seal' };
  if (tool === 'start') return { ...settings, start: { position: 'keep', direction: 'keep', spots: [] } };
  if (tool === 'fly' || tool === 'common') { const rest = { ...settings } as Record<string, unknown>; delete rest[tool]; return rest as M; }
  return { ...settings, [tool]: null };
}

/** The features with one tool off, for the job, its layers and its contours. */
export function without(features: Features, tool: RemedyTool): Features {
  const next = off(features, tool);
  if (features.contour_machining) next.contour_machining = features.contour_machining.map((c) => ({ ...c, machining: off(c.machining, tool) }));
  if (features.layers) next.layers = features.layers.map((l) => (l.machining ? { ...l, machining: off(l.machining, tool) } : l));
  return next;
}
