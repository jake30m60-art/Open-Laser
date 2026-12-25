// The one thing to do next while a job is prepared, in the order it is
// usually done: a part, its material, the recipe of each engraved layer, what
// keeps it from being cut, and then on to the machine.
import type { DraftView } from '../api';
import { t } from '../i18n/index';
import { layerLabel } from './drawing-layers';
import { plain } from './plain';

export interface SetupStep {
  kind: 'part' | 'material' | 'layer' | 'large' | 'problem' | 'ready';
  text: string;
  /** The layer that has no recipe yet. */
  layer?: string;
}

type Job = Pick<DraftView, 'placed' | 'recipe' | 'layers' | 'error'>;

/** Null while the paths are worked out: what was said before still holds.
 *  `large` is a job longer than the table that is not divided yet. */
export function setupStep(draft: Job, ready: boolean, reason: string | null, large = false): SetupStep | null {
  if (!draft.placed.length) return { kind: 'part', text: t('Next: add a part') };
  const cut = draft.layers.filter((layer) => layer.output);
  if (!draft.recipe && !(cut.length && cut.every((layer) => layer.recipe))) return { kind: 'material', text: t('Next: choose the material') };
  const missing = cut.find((layer) => !layer.chosen);
  if (missing) {
    const name = layerLabel(missing.name);
    return { kind: 'layer', layer: missing.name, text: missing.mode === 'mark' ? t('Next: engraving recipe for {0}', name) : t('Next: recipe for {0}', name) };
  }
  if (draft.error === 'preparing geometry') return null;
  if (draft.error) return { kind: 'problem', text: plain(draft.error).text };
  if (!ready) return reason ? { kind: 'problem', text: plain(reason).text } : null;
  if (large) return { kind: 'large', text: t('Next: divide it under Large format') };
  return { kind: 'ready', text: t('All set for the machine') };
}
