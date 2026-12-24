// Bend reliefs laid in the Prepare tab, all in the bend panel: a tap on a
// line drawn in the part takes it as the bend line (two taps on opposite
// edges lay one where none is drawn). The line is not cut; the slots that
// replace it are shown live on every copy of the part and follow the values
// in the panel until they are applied. Applying cuts them into the part and
// puts the changed part in the job; the panel stays open for the next line.
import { api } from '../api/client';
import type { DraftView, PickView } from '../api';
import { bendRelief, type BendOptions } from '../sketch/bend-relief';
import { toDxf } from '../sketch/dxf';
import { fromDrawing } from '../sketch/from-drawing';
import { distanceTo, shapeOf } from '../sketch/geometry';
import { addEntity, addPoint, isSketch, pointsOf, type Id, type Sketch } from '../sketch/model';
import { server } from '../stores/server.svelte';
import { bendTarget, partOf, unplace } from './bend-in-job';

type Point = [number, number];

export interface BendLine {
  a: Point;
  b: Point;
  /** The line drawn in the part that marks the bend, or none when two edge taps laid it. */
  line: Id | null;
  /** Its source contour in the job drawing, hidden while the bend is shown. */
  source: number | null;
}

export interface BendPreview {
  /** The curves of the slots, in the part's own coordinates. */
  slots: Point[][];
  /** The bend lines themselves. */
  lines: [Point, Point][];
  count: number;
  narrowest: number;
  error: string | null;
}

/** A line drawn on its own in the sketch under `at`: no other curve shares
 *  its ends, so it marks something rather than outlining the part. */
export function loneLineAt(sketch: Sketch, at: Point, tolerance: number): Id | null {
  const used = new Map<Id, number>();
  for (const e of sketch.entities) if (!e.construction) for (const p of pointsOf(e)) used.set(p, (used.get(p) ?? 0) + 1);
  let best: { id: Id; d: number } | null = null;
  for (const e of sketch.entities) {
    if (e.kind !== 'line' || e.construction || used.get(e.a) !== 1 || used.get(e.b) !== 1) continue;
    const d = distanceTo(shapeOf(sketch, e), { x: at[0], y: at[1] });
    if (d <= tolerance && (!best || d < best.d)) best = { id: e.id, d };
  }
  return best?.id ?? null;
}

/** Cuts every bend line into `base` one after the other, so later slots keep
 *  clear of earlier ones. */
export function cutBends(base: Sketch, lines: BendLine[], options: BendOptions): { sketch: Sketch; created: Id[]; count: number; narrowest: number } | { error: string } {
  let sketch = base;
  const created: Id[] = [];
  let count = 0, narrowest = Infinity;
  for (const bend of lines) {
    const s = sketch === base ? structuredClone(base) : sketch;
    const line = bend.line ?? addEntity(s, { kind: 'line', a: addPoint(s, bend.a[0], bend.a[1]), b: addPoint(s, bend.b[0], bend.b[1]) });
    const result = bendRelief(s, line, options);
    if ('error' in result) return result;
    sketch = result.sketch;
    created.push(...result.created);
    count += result.slots;
    narrowest = Math.min(narrowest, result.narrowest);
  }
  return { sketch, created, count, narrowest };
}

/** Every created curve as a polyline, closely enough to draw it. */
function curvePaths(sketch: Sketch, created: Id[]): Point[][] {
  const out: Point[][] = [];
  for (const id of created) {
    const e = sketch.entities.find((x) => x.id === id);
    if (!e) continue;
    const s = shapeOf(sketch, e);
    if (s.kind === 'line') out.push([[s.a.x, s.a.y], [s.b.x, s.b.y]]);
    else if (s.kind === 'arc') {
      let span = s.end - s.start;
      while (span <= 0) span += 2 * Math.PI;
      const n = Math.max(4, Math.ceil(span / 0.2));
      out.push(Array.from({ length: n + 1 }, (_, i) => { const t = s.start + (span * i) / n; return [s.c.x + s.r * Math.cos(t), s.c.y + s.r * Math.sin(t)] as Point; }));
    } else if (s.kind === 'poly') out.push(s.pts.map((p) => [p.x, p.y] as Point));
  }
  return out;
}

class BendSession {
  /** The part the bend lines lie on. */
  part = $state<string | null>(null);
  name = '';
  base = $state.raw<Sketch | null>(null);
  lines = $state<BendLine[]>([]);
  /** The first end of a bend line laid by two edge taps. */
  first = $state<PickView | null>(null);
  busy = $state(false);
  /** Parts made here, with the part each one came from, for tidying up. */
  private made = new Map<string, string>();

  private shown: { base: Sketch; lines: BendLine[]; options: string; preview: BendPreview } | null = null;

