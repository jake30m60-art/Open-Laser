import { beforeAll, expect, it } from 'vitest';
import { addConstraint, emptySketch, point, type Sketch } from './model';
import { createTool, type ToolId } from './tools';
import { initSolver, solve, solveEdit } from './solver';
import { snap } from './snap';
beforeAll(async () => { await initSolver(); });
function draw(s: Sketch, id: ToolId, clicks: [number, number][]) {
  const t = createTool(id);
  for (const [x, y] of clicks) { const sn = snap(s, { x, y }, { reach: 0.5, grid: 1, anchor: t.anchor() }); t.move(sn); t.click(s, t.resolve(sn, {}), {}); }
}
/** Lines drawn between edge midpoints stay centred when the rectangle is
 *  resized, without the automatic-relations option. */
it('midlines follow a resized rectangle and its corner stays', () => {
  const s = emptySketch();
  draw(s, 'rect2', [[0, 0], [50, 30]]);
  const rect = s.entities.length;
  draw(s, 'line', [[25, 0], [25, 30]]);
  draw(s, 'line', [[0, 15], [50, 15]]);
  const lines = s.entities.filter((e) => e.kind === 'line') as Extract<Sketch['entities'][number], { kind: 'line' }>[];
  const bottom = lines.find((e) => point(s, e.a).y === 0 && point(s, e.b).y === 0)!;
  const left = lines.find((e) => point(s, e.a).x === 0 && point(s, e.b).x === 0)!;
  addConstraint(s, { kind: 'distance', a: bottom.a, b: bottom.b, axis: 'horizontal', value: 50, at: [0, 0] });
  addConstraint(s, { kind: 'distance', a: left.a, b: left.b, axis: 'vertical', value: 30, at: [0, 0] });
  expect(solve(s).redundant).toEqual([]);
  const w = structuredClone(s);
  (w.constraints.at(-2) as { value: number }).value = 80;
  const wide = solveEdit(s, w);
  expect(wide.ok).toBe(true);
  const h = structuredClone(wide.sketch);
  (h.constraints.at(-1) as { value: number }).value = 40;
  const done = solveEdit(wide.sketch, h);
  expect(done.ok).toBe(true);
  const q = done.sketch;
  const at = (id: number) => { const p = point(q, id); return [Math.round(p.x * 1e6) / 1e6 + 0, Math.round(p.y * 1e6) / 1e6 + 0]; };
  const [vertical, horizontal] = q.entities.slice(rect).filter((e) => e.kind === 'line') as typeof lines;
  expect([at(vertical!.a), at(vertical!.b)]).toEqual([[40, 0], [40, 40]]);
  expect([at(horizontal!.a), at(horizontal!.b)]).toEqual([[0, 20], [80, 20]]);
  expect(at(bottom.a)).toEqual([0, 0]);
});
