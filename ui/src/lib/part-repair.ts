// Parts for the repair window: one of the lists, or one of the open job.
import { api } from '../api/client';
import type { Contour, PartView } from '../api';
import { t } from '../i18n/index';
import { listed, partChange, shownTags } from './library-parts';
import { ui } from '../stores/ui.svelte';
import { worthwhile, type Repairable, type RepairOptions } from './repair';
import { freePartName } from './sketch-cut.svelte';

const drawingOf = async (id: string): Promise<Contour[]> => (await api.partDrawing(id)).drawing.contours;

/** A part of the lists: repaired in its place, or as a copy beside it. */
export async function repairPart(part: PartView): Promise<Repairable> {
  const saved = (id: string, name: string): void => { ui.selected = id; ui.say(t('Saved in Parts: {0}', name)); };
  const keep = async (name: string, options: RepairOptions): Promise<string> => {
    const { part: id } = await api.repairPart(part.id, { ...options, name });
    await api.updatePart(id!, partChange(name, part.folder, { ...part, favourite: part.favourite && name === part.name }, true));
    return id!;
  };
  return {
    contours: await drawingOf(part.id),
    ask: (options) => api.repairPart(part.id, options),
    ways: [
      { label: t('Save as a copy'), run: async (_, options) => { const name = freePartName(t('{0} repaired', part.name)); saved(await keep(name, options), name); } },
      { label: t('Overwrite'), run: async (_, options) => {
        const id = await keep(part.name, options);
        // Saved jobs keep the drawing they were saved with.
        await api.updatePart(part.id, { tags: shownTags(part.tags, false), favourite: false });
        saved(id, part.name);
      } },
    ],
  };
}

/** A part of the open job: the job goes on with the repaired drawing, the
 *  part among the parts stays as it is. */
export async function repairInJob(part: PartView, swap: (id: string) => Promise<void>): Promise<Repairable> {
  return {
    contours: await drawingOf(part.id),
    ask: (options) => api.repairPart(part.id, options),
    ways: [{ label: t('Apply'), run: async (_, options) => {
      const { part: id } = await api.repairPart(part.id, { ...options, name: part.name });
      await api.updatePart(id!, partChange(part.name, part.folder, part, false));
      await swap(id!);
    } }],
  };
}

/** Whether a part is only there to cut a sketch, which is what to repair. */
export const drawnAsSketch = (part: PartView | undefined): boolean => !!part && !listed(part) && part.sketch_only;

/** Offers the repair of a part that was just imported; false when there is
 *  nothing worth it. */
export async function offerPartRepair(id: string): Promise<boolean> {
  const view = await api.repairPart(id, {}).catch(() => null);
  const why = view && worthwhile({ contours: await drawingOf(id) }, view);
  if (why) ui.offer(why, t('Repair'), () => { ui.repair = { part: id }; });
  return !!why;
}
