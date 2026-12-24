// A drawing file as lines for a sketch. The server reads it as it reads a
// part, but only its lines are wanted: no part of its own stays behind.
import { api } from '../api/client';
import { fromSource } from '../sketch/from-source';
import { appendDrawing } from '../sketch/append-drawing';
import { emptySketch, type Sketch } from '../sketch/model';
import { server } from '../stores/server.svelte';

export async function importedSketch(file: File): Promise<{ sketch: Sketch; warnings: string[] }> {
  const known = server.doc?.library.parts.map((part) => part.id) ?? [];
  const { id, warnings } = await api.importPart(file.name, await file.arrayBuffer());
  try {
    const exact = (await api.partSketchSource(id).catch(() => null))?.curves;
    if (exact) return { sketch: fromSource(exact), warnings: warnings ?? [] };
    const sketch = emptySketch();
    appendDrawing(sketch, (await api.partDrawing(id)).drawing);
    return { sketch, warnings: warnings ?? [] };
  } finally {
    if (!known.includes(id)) await api.removePart(id).catch(() => undefined);
  }
}
