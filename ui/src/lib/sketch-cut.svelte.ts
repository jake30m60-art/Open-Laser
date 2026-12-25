// From the open sketch to the job that cuts it, and to the parts. Cutting a
// sketch makes a part the lists leave out: it replaces the one cut before, in
// the open job or in the setup left from last time, so material and settings
// stay. What is saved among the parts changes only when it is saved over.
import { api } from '../api/client';
import { t } from '../i18n/index';
import { server } from '../stores/server.svelte';
import { ui } from '../stores/ui.svelte';
import { hasCut, toDxf } from '../sketch/dxf';
import type { Sketch } from '../sketch/model';
import { sketchStore as store } from '../sketch/store.svelte';
import { notice } from './notice';
import { takeUp } from './open-job';
import { listed, partChange, shownTags } from './library-parts';
import type { PartView } from '../api';

export type CutPlan = 'update' | 'add' | 'new';

const parts = (): readonly PartView[] => server.doc?.library.parts ?? [];
const partOf = (id: string | undefined): PartView | undefined => (id ? parts().find((p) => p.id === id) : undefined);

export const dxfName = (name: string): string => `${name.replace(/[\\/:*?"<>|]/g, ' ').trim() || t('New sketch')}.dxf`;

/** What cutting the open sketch does: update the open job that holds it, go
 *  into the job it was started for, or open a job of its own. */
export function cutPlan(): CutPlan {
  const draft = server.doc?.draft;
  if (!draft) return 'new';
  if (store.sourcePart && draft.parts.some((p) => p.id === store.sourcePart)) return 'update';
  return store.target === 'add' && store.jobKey === draft.key ? 'add' : 'new';
}

/** The part of the parts lists the open sketch belongs to, while it is there. */
export const savedPart = (): PartView | undefined =>
  [partOf(store.savedPart), partOf(store.sourcePart)].find((p) => p && listed(p));

/** The part of the lists called `name`, if any. */
export const partNamed = (name: string): PartView | undefined =>
  parts().find((p) => listed(p) && p.name.toLocaleLowerCase() === name.trim().toLocaleLowerCase());

/** `base`, numbered when a part of the lists already has that name. */
export function freePartName(base: string): string {
  for (let n = 1; ; n++) { const name = n === 1 ? base : `${base} ${n}`; if (!partNamed(name)) return name; }
}

/** The drawing each part was last seen to have as a sketch, to tell whether
 *  the open one changed since. */
const drawings = new Map<string, string>();
export const drawnAs = (part: string, sketch: Sketch): void => { drawings.set(part, toDxf(sketch)); };
/** Whether the open sketch is still what its part cuts. */
export const unchanged = (): boolean => !!store.sourcePart && drawings.get(store.sourcePart) === toDxf(store.sketch);

/** The open sketch as a library part: `keep` puts it among the parts under
 *  `name`, with what the operator gave `before`. */
async function toPart(name: string, before: PartView | undefined, keep: boolean): Promise<{ id: string; warnings: string[] }> {
  const add = (mark?: string) => api.importPart(dxfName(name), new TextEncoder().encode(toDxf(store.sketch, mark)).buffer as ArrayBuffer);
  const known = new Map(parts().map((p) => [p.id, p]));
  let { id, warnings = [] } = await add();
  const same = known.get(id);
  // The library keeps one part per file. Another saved part drawn the same
  // stays as it is, and this one is made apart from it.
  if (keep && same && listed(same) && same.id !== before?.id) ({ id, warnings = [] } = await add(Date.now().toString(36)));
  if (!known.has(id)) await api.savePartSketch(id, $state.snapshot(store.sketch) as typeof store.sketch);
  if (keep || !known.has(id)) await api.updatePart(id, partChange(name, store.folder, before, keep));
  return { id, warnings };
}

/** Opens the setup left from cutting `old` with `id` in its place; false when there is none, null when that is called off. */
async function resume(old: string, id: string): Promise<boolean | null> {
  const left = (await api.pendingDrafts().catch(() => [])).filter((d) => !d.job && !d.problem && d.parts.length === 1 && d.parts[0] === old);
  const setup = left.find((d) => d.can_save) ?? left[0];
  if (!setup) return false;
  try {
    if (!await takeUp(setup)) return null;
    const draft = server.doc?.draft;
    if (draft) await api.replaceDraftPart(old, id, draft.revision);
    return !!draft;
  } catch { return false; }
}

/** Gives the open job the sketch as it is now, for the part it was cut from. */
export async function swapInJob(): Promise<void> {
  const old = partOf(store.sourcePart), saved = savedPart(), draft = server.doc?.draft;
  if (!old || !draft?.parts.some((p) => p.id === old.id) || !hasCut(store.sketch)) return;
  const { id } = await toPart(saved?.name ?? store.name, saved ?? old, false);
  await api.replaceDraftPart(old.id, id, draft.revision);
  store.bindPart(id, saved?.id);
}

/** Takes the open sketch to Setup, by `plan`. Nothing saved changes. */
export async function cutSketch(plan: CutPlan = cutPlan()): Promise<void> {
  await store.flush();
  if (!hasCut(store.sketch)) return;
  const old = partOf(store.sourcePart), saved = savedPart();
  const { id, warnings } = await toPart(saved?.name ?? store.name, saved ?? old, false);
  const draft = server.doc?.draft;
  if (plan === 'update' && old && draft) await api.replaceDraftPart(old.id, id, draft.revision);
  else if (plan === 'add' && draft) await api.addParts([id]);
  else {
    const taken = old?.from_sketch ? await resume(old.id, id) : false;
    if (taken === null) return;
    if (!taken) await api.openPart(id);
  }
  store.bindPart(id, saved?.id);
  drawnAs(id, store.sketch);
  ui.setupPanel = null;
  ui.tab = 'setup';
  ui.say(warnings.length ? warnings.map(notice).join(' · ')
    : plan === 'update' ? t('Job updated from the sketch. Check the settings of changed contours.')
    : plan === 'add' ? t('Sketch added to the job.')
    : server.doc?.draft?.recipe ? t('Sketch opened for cutting.') : t('Sketch opened for cutting. Choose a material.'));
}

/** Saves the open sketch among the parts: over part `over`, or as a part of
 *  its own called `name`. An open job that cuts it goes on with the version
 *  saved; saved jobs keep the one they were saved with. */
export async function saveSketchAsPart(name: string, over?: PartView): Promise<void> {
  await store.flush();
  if (!hasCut(store.sketch)) return;
  const before = partOf(store.sourcePart);
  const { id } = await toPart(name, over, true);
  if (over && over.id !== id) await api.updatePart(over.id, { tags: shownTags(over.tags, false), favourite: false });
  const draft = server.doc?.draft;
  const cut = [before?.id, over?.id].find((part) => part && draft?.parts.some((p) => p.id === part));
  if (draft && cut && cut !== id && !draft.parts.some((p) => p.id === id)) await api.replaceDraftPart(cut, id, draft.revision);
  store.bindPart(id, id);
  drawnAs(id, store.sketch);
  ui.say(t('Saved in Parts: {0}', name));
}
