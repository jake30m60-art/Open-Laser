// One drawing, one part: a sketch sent again replaces the part it made the
// last time instead of piling another copy of it up in the parts list.
import { api } from '../api/client';
import { isSketch } from '../sketch/model';
import { server } from '../stores/server.svelte';

/** Files the new version `id` in `folder` (the sketch's project) or, with
 *  none, where `old` was filed, and removes `old` when a sketch made it. A
 *  drawing imported from a file stays, and so does any part a saved job
 *  still uses (the server refuses to remove it). */
export async function supersede(old: string | undefined, id: string, folder: string | null = null): Promise<void> {
  const before = old && old !== id ? server.doc?.library.parts.find((p) => p.id === old) : undefined;
  const target = folder ?? before?.folder ?? null;
  if (target) await api.updatePart(id, { folder: target }).catch(() => undefined);
  if (!before) return;
  const source = await api.partDrawing(before.id).catch(() => null);
  if (!isSketch(source?.sketch)) return;
  await api.removePart(before.id).catch(() => undefined);
}
