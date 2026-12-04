// One drawing, one part: a sketch sent again replaces the part it made the
// last time instead of piling another copy of it up in the parts list.
import { api } from '../api/client';
import { isSketch } from '../sketch/model';
import { server } from '../stores/server.svelte';

/** Puts the new version `id` where `old` was filed and removes `old` when a
 *  sketch made it. A drawing imported from a file stays, and so does any
 *  part a saved job still uses (the server refuses to remove it). */
export async function supersede(old: string | undefined, id: string): Promise<void> {
  if (!old || old === id) return;
  const before = server.doc?.library.parts.find((p) => p.id === old);
  if (!before) return;
  if (before.folder) await api.updatePart(id, { folder: before.folder }).catch(() => undefined);
  const source = await api.partDrawing(old).catch(() => null);
  if (!isSketch(source?.sketch)) return;
  await api.removePart(old).catch(() => undefined);
}
