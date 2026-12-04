import { describe, expect, it } from 'vitest';
import { bendDefaults, bendLayout, bendRelief, narrowest, slotOutline } from './bend-relief';
import { distanceTo, type Shape, type Vec } from './geometry';
import { addEntity, addPoint, emptySketch, point, type Sketch } from './model';

const a: Vec = { x: 0, y: 0 }, b: Vec = { x: 100, y: 0 };
const ends = (s: Shape): [Vec, Vec] => { if (s.kind === 'line') return [s.a, s.b]; if (s.kind === 'arc') return [polar(s, s.end), polar(s, s.start)]; throw new Error('slot outlines hold lines and arcs'); };
const polar = (s: Extract<Shape, { kind: 'arc' }>, t: number): Vec => ({ x: s.c.x + s.r * Math.cos(t), y: s.c.y + s.r * Math.sin(t) });

function withLine(from: Vec, to: Vec): { s: Sketch; line: number } {
  const s = emptySketch();
  const line = addEntity(s, { kind: 'line', a: addPoint(s, from.x, from.y), b: addPoint(s, to.x, to.y) });
  return { s, line };
}

describe('bend relief', () => {
  it('derives webs and hooks from the sheet thickness', () => {
    const o = bendDefaults(2);
    expect(o.web).toBe(2);
    expect(o.hook).toBe(7);
    expect(o.length).toBe(10);
    expect(o.truss).toBe(true);
    expect(o.angle).toBe(90);
    expect(o.slot).toBe(0.5);
  });

  it('widens the slot with the bend angle and lengthens the hooks', () => {
    // 2 · t/8 · tan(angle/2), rounded up to 0.05 mm.
    expect(bendDefaults(2, 85).slot).toBe(0.5);
    expect(bendDefaults(2, 45).slot).toBe(0.25);
    expect(bendDefaults(2, 135).slot).toBe(1.25);
    expect(bendDefaults(2, 135).hook).toBe(10.5);
    expect(bendDefaults(2, 30).hook).toBe(4);
    expect(bendDefaults(0.8, 30).slot).toBe(0.2);
    // Hooks reach about 1.5 · t to the side: flatter as they grow.
    expect(bendDefaults(2, 90).hookAngle).toBe(25);
    expect(bendDefaults(2, 135).hookAngle).toBe(17);
    expect(bendDefaults(2, 45).hookAngle).toBe(30);
    expect(bendDefaults(4, 90).margin).toBe(6);
  });

  it('refuses a bend angle outside 0° to 180°', () => {
    expect(bendLayout(a, b, { ...bendDefaults(2), angle: 180 })).toEqual({ error: 'The bend angle must lie between 0° and 180°.' });
  });

  it('keeps the margin at both ends and fills the line between', () => {
    const o = bendDefaults(2);
    const layout = bendLayout(a, b, o);
    if ('error' in layout) throw new Error(layout.error);
    const first = layout.paths[0]!, last = layout.paths[layout.paths.length - 1]!;
    // The outer slots have no hook towards the edge, and their round ends stop at the margin.
    expect(first[0]!.x - o.slot / 2).toBeCloseTo(o.margin, 6);
    expect(100 - (last[last.length - 1]!.x + o.slot / 2)).toBeCloseTo(o.margin, 6);
    expect(first[0]!.y).toBe(0);
    expect(layout.paths.length).toBeGreaterThan(4);
    expect(layout.straight).toBeGreaterThan(7);
    expect(layout.straight).toBeLessThan(13);
  });

  it('alternates the lean of the webs for a truss and keeps it for the plain layout', () => {
    const sides = (truss: boolean) => {
      const l = bendLayout(a, b, { ...bendDefaults(2), truss });
      if ('error' in l) throw new Error(l.error);
      return l.paths.slice(0, -1).map((p) => Math.sign(p[p.length - 1]!.y));
    };
    expect(sides(true)).toEqual(sides(true).map((_, i) => (i % 2 ? -1 : 1)));
    expect(new Set(sides(false))).toEqual(new Set([1]));
  });

  it('draws each slot as one closed outline of the slot width', () => {
    const o = bendDefaults(2);
    const l = bendLayout(a, b, o);
    if ('error' in l) throw new Error(l.error);
    for (const path of l.paths) {
      const outline = slotOutline(path, o.slot);
      for (let i = 0; i < outline.length; i++) {
        const [, end] = ends(outline[i]!);
        const [start] = ends(outline[(i + 1) % outline.length]!);
        expect(Math.hypot(end.x - start.x, end.y - start.y)).toBeLessThan(1e-9);
      }
      // Every side lies half the slot width from the centre line.
      for (const s of outline) if (s.kind === 'line') {
        const m = { x: (s.a.x + s.b.x) / 2, y: (s.a.y + s.b.y) / 2 };
        const d = Math.min(...path.slice(1).map((q, i) => distanceTo({ kind: 'line', a: path[i]!, b: q }, m)));
        expect(d).toBeCloseTo(o.slot / 2, 6);
      }
    }
  });

  it('leaves every web as wide as asked on a free line', () => {
    const o = bendDefaults(2);
    const l = bendLayout(a, b, o);
    if ('error' in l) throw new Error(l.error);
    expect(narrowest(l.paths.map((p) => slotOutline(p, o.slot)), [])).toBeGreaterThanOrEqual(o.web - 0.02);
  });

  it('turns the bend line into construction and adds closed slots', () => {
    const { s, line } = withLine(a, b);
    const r = bendRelief(s, line, bendDefaults(2));
    if ('error' in r) throw new Error(r.error);
    expect(r.sketch.entities.find((e) => e.id === line)!.construction).toBe(true);
    expect(s.entities.find((e) => e.id === line)!.construction).toBeUndefined();
    // Each corner point is shared by exactly two curves: the outlines are closed.
    const uses = new Map<number, number>();
    for (const e of r.sketch.entities) if (e.kind === 'line' || e.kind === 'arc') for (const p of [e.a, e.b]) uses.set(p, (uses.get(p) ?? 0) + 1);
    for (const e of r.sketch.entities.filter((x) => r.created.includes(x.id))) {
      if (e.kind === 'line' || e.kind === 'arc') for (const p of [e.a, e.b]) expect(uses.get(p)).toBe(2);
      if (e.kind === 'arc') expect(Math.hypot(point(r.sketch, e.a).x - point(r.sketch, e.c).x, point(r.sketch, e.a).y - point(r.sketch, e.c).y)).toBeCloseTo(0.25, 9);
    }
    expect(r.slots).toBeGreaterThan(4);
  });

  it('flattens the hooks when other cuts come too near', () => {
    const { s, line } = withLine(a, b);
    // A long cut 5 mm beside the bend line, as a row of grid slots would be.
    addEntity(s, { kind: 'line', a: addPoint(s, 0, 5), b: addPoint(s, 100, 5) });
    const steep = bendRelief(s, line, bendDefaults(2), false);
    const flat = bendRelief(s, line, bendDefaults(2), true);
    if ('error' in steep || 'error' in flat) throw new Error('no relief');
    expect(steep.narrowest).toBeLessThan(2);
    expect(flat.hookAngle).toBeLessThan(25);
    expect(flat.narrowest).toBeGreaterThanOrEqual(2 - 1e-6);
  });

  it('refuses a line too short for its margins', () => {
    const { s, line } = withLine(a, { x: 5, y: 0 });
    expect(bendRelief(s, line, bendDefaults(2))).toEqual({ error: 'The bend line is too short for this margin.' });
  });
});
