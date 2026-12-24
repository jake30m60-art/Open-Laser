// Which library parts the operator sees. A sketch that is cut needs a part
// for the job to refer to, but the sketch stands for it: the part shows up
// among the parts only once it is saved as one.
import type { ItemChange, PartView } from '../api';

/** The server's tag for a part made only to cut a sketch (sketch_store.rs). */
export const SKETCH_TAG = 'openlaser-skizze';

/** Whether the parts lists show the part. */
export const listed = (part: PartView): boolean => !part.calibration && !part.sketch_only;

/** The part's tags with it shown among the parts, or left out of them. */
export const shownTags = (tags: readonly string[], shown: boolean): string[] => {
  const rest = tags.filter((tag) => tag !== SKETCH_TAG);
  return shown ? rest : [...rest, SKETCH_TAG];
};

/** What a part made from a sketch is given: `name`, and what the operator
 *  gave `before`, the part it is a new version of. `keep` puts it among the
 *  parts, in the place of `before`. */
export function partChange(name: string, folder: string | null, before: PartView | undefined, keep: boolean): ItemChange {
  if (!before) return { name, folder, tags: shownTags([], keep) };
  return {
    name, folder: before.folder ?? folder, tags: shownTags(before.tags, keep),
    favourite: keep && before.favourite, notes: before.notes, quantity: before.quantity,
  };
}
