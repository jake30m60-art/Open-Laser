// The one thing to do next while a job is prepared, in the order it is
// usually done: a part, its material, the recipe of each engraved layer, what
// keeps it from being cut, and then on to the machine.
import type { DraftView, LaserMode } from '../api';
import { t } from '../i18n/index';
import { layerLabel } from './drawing-layers';
import { plain } from './plain';
import { numbered } from './job-parts';
import type { Outsize } from './sections';

export interface SetupStep {
  kind: 'part' | 'material' | 'layer' | 'save' | 'large' | 'problem' | 'ready';
  text: string;
  /** The layer that has no recipe yet. */
  layer?: string;
}

type Job = Pick<DraftView, 'placed' | 'recipe' | 'layers' | 'error' | 'sheets'>;

/** Null while the paths are worked out: what was said before still holds.
 *  `large` is what a job larger than the table needs that is not divided yet,
 *  `other` the laser it is for when the machine is set to the other one. */
export function setupStep(draft: Job, ready: boolean, reason: string | null, large: Outsize | null = null, other: LaserMode | null = null): SetupStep | null {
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
  if (large === 'too-wide') return { kind: 'large', text: t('Larger than the table in both directions, it cannot be divided') };
  if (large === 'turned') return { kind: 'large', text: t('Next: turn it by 90° under Large format') };
  // One sheet is divided at a time, and saving makes a job of each.
  if (large && numbered(draft)) return { kind: 'save', text: t('Next: save the sheets, then divide each under Large format') };
  if (large) return { kind: 'large', text: t('Next: divide it under Large format') };
  if (other) return { kind: 'problem', text: other === 'co2' ? t('Next: switch to the CO₂ laser') : t('Next: switch to the fiber laser') };
  return { kind: 'ready', text: t('All set for the machine') };
}
