// The open sketch for the repair window, whichever sketcher shows it. One
// step takes the repair back.
import { api } from '../api/client';
import type { RepairView } from '../api';
import { t } from '../i18n/index';
import { cad } from '../sketch/cad-session.svelte';
import { fromDrawing } from '../sketch/from-drawing';
import type { Id, Sketch } from '../sketch/model';
import { singles, withRepaired } from '../sketch/singles';
import { sketchStore as store } from '../sketch/store.svelte';
import { ui } from '../stores/ui.svelte';
import { worthwhile, type Repairable } from './repair';

function repairable(sketch: Sketch, related: boolean, swap: (gone: Id[], view: RepairView) => Promise<void>): Repairable {
  const { contours, of, exact } = singles(sketch);
  return {
    contours, exact, related,
    ask: (options) => api.repairDrawing(contours, exact, options),
    ways: [{ label: t('Apply'), run: async (view) => {
      await swap(view.removed.map((at) => of[at]!), view);
      ui.say(t('Drawing repaired. Undo takes it back.'));
    } }],
  };
}

export async function repairableSketch(): Promise<Repairable> {
  if (!cad.active) {
    return repairable(store.sketch, store.sketch.constraints.length > 0, async (gone, view) => store.commit(withRepaired(store.sketch, gone, view.added)));
  }
  const { sketch, ids, held } = await cad.lines();
  return repairable(sketch, held, (gone, view) => cad.swap(gone.map((id) => ids.get(id)!), fromDrawing({ contours: view.added })));
}

/** Offers the repair for a sketch that just came from a file or a part, when
 *  it is worth it. */
export async function offerRepair(sketch: Sketch): Promise<void> {
  const id = store.activeDocument, meant = (): boolean => ui.tab === 'sketch' && store.activeDocument === id;
  const { contours, exact } = singles(sketch);
  // Only a hint: without an answer there is none.
  const view = contours.length ? await api.repairDrawing(contours, exact, {}).catch(() => null) : null;
  const why = view && worthwhile({ contours, exact }, view);
  if (why && meant()) ui.offer(why, t('Repair'), () => { ui.repair = 'sketch'; }, meant);
}
