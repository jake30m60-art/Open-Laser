// What the contour menu says about the contours tapped on the drawing.
import type { Features, Preview, PreviewContour } from '../api';
import { stateOf } from './features';
import { leadFor } from './lead-overrides';
import { selectionsOf, selectionView } from './selection-machining';
import { boxOf } from './svg';
import { t } from '../i18n/index';

/** The settings a contour can have of its own, by the tools that open them. */
export const CONTOUR_TOOLS = ['leads', 'leadout', 'kerf', 'joints', 'cooling', 'start'] as const;
export type ContourTool = (typeof CONTOUR_TOOLS)[number];

export interface ContourFacts {
  /** The cuts the contours make: the pieces of one outline are one cut. */
  cuts: PreviewContour[];
  /** How many contours they are, cut or not. */
  count: number;
  /** The size as drawn, in mm; a circle has a diameter. */
  size: { width: number; height: number; diameter: number | null } | null;
  /** The length as drawn, in mm. */
  length: number;
  /** Whether they have a side to choose: closed contours that are cut. */
  sided: boolean;
  /** Whether the waste is inside; null when the contours differ. */
  inner: boolean | null;
  /** Whether the operator chose the side of any of them. */
  chosen: boolean;
  /** Whether the leads or the kerf are set to the other side for good. */
  against: boolean;
  /** Whether they lie in a cut-out and could be parts of their own. */
  nested: boolean;
}

const lengthOf = (points: readonly (readonly number[])[]): number =>
  points.slice(1).reduce((sum, p, i) => sum + Math.hypot(p[0]! - points[i]![0]!, p[1]! - points[i]![1]!), 0);

/** The facts about `contours`. A job that cannot be prepared does not know
 *  the sides, but for those the operator chose. */
export function contourFacts(preview: Preview | null, features: Features, contours: readonly number[], prepared = true): ContourFacts {
  const wanted = new Set(contours);
  const mine = (c: PreviewContour) => c.sources.some((s) => wanted.has(s));
  const cuts = (preview?.contours ?? []).filter(mine), drawn = (preview?.source_contours ?? []).filter(mine);
  const paths = (drawn.length ? drawn : cuts).flatMap((c) => c.paths.filter((p) => p.kind === 'cut' || p.kind === 'joint')).map((p) => p.points);
  const box = boxOf(paths), length = paths.reduce((sum, p) => sum + lengthOf(p), 0);
  const width = box ? box.maxX - box.minX : 0, height = box ? box.maxY - box.minY : 0;
  const round = contours.length === 1 && width > 0 && Math.abs(width - height) < 0.01 * width && Math.abs(length - Math.PI * width) < 0.01 * length;
  const marked = new Set((features.layers ?? []).filter((l) => l.mode === 'mark').map((l) => l.name));
  const own = selectionsOf(features);
  const sideOf = (c: PreviewContour): boolean | null => own.get(c.sources[0]!)?.inner ?? null;
  const sided = cuts.filter((c) => c.closed && !marked.has(c.layer) && (prepared || sideOf(c) !== null));
  // What was just chosen shows at once, before the drawing catches up.
  const sides = new Set(sided.map((c) => sideOf(c) ?? c.inner));
  return {
    cuts,
    count: cuts.length || drawn.length || contours.length,
    size: box ? { width, height, diameter: round ? width : null } : null,
    length,
    sided: sided.length > 0,
    inner: sides.size === 1 ? [...sides][0]! : null,
    chosen: contours.some((c) => (own.get(c)?.inner ?? null) !== null),
    against: sided.some((c) => {
      if (sideOf(c) !== null) return false;
      const { leads, kerf } = selectionView(features, c.sources[0]!, c.layer);
      const other = c.inner ? 'outside' : 'inside';
      return (!!(leads?.entry || leads?.exit) && leads?.side === other) || kerf?.side === other;
    }),
    nested: sided.length > 0 && sided.every((c) => c.depth > 1),
  };
}

/** The features one contour is cut with, its picked places alone. */
function contourFeatures(features: Features, contour: number, layer: string): Features {
  const view = selectionView(features, contour, layer);
  const here = <P extends object>(placement: P): P => ('manual' in placement
    ? { manual: (placement as { manual: { contour: number }[] }).manual.filter((s) => s.contour === contour) } as unknown as P : placement);
  return {
    ...view,
    joints: view.joints && { ...view.joints, placement: here(view.joints.placement) },
    cooling: view.cooling && { ...view.cooling, placement: here(view.cooling.placement) },
    start: { ...view.start, spots: view.start.spots.filter((s) => s.contour === contour) },
  };
}

/** One setting in a few words, as it applies to one cut. */
function cutState(features: Features, cut: PreviewContour, tool: ContourTool): string {
  const view = contourFeatures(features, cut.sources[0]!, cut.layer);
  if (tool === 'leads' || tool === 'leadout') {
    const role = tool === 'leads' ? 'entry' : 'exit';
    if (!view.leads || (view.leads.closed_only && !cut.closed)) return t('Off');
    const lead = cut.lead_target ? leadFor(view.leads, cut.lead_target, role) : view.leads[role];
    return stateOf({ ...view, leads: { ...view.leads, [role]: lead } }, tool);
  }
  if (tool === 'joints' && view.joints?.outer_only && cut.inner) return t('Off');
  return stateOf(view, tool);
}

/** A setting as it applies to all the cuts, or that they differ. */
export function contourState(features: Features, cuts: readonly PreviewContour[], tool: ContourTool): string {
  const states = new Set(cuts.map((c) => cutState(features, c, tool)));
  return states.size > 1 ? t('Different') : [...states][0] ?? '';
}

/** How many contours are cut from `sources`: the pieces of an outline are one. */
export function countOf(preview: Preview | null | undefined, sources: readonly number[]): number {
  const wanted = new Set(sources);
  return (preview?.contours ?? []).filter((c) => c.sources.some((s) => wanted.has(s))).length || sources.length;
}

/** The number a contour goes by in the cutting order and in messages. */
export const contourNumber = (cut: PreviewContour): number => Math.min(...cut.sources) + 1;
