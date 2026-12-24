import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SketchStore } from './store.svelte';
import { addPoint, emptySketch, type Sketch } from './model';

vi.mock('./solver', () => ({ solverReady: () => false, freedom: vi.fn(), solveEdit: vi.fn(), solve: vi.fn() }));

beforeEach(() => {
  vi.useFakeTimers();
  const data = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (key: string) => data.get(key) ?? null, setItem: (key: string, value: string) => data.set(key, value) });
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

/** A sketch with something on it. */
const drawn = (x = 3): Sketch => { const s = emptySketch(); addPoint(s, x, 4); return s; };
const names = (store: SketchStore) => store.documents.map((d) => d.name);

it('keeps named sketches, source bindings and constraints across switches and reloads', () => {
  const a = emptySketch();
  const p = addPoint(a, 3, 4);
  a.constraints.push({ id: a.next++, kind: 'fix', point: p });
  const store = new SketchStore();
  store.begin(a, 'A', 'replace', 'part', 'job');
  const id = store.activeDocument;
  store.begin(drawn(), 'B', 'new');
  void store.openDocument(id);
  expect(store.sketch.constraints).toEqual(a.constraints);
  expect(store.sourcePart).toBe('part');
  expect(store.canUndo).toBe(false);
  const loaded = new SketchStore();
  expect(loaded.name).toBe('A');
  expect(loaded.target).toBe('replace');
  expect(loaded.jobKey).toBe('job');
  expect(names(loaded)).toContain('B');
});

it('removes only the selected saved sketch and restores it after reload', () => {
  const store = new SketchStore();
  store.begin(emptySketch(), 'A', 'replace', 'part', 'job');
  const id = store.activeDocument;
  store.begin(drawn(), 'B', 'new');
  void store.openDocument(id);
  store.removeDocument();
  expect(store.documents.some((d) => d.id === id)).toBe(false);
  expect(names(store)).toContain('B');
  const reopened = new SketchStore();
  expect(reopened.documents.some((d) => d.id === id)).toBe(false);
  reopened.restoreDocument();
  expect(reopened.activeDocument).toBe(id);
  expect(reopened.name).toBe('A');
  expect(reopened.sourcePart).toBe('part');
  expect(reopened.jobKey).toBe('job');
});

it('lists a new sketch only once something is drawn', () => {
  const store = new SketchStore();
  store.begin(emptySketch(), 'Blank', 'new');
  expect(store.kept).toBe(false);
  expect(names(store)).not.toContain('Blank');
  store.commit(drawn());
  expect(store.kept).toBe(true);
  expect(names(store)).toEqual(['Blank']);
});

it('overwrites the sketch with every change instead of adding another', () => {
  const store = new SketchStore();
  store.begin(drawn(1), 'A', 'new');
  const id = store.activeDocument;
  store.commit(drawn(2));
  store.commit(drawn(9));
  store.bindPart('part');
  expect(store.documents).toHaveLength(1);
  expect(store.documents[0]!.id).toBe(id);
  expect(new SketchStore().sketch).toEqual(store.sketch);
});

it('remembers the saved part while other versions of it are cut', () => {
  const store = new SketchStore();
  store.begin(drawn(1), 'A', 'new', 'saved', undefined, null, true);
  const id = store.activeDocument;
  store.commit(drawn(2));
  store.bindPart('cut');
  expect([store.sourcePart, store.savedPart]).toEqual(['cut', 'saved']);
  // Either part leads back to the one sketch, also after a restart.
  const reopened = new SketchStore();
  expect(reopened.savedPart).toBe('saved');
  expect(reopened.documentOf('saved')?.id).toBe(id);
  expect(reopened.documentOf('cut')?.id).toBe(id);
  // The saved part opened again goes over its sketch, one Undo away from what was drawn.
  reopened.begin(drawn(1), 'A', 'new', 'saved', undefined, null, true);
  expect(reopened.activeDocument).toBe(id);
  expect(reopened.documents).toHaveLength(1);
  reopened.undo();
  expect(reopened.sketch).toEqual(store.sketch);
  // A sketch not opened from a saved part has none.
  store.begin(drawn(3), 'B', 'new');
  expect(store.savedPart).toBeUndefined();
});

it('leaves the original alone once a copy is made', () => {
  const store = new SketchStore();
  store.begin(drawn(1), 'A', 'new', 'part');
  const id = store.activeDocument;
  const before = JSON.stringify(store.sketch);
  store.duplicate();
  expect(store.activeDocument).not.toBe(id);
  // The copy is a sketch of its own: cutting it never replaces the original's part.
  expect(store.sourcePart).toBeUndefined();
  store.commit(drawn(7));
  expect(store.documents).toHaveLength(2);
  expect(JSON.stringify(store.documents.find((d) => d.id === id)!.sketch)).toBe(before);
});

it('sends the last edit of a sketch even when another is opened at once', async () => {
  const sent: string[] = [];
  vi.stubGlobal('location', { protocol: 'http:' });
  vi.stubGlobal('fetch', async (path: string, init: { method: string; body?: string }) => {
    if (init.method === 'POST') sent.push(`${(JSON.parse(init.body!) as { name: string }).name}:${path}`);
    return { ok: true, json: async () => (init.method === 'GET' ? { sketches: [] } : { updated: 1 }) };
  });
  const store = new SketchStore();
  store.begin(drawn(1), 'A', 'new');
  store.commit(drawn(2));
  store.begin(drawn(3), 'B', 'new');
  await vi.advanceTimersByTimeAsync(1000);
  expect(sent.some((s) => s.startsWith('A:'))).toBe(true);
  expect(sent.some((s) => s.startsWith('B:'))).toBe(true);
});
