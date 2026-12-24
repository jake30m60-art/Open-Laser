// What was deleted in Setup leaves the sketch too. The job says which contours
// of the sketch's part are still on the sheet; the lines of all others go, as
// one step that Undo in the sketch takes back.
import { api } from '../api/client';
import { t } from '../i18n/index';
import { cad } from '../sketch/cad-session.svelte';
import { clone, remove } from '../sketch/model';
import { sketchStore as store } from '../sketch/store.svelte';
import { server } from '../stores/server.svelte';
import { ui } from '../stores/ui.svelte';
import { explain } from './format';
import { drawnAs, swapInJob } from './sketch-cut.svelte';
import { curvesOf, takenOff } from './taken-off';

let busy = false;
/** Takes the contours deleted in Setup out of the open sketch, and gives the
 *  job the drawing without them, so that undone here they come back there. */
export async function trimToJob(): Promise<void> {
  const draft = server.doc?.draft, id = store.sourcePart;
  if (busy || !draft || !id || ui.sheetSketch) return;
  const gone = takenOff(draft, id);
  if (!gone.length) return;
  busy = true;
  try {
    const document = store.activeDocument;
    const { drawing } = await api.partDrawing(id);
    if (store.activeDocument !== document) return;
    if (cad.active) {
      if (!await cad.drop((sketch) => curvesOf(sketch, drawing, gone))) return;
      await store.flush();
    } else {
      const ids = curvesOf(store.sketch, drawing, gone);
      if (!ids.length) return;
      const next = clone(store.sketch);
      remove(next, ids);
      store.commit(next);
    }
    if (store.activeDocument !== document) return;
    // Its bridges are drawn into the sketch; they go over with the next change.
    if (draft.features.bridges?.connections.length) return;
    await swapInJob();
    drawnAs(store.sourcePart!, store.sketch);
  } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
}