  /** What the bend lines would cut with `options`; the panel and the sheet
   *  both ask, so the last answer is kept. */
  preview(options: BendOptions): BendPreview | null {
    const base = this.base, list = this.lines;
    if (!base || !list.length) return null;
    const key = JSON.stringify(options);
    if (this.shown && this.shown.base === base && this.shown.lines === list && this.shown.options === key) return this.shown.preview;
    const lines = list.map((l) => [l.a, l.b] as [Point, Point]);
    const cut = cutBends(base, list, options);
    const preview = 'error' in cut
      ? { slots: [], lines, count: 0, narrowest: 0, error: cut.error }
      : { slots: curvePaths(cut.sketch, cut.created), lines, count: cut.count, narrowest: cut.narrowest, error: null };
    this.shown = { base, lines: list, options: key, preview };
    return preview;
  }

  private async load(part: string): Promise<Sketch> {
    if (this.part === part && this.base) return this.base;
    const { name, drawing, sketch } = await api.partDrawing(part);
    this.part = part;
    this.name = name;
    this.base = isSketch(sketch) ? structuredClone({ ...sketch, cad: undefined }) : fromDrawing(drawing);
    this.lines = [];
    this.first = null;
    return this.base;
  }

  /** A tap on the job snapped to a contour. Returns a message for the user, if any. */
  async tap(draft: DraftView, pick: PickView, tolerance: number): Promise<string | null> {
    const placed = draft.placed[pick.owner];
    const part = placed && partOf(draft, placed.source);
    if (!placed || !part) return 'Tap a line of a part.';
    if (this.part && this.part !== part.id && this.lines.length) return 'Apply or discard the bend lines on the other part first.';
    const base = await this.load(part.id);
    if (!this.first) {
      const line = loneLineAt(base, unplace(placed.transform, pick.point), Math.max(0.1, tolerance));
      if (line !== null) {
        const e = base.entities.find((x) => x.id === line)!;
        if (e.kind !== 'line') return null;
        if (this.lines.some((l) => l.line === line)) return 'This line is already a bend line.';
        const a = base.points.find((p) => p.id === e.a)!, b = base.points.find((p) => p.id === e.b)!;
        this.lines = [...this.lines, { a: [a.x, a.y], b: [b.x, b.y], line, source: placed.source }];
        return null;
      }
      this.first = pick;
      return null;
    }
    const target = bendTarget(draft, this.first, pick);
    this.first = null;
    if ('error' in target) return target.error;
    this.lines = [...this.lines, { a: target.a, b: target.b, line: null, source: null }];
    return null;
  }

  undoLast(): void {
    if (this.first) this.first = null;
    else this.lines = this.lines.slice(0, -1);
  }

  discard(): void {
    this.lines = [];
    this.first = null;
  }

  /** Cuts the bend lines into the part and puts it in the job in place of the old one. */
  async apply(draft: DraftView, options: BendOptions): Promise<{ slots: number; narrowest: number }> {
    const part = this.part, base = this.base;
    if (!part || !base || !this.lines.length) throw new Error('Pick a bend line first.');
    const cut = cutBends(base, this.lines, options);
    if ('error' in cut) throw new Error(cut.error);
    this.busy = true;
    try {
      const bytes = new TextEncoder().encode(toDxf(cut.sketch));
      const fileName = `${this.name.replace(/[\\/:*?"<>|]/g, ' ').trim() || 'Part'}.dxf`;
      const { id } = await api.importPart(fileName, bytes.buffer as ArrayBuffer);
      await api.savePartSketch(id, cut.sketch);
      await api.replaceDraftPart(part, id, draft.revision);
      this.made.set(id, this.made.get(part) ?? part);
      // The next bend goes on the changed part, with the bent drawing as its base.
      this.part = id;
      this.base = cut.sketch;
      this.lines = [];
      this.first = null;
      return { slots: cut.count, narrowest: cut.narrowest };
    } finally {
      this.busy = false;
    }
  }

  /** Ends bending: of every part made here, and the part they came from,
   *  only the one the job holds stays, filed where the first one was; the
   *  rest would only pile up in the parts list. A drawing imported from a
   *  file is kept even so, and nothing is removed when the job holds none
   *  of them (another job was opened meanwhile). */
  async finish(draft: DraftView | null): Promise<void> {
    const made = this.made;
    this.made = new Map();
    this.part = null;
    this.base = null;
    this.lines = [];
    this.first = null;
    if (!made.size || !draft) return;
    const inJob = new Set(draft.parts.map((p) => p.id));
    const chains = new Map<string, string[]>();
    for (const [id, origin] of made) chains.set(origin, [...(chains.get(origin) ?? []), id]);
    for (const [origin, ids] of chains) {
      const kept = [origin, ...ids].find((id) => inJob.has(id));
      if (!kept) continue;
      const folder = server.doc?.library.parts.find((p) => p.id === origin)?.folder ?? null;
      if (folder && kept !== origin) await api.updatePart(kept, { folder }).catch(() => undefined);
      for (const id of ids) if (id !== kept) await api.removePart(id).catch(() => undefined);
      if (kept !== origin) {
        const source = await api.partDrawing(origin).catch(() => null);
        if (isSketch(source?.sketch)) await api.removePart(origin).catch(() => undefined);
      }
    }
  }
}

export const bendSession = new BendSession();
