// Machining a selection of contours sets for itself, over its layer's and
// the job's: leads inside on one hole, joints on some parts. The server keeps
// these in `contour_machining`; each entry names the parts it sets, and the
// contours follow their layer for the rest. An entry can also say which side
// of its contours is waste. A contour belongs to one entry.
import type { ContourMachining, Features, Machining, MachiningPart, Spot } from '../api';
import { scoped } from './drawing-layers';

/** The features that can be a selection's own, as the panels name them. */
export const SELECTION_MACHINING = ['leads', 'joints', 'cooling', 'kerf', 'start'] as const satisfies readonly MachiningPart[];

const BARE: Machining = { leads: null, joints: null, cooling: null, kerf: null, start: { position: 'keep', direction: 'keep', spots: [] }, seam: 'seal' };

/** The entry the contour belongs to, if any. */
export const selectionOf = (features: Features, contour: number): ContourMachining | undefined =>
  features.contour_machining?.find((m) => m.contours.includes(contour));

/** The entries by contour, to look many up at once. */
export const selectionsOf = (features: Features): Map<number, ContourMachining> =>
  new Map((features.contour_machining ?? []).flatMap((m) => m.contours.map((c) => [c, m] as const)));

/** `features` with the `parts` of `own` in their place, keeping the picked
 *  places: lead edits and chosen starts stay the job's. */
export function machined(features: Features, own: Machining, parts: readonly MachiningPart[]): Features {
  const next = { ...features };
  for (const part of parts) {
    if (part === 'leads') next.leads = own.leads ? { ...own.leads, overrides: features.leads?.overrides ?? [] } : null;
    if (part === 'joints') next.joints = own.joints;
    if (part === 'cooling') next.cooling = own.cooling;
    if (part === 'kerf') next.kerf = own.kerf;
    if (part === 'start') { next.start = { ...own.start, spots: features.start.spots }; next.seam = own.seam; }
  }
  return next;
}

/** The features as the contour sees them: its selection's, else its
 *  layer's, else the job's. */
export function selectionView(features: Features, contour: number, layer: string | null): Features {
  const base = scoped(features, layer);
  const own = selectionOf(features, contour);
  return own ? machined(base, own.machining, own.own) : base;
}

/** The part of `view` a selection keeps, without picked places. */
function partOf(machining: Machining, view: Features, part: MachiningPart): Machining {
  const next = structuredClone(machining);
  if (part === 'leads') next.leads = view.leads ? { ...structuredClone(view.leads), overrides: [] } : null;
  if (part === 'joints') next.joints = structuredClone(view.joints);
  if (part === 'cooling') next.cooling = structuredClone(view.cooling);
  if (part === 'kerf') next.kerf = structuredClone(view.kerf);
  if (part === 'start') { next.start = { ...structuredClone(view.start), spots: [] }; next.seam = structuredClone(view.seam); }
  return next;
}

const same = (a: readonly number[], b: ReadonlySet<number>) => a.length === b.size && a.every((x) => b.has(x));

/** Whether an entry says anything about its contours. */
const says = (m: ContourMachining) => m.own.length > 0 || sideOf(m) !== null;
const sideOf = (m: ContourMachining | undefined): boolean | null => m?.inner ?? null;

/** Gives `contours` the `part` of `view` as their own. Contours chosen
 *  together share one entry; a contour leaves any entry it was in, taking
 *  along what that entry set, so a second setting adds to the first. Each
 *  keeps the side chosen for it. */
export function setSelection(features: Features, contours: readonly number[], part: MachiningPart, view: Features): void {
  const sides = new Map<boolean | null, number[]>();
  const entries = selectionsOf(features);
  for (const c of contours) {
    const side = sideOf(entries.get(c)), alike = sides.get(side);
    if (alike) alike.push(c); else sides.set(side, [c]);
  }
  for (const alike of sides.values()) setAlike(features, alike, part, view);
}

function setAlike(features: Features, contours: readonly number[], part: MachiningPart, view: Features): void {
  const list = (features.contour_machining ?? []).map((m) => structuredClone(m));
  const taken = new Set(contours);
  const exact = list.find((m) => same(m.contours, taken));
  if (exact) {
    exact.machining = partOf(exact.machining, view, part);
    if (!exact.own.includes(part)) exact.own.push(part);
    features.contour_machining = list;
    return;
  }
  const before = list.find((m) => m.contours.includes(contours[0]!));
  const entry: ContourMachining = {
    contours: [...contours],
    own: before ? [...before.own] : [],
    machining: partOf(before ? before.machining : BARE, view, part),
    ...(before?.inner === undefined ? {} : { inner: before.inner }),
  };
  if (!entry.own.includes(part)) entry.own.push(part);
  for (const m of list) m.contours = m.contours.filter((c) => !taken.has(c));
  features.contour_machining = [...list.filter((m) => m.contours.length), entry];
}

/** The contours follow their layer or the job again for `part`. */
export function clearSelection(features: Features, contours: readonly number[], part: MachiningPart): void {
  const list = (features.contour_machining ?? []).map((m) => structuredClone(m));
  const taken = new Set(contours);
  const kept: ContourMachining[] = [];
  for (const m of list) {
    const chosen = m.contours.filter((c) => taken.has(c));
    if (!chosen.length || !m.own.includes(part)) { kept.push(m); continue; }
    const rest = m.contours.filter((c) => !taken.has(c));
    if (rest.length) kept.push({ ...m, contours: rest });
    const next = { ...m, contours: chosen, own: m.own.filter((p) => p !== part) };
    if (says(next)) kept.push(next);
  }
  features.contour_machining = kept;
}

