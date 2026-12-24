import { expect, it } from 'vitest';
import type { Contour, RepairView } from '../api';
import { counted, done, isOpen, strengthOf, tellingSpot } from './repair';
import { curvesPath, endOf } from './svg';

const line = (x: number, y: number, u: number, v: number) => ({ type: 'line' as const, start: { x, y }, end: { x: u, y: v } });
const drawn = (...curves: Contour['curves']): Contour => ({ layer: '0', curves });
const view = (part: Partial<RepairView>): RepairView => ({
  contours: [], removed: [], added: [], smoothing: 0.2, suggested: 0.2, smoothed: 0, curves_before: 0, curves_after: 0,
  gaps: [], duplicates: [], split: 0, specks: [], wide: [], unresolved: [], part: null, ...part,
});

it('counts an exact curve as one, however many lines it is written as', () => {
  const contours = [drawn(line(0, 0, 1, 0), line(1, 0, 2, 1), line(2, 1, 3, 1)), drawn(line(0, 5, 9, 5)), drawn(line(9, 5, 9, 9), line(9, 9, 0, 5))];
  const repaired = view({ removed: [1, 2], added: [drawn(line(0, 5, 9, 5))] });
  expect(counted({ contours, exact: [0] }, repaired)).toEqual([4, 2]);
  expect(counted({ contours }, repaired)).toEqual([6, 4]);
});

it('says what was done, and nothing when there was nothing to do', () => {
  expect(done({ contours: [] }, view({}))).toEqual([]);
  const at = { x: 0, y: 0 };
  const said = done({ contours: [] }, view({ gaps: [{ at, size: 0.02, layer: '0' }, { at, size: 0.7, layer: '0' }], split: 1 }));
  expect(said).toEqual(['2 gaps closed (up to 0.70 mm)', '1 contour crossing itself taken apart']);
});

it('offers strengths around the one that suits the drawing', () => {
  expect((['off', 'fine', 'fit', 'strong'] as const).map((s) => strengthOf(s, 0.2))).toEqual([0, 0.1, 0.2, 0.30000000000000004]);
  expect(strengthOf('strong', 0.02)).toBe(0.1);
});

it('looks where most strokes were smoothed, else at the widest gap', () => {
  const steps = (x: number, n: number) => drawn(...Array.from({ length: n }, (_, i) => line(x + i / 10, i % 2, x + (i + 1) / 10, (i + 1) % 2)));
  const contours = [steps(0, 4), steps(50, 30), steps(90, 200)];
  const spot = tellingSpot(contours, view({ smoothed: 2, removed: [0, 1] }), 5)!;
  expect(spot.x).toBeGreaterThanOrEqual(50);
  expect(spot.x).toBeLessThan(54);
  const gaps = [{ at: { x: 1, y: 1 }, size: 0.1, layer: '0' }, { at: { x: 7, y: 2 }, size: 0.4, layer: '0' }];
  expect(tellingSpot(contours, view({ gaps }), 5)).toEqual({ x: 7, y: 2 });
  expect(tellingSpot(contours, view({}), 5)).toBeNull();
});

it('draws arcs as arcs the way they turn, and knows an open line', () => {
  const quarter = { type: 'arc' as const, center: { x: 0, y: 0 }, radius: 5, start_angle: 0, sweep: Math.PI / 2 };
  expect(endOf(quarter).y).toBeCloseTo(5);
  // Up in the drawing is up on the screen, so turning left stays left.
  expect(curvesPath([quarter])).toMatch(/^M5\.0000 -?0\.0000A5\.0000 5\.0000 0 0 0 3\.5355 -3\.5355A5\.0000 5\.0000 0 0 0 0\.0000 -5\.0000$/);
  expect(curvesPath([{ ...quarter, sweep: -Math.PI / 2 }])).toContain('0 0 1 3.5355 3.5355');
  expect(curvesPath([line(0, 0, 1, 0), line(1, 0, 1, 1)]).match(/M/g)).toHaveLength(1);
  expect(isOpen(drawn(line(0, 0, 1, 0), line(1, 0, 1, 1)))).toBe(true);
  expect(isOpen(drawn({ ...quarter, sweep: 2 * Math.PI }))).toBe(false);
});
