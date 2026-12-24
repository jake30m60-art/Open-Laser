import { expect, it } from 'vitest';
import { groupedCurves } from './cad';
import { emptySketch, addEntity, addPoint, point, type Sketch } from './model';
import { singles, withRepaired } from './singles';

/** A square of four lines on layer CUT, sharing their corners. */
function square(): { sketch: Sketch; sides: number[] } {
  const sketch = emptySketch();
  const p = [[0, 0], [10, 0], [10, 10], [0, 10]].map(([x, y]) => addPoint(sketch, x!, y!));
  const sides = p.map((a, i) => addEntity(sketch, { kind: 'line', a, b: p[(i + 1) % 4]!, layer: 'CUT' }));
  return { sketch, sides };
}

it('hands over each line that gets cut, and tells which are exact curves', () => {
  const { sketch, sides } = square();
  addEntity(sketch, { kind: 'line', a: 1, b: 3, construction: true });
  const circle = addEntity(sketch, { kind: 'circle', c: addPoint(sketch, 30, 0), r: 4 });
  const arc = addEntity(sketch, { kind: 'arc', c: addPoint(sketch, 50, 0), a: addPoint(sketch, 55, 0), b: addPoint(sketch, 50, 5) });
  const spline = addEntity(sketch, { kind: 'spline', degree: 3, knots: [0, 0, 0, 0, 1, 1, 1, 1], poles: [[70, 0], [72, 8], [78, -8], [80, 0]].map(([x, y]) => addPoint(sketch, x!, y!)) });
  const { contours, of, exact } = singles(sketch);
  expect(of).toEqual([...sides, circle, arc, spline]);
  expect(exact).toEqual([6]);
  expect(contours[0]).toEqual({ layer: 'CUT', curves: [{ type: 'line', start: { x: 0, y: 0 }, end: { x: 10, y: 0 } }] });
  expect(contours[4]!.curves).toEqual([{ type: 'arc', center: { x: 30, y: 0 }, radius: 4, start_angle: 0, sweep: 2 * Math.PI }]);
  const turned = contours[5]!.curves[0]!;
  expect(turned.type === 'arc' && Math.abs(turned.sweep - Math.PI / 2) < 1e-9).toBe(true);
  expect(contours[6]!.curves.length).toBeGreaterThan(20);
});

it('puts new lines where the old ones were, joined to what stayed', () => {
  const { sketch, sides } = square();
  // One side becomes two that rise to a tip.
  const added = [{ layer: 'CUT', curves: [
    { type: 'line' as const, start: { x: 10, y: 10 }, end: { x: 5, y: 12 } },
    { type: 'line' as const, start: { x: 5, y: 12 }, end: { x: 0, y: 10 } },
  ] }];
  const next = withRepaired(sketch, [sides[2]!], added);
  expect(sketch.entities).toHaveLength(4);
  expect(next.entities).toHaveLength(5);
  expect(next.entities.every((e) => e.layer === 'CUT')).toBe(true);
  // Every corner is one point two lines share.
  expect(next.points).toHaveLength(5);
  const uses = next.entities.flatMap((e) => (e.kind === 'line' ? [e.a, e.b] : []));
  for (const p of next.points) expect(uses.filter((id) => id === p.id)).toHaveLength(2);
  expect(point(next, uses.at(-1)!)).toMatchObject({ x: 0, y: 10 });
});

it('finds the curves of a group in the sketcher’s document', () => {
  const text = JSON.stringify({ features: [{ type: 'sketch', sketch: { curves: [], groups: [{ id: 'grp1', curves: ['l1', 'a2'] }] } }, { type: 'plane' }] });
  expect([...groupedCurves(text)]).toEqual(['l1', 'a2']);
  expect(groupedCurves('{}').size).toBe(0);
});