/** Says which side of the contours is waste: inside, as of a cut-out, or
 *  outside, as of an outline; null leaves it to the drawing again. */
export function setInner(features: Features, contours: readonly number[], inner: boolean | null): void {
  const taken = new Set(contours), left = new Set(contours);
  const kept: ContourMachining[] = [];
  for (const m of (features.contour_machining ?? []).map((entry) => structuredClone(entry))) {
    const chosen = m.contours.filter((c) => taken.has(c));
    const rest = m.contours.filter((c) => !taken.has(c));
    for (const c of chosen) left.delete(c);
    if (rest.length) kept.push({ ...m, contours: rest });
    if (!chosen.length) continue;
    const next: ContourMachining = { ...m, contours: chosen };
    if (inner === null) delete next.inner; else next.inner = inner;
    if (says(next)) kept.push(next);
  }
  if (left.size && inner !== null) kept.push({ contours: [...left], own: [], machining: structuredClone(BARE), inner });
  features.contour_machining = kept;
}

/** The places picked on the drawing for joints, or for cooling stops. */
const picked = (feature: { placement: object } | null): { manual: Spot[] } | null =>
  (feature && 'manual' in feature.placement ? feature.placement as { manual: Spot[] } : null);

/** Whether anything was set for one of the contours itself: machining of its
 *  own, its side, a lead edited on the drawing or a place picked there. */
export function hasOwnAnything(features: Features, contours: readonly number[]): boolean {
  const taken = new Set(contours);
  return !!features.contour_machining?.some((m) => m.contours.some((c) => taken.has(c)))
    || !!features.leads?.overrides?.some((o) => taken.has(o.location.contour))
    || [features.start.spots, picked(features.joints)?.manual ?? [], picked(features.cooling)?.manual ?? []].some((spots) => spots.some((s) => taken.has(s.contour)));
}

/** The contours have nothing of their own any more. */
export function clearContours(features: Features, contours: readonly number[]): void {
  const taken = new Set(contours);
  const others = (spots: Spot[]) => spots.filter((s) => !taken.has(s.contour));
  features.contour_machining = (features.contour_machining ?? [])
    .map((m) => ({ ...m, contours: m.contours.filter((c) => !taken.has(c)) }))
    .filter((m) => m.contours.length);
  if (features.leads?.overrides) features.leads.overrides = features.leads.overrides.filter((o) => !taken.has(o.location.contour));
  features.start.spots = others(features.start.spots);
  for (const placement of [picked(features.joints), picked(features.cooling)]) if (placement) placement.manual = others(placement.manual);
}

/** Lets the leads and the kerf go by the side of the contours again,
 *  wherever these take their settings from. */
export function freeSides(features: Features, contours: readonly number[], layerOf: (contour: number) => string | null): void {
  const entries = selectionsOf(features);
  for (const c of contours) {
    const own = entries.get(c), layer = features.layers?.find((l) => l.name === layerOf(c))?.machining;
    for (const part of ['leads', 'kerf'] as const) {
      const from = own?.own.includes(part) ? own.machining : layer ?? features;
      if (from[part]) from[part].side = 'auto';
    }
  }
}

/** Whether any of the contours sets `part` itself. */
export function selectionHasOwn(features: Features, contours: readonly number[], part: MachiningPart): boolean {
  const taken = new Set(contours);
  return !!features.contour_machining?.some((m) => m.own.includes(part) && m.contours.some((c) => taken.has(c)));
}

/** Switches `part` off everywhere: the job's, every layer's own and every
 *  selection's, so off means no such machining on any contour. */
export function offEverywhere(features: Features, part: MachiningPart): void {
  const clear = (m: Machining) => {
    if (part === 'leads') m.leads = null;
    if (part === 'joints') m.joints = null;
    if (part === 'cooling') m.cooling = null;
    if (part === 'kerf') m.kerf = null;
  };
  if (part === 'leads') features.leads = null;
  if (part === 'joints') features.joints = null;
  if (part === 'cooling') features.cooling = null;
  if (part === 'kerf') features.kerf = null;
  features.layers = features.layers?.map((l) => {
    if (!l.machining) return l;
    const machining = structuredClone(l.machining);
    clear(machining);
    return { ...l, machining };
  });
  features.contour_machining = features.contour_machining
    ?.map((m) => ({ ...m, own: m.own.filter((p) => p !== part) }))
    .filter(says);
}

/** Whether `part` is on anywhere: for the job, a layer of its own or a selection. */
export function onAnywhere(features: Features, part: MachiningPart): boolean {
  const of = (m: Machining) => (part === 'leads' ? m.leads : part === 'joints' ? m.joints : part === 'cooling' ? m.cooling : part === 'kerf' ? m.kerf : null) !== null;
  return of(features as unknown as Machining)
    || !!features.layers?.some((l) => l.machining && of(l.machining))
    || !!features.contour_machining?.some((m) => m.own.includes(part) && of(m.machining));
}
