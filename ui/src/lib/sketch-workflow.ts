import { sketchStore } from '../sketch/store.svelte';
import { server } from '../stores/server.svelte';
import { emptySketch, isSketch } from '../sketch/model';
import { hasCut, toDxf } from '../sketch/dxf';
import { primaryRelations } from '../sketch/primary-relations';
import { fromDrawing } from '../sketch/from-drawing';
import { fromSource } from '../sketch/from-source';
import { api } from '../api/client';
import { ui } from '../stores/ui.svelte';
import { listed } from './library-parts';
import { cutPlan, cutSketch, drawnAs, unchanged } from './sketch-cut.svelte';
import { explain } from './format';
import { t } from '../i18n/index';
export function beginProject(target: 'new' | 'add' = 'new'): void {
  // A new sketch belongs to the folder (project) open in the library, one
  // started in Setup to the job open there.
  sketchStore.begin(emptySketch(),sketchStore.freeName(t('New sketch')),target,undefined,target === 'add' ? server.doc?.draft?.key : undefined,ui.folder);
  ui.setupPanel = null; ui.tab = 'sketch';
}

/** The open job's parts the contours `selected` belong to; all of them when
 *  none is selected. */
export function partsOn(selected: readonly number[]): string[] {
  const draft = server.doc?.draft;
  if (!draft) return [];
  const sources = selected.map((i) => draft.placed[i]?.source).filter((s) => s !== undefined);
  const meant = draft.parts.filter((p) => sources.some((s) => s >= p.first && s < p.first + p.contours));
  return (meant.length ? meant : draft.parts).map((p) => p.id);
}

/** To the sketch of the open job's part `id`, as it was left when it is the
 *  one open already. */
export async function toSketch(id: string | undefined): Promise<void> {
  if (!id || id === sketchStore.sourcePart) { ui.setupPanel = null; ui.tab = 'sketch'; return; }
  await editPart(id);
}

/** Back to Setup with what was drawn; nothing changes there when nothing did
 *  here. With `open` only the open job takes its own drawing along. */
export async function toSetup(open = false): Promise<void> {
  const plan = cutPlan();
  if (!hasCut(sketchStore.sketch) || (plan === 'update' && unchanged()) || (open && plan === 'new' && server.doc?.draft)) { ui.tab = 'setup'; return; }
  await cutSketch();
}

/** Opens part `id` as a sketch. A saved part opens as it is saved: when its
 *  sketch was changed since, the operator says which of the two is meant. */
export async function editPart(id: string, contour?: number): Promise<void> {
  try {
    const current=server.doc?.draft;
    const joined=current?.parts.some(p=>p.id===id) && !!current.features.bridges?.connections.length;
    const part=server.doc?.library.parts.find(p=>p.id===id);
    const kept=!!part && listed(part);
    const own=joined ? undefined : sketchStore.documentOf(id);
    // A part only made to cut its sketch is that sketch, with whatever was
    // drawn on it since: never set back to what was cut.
    if(own && !kept && await sketchStore.openDocument(own.id)) { ui.setupPanel = null; ui.tab = 'sketch'; return; }
    const {name,drawing,sketch} = await api.partDrawing(id);
    const replacement=!!current?.parts.some(p=>p.id===id);
    // Bridges set in the job become part of the drawing, so they stay when
    // the edited part replaces the old one.
    const bridged=replacement && current?.features.bridges?.connections.length ? (await api.bridgedPart(id)).drawing : null;
    // A DXF part as imported opens with its ellipses and splines as drawn.
    const exact=!bridged && !isSketch(sketch) && (own || contour === undefined) ? (await api.partSketchSource(id).catch(() => null))?.curves ?? null : null;
    const saved=bridged ? fromDrawing(bridged) : isSketch(sketch)?sketch:exact?fromSource(exact):fromDrawing(drawing);
    const left=own ? await sketchStore.full(own.id) : null;
    const same=!!left && toDxf(primaryRelations(left.sketch)) === toDxf(primaryRelations(saved));
    const meant=!left || same ? 'confirm' : await ui.choose({
      title: t('The sketch was changed since'),
      body: t('The sketch of “{0}” was changed after the part was saved. Which one do you want to edit?', name),
      confirm: t('The saved part'), other: t('The changed sketch'),
    });
    if(!meant) return;
    if(left && (same || meant === 'other')) {
      await sketchStore.openDocument(left.id);
      if(same) drawnAs(id,sketchStore.sketch);
      ui.setupPanel = null; ui.tab = 'sketch';
      return;
    }
    sketchStore.begin(saved,name,replacement?'replace':'new',id,replacement?current?.key:undefined,part?.folder ?? ui.folder,kept);
    drawnAs(id,sketchStore.sketch);
    if(!bridged && !sketch && contour !== undefined && drawing.contours[contour]) {
      const first=drawing.contours.slice(0,contour).reduce((n,c)=>n+c.curves.length,0);
      sketchStore.select(sketchStore.sketch.entities.slice(first,first+drawing.contours[contour]!.curves.length).map(e=>e.id));
    }
    ui.setupPanel = null; ui.tab = 'sketch';
    if(bridged) ui.say(t('The job’s bridges are drawn into the sketch; saving replaces the part with them in it.'));
    // A drawing of many short pieces (splines, scans) is heavy to edit; say what simplifying would leave.
    const curves=drawing.contours.reduce((n,c)=>n+c.curves.length,0);
    if(!sketch && !bridged && !exact && curves>MANY_CURVES) void simplifyHint(id,curves);
  } catch (error) { ui.say(explain(error),true); }
}

/** How many curves of a drawing make editing it as a sketch slow. */
const MANY_CURVES = 150;
async function simplifyHint(id: string, curves: number): Promise<void> {
  try {
    const view = await api.simplifyPart(id, 0.05, false);
    if (view.curves_after < curves * 0.6) ui.say(t('This drawing has {0} lines and arcs. Parts › Simplify drawing (0.05 mm) would leave {1}; simplify first for a lighter sketch.', curves, view.curves_after), false, true);
  } catch { /* only a hint */ }
}
