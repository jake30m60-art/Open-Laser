import { describe, expect, it } from 'vitest';
import type { DraftView } from '../api';
import { addEntity, addPoint, emptySketch } from '../sketch/model';
import type { SourceDrawing } from '../sketch/from-drawing';
import { curvesOf, takenOff } from './taken-off';

const line = (x1: number, y1: number, x2: number, y2: number) => ({ type: 'line' as const, start: { x: x1, y: y1 }, end: { x: x2, y: y2 } });
const box = (x: number, y: number, w: number, h: number) => ({ layer: '0', curves: [line(x, y, x + w, y), line(x + w, y, x + w, y + h), line(x + w, y + h, x, y + h), line(x, y + h, x, y)] });
const circle = (x: number, y: number, radius: number) => ({ layer: '0', curves: [{ type: 'arc' as const, center: { x, y }, radius, start_angle: 0, sweep: 2 * Math.PI }] });
const drawing = { contours: [box(0, 0, 100, 50), circle(20, 20, 5), box(100, 0, 40, 50)] } as SourceDrawing;

const sketch = () => {
  const s = emptySketch();
  const l = (a: number[], b: number[], construction = false) => addEntity(s, { kind: 'line', a: addPoint(s, a[0]!, a[1]!), b: addPoint(s, b[0]!, b[1]!), construction });
  const outer = [l([0, 0], [100, 0]), l([100, 0], [100, 50]), l([100, 50], [0, 50]), l([0, 50], [0, 0])];
  const hole = addEntity(s, { kind: 'circle', c: addPoint(s, 20, 20), r: 5 });
  const right = [l([100, 0], [140, 0]), l([140, 0], [140, 50]), l([140, 50], [100, 50])];
  l([20, 25], [20, 15], true);
  return { s, outer, hole, right };
};
const draft = (sources: number[], more: object = {}) => ({
  parts: [{ id: 'other', first: 0, contours: 2 }, { id: 'p', first: 2, contours: 3 }],
  placed: sources.map((source) => ({ source, copy: 0 })), sheets: null, nesting: null, ...more,
}) as unknown as DraftView;

describe('what was deleted in Setup leaves the sketch', () => {
  it('finds the lines of a deleted contour', () => {
    const { s, hole } = sketch();
    expect(curvesOf(s, drawing, [1])).toEqual([hole]);
  });
  it('keeps a line that a contour still there shares', () => {
    const { s, right } = sketch();
    expect(curvesOf(s, drawing, [2])).toEqual(right);
  });
  it('leaves alone what was moved in the sketch since', () => {
    const { s } = sketch();
    expect(curvesOf(s, { contours: [drawing.contours[0]!, circle(23, 20, 5)] } as SourceDrawing, [1])).toEqual([]);
  });
  it('counts a contour as deleted only when no copy has it', () => {
    expect(takenOff(draft([0, 1, 2, 4]), 'p')).toEqual([1]);
    expect(takenOff(draft([2, 4, 2, 3, 4]), 'p')).toEqual([]);
  });
  it('does nothing without the part, with it all gone, or on several sheets', () => {
    expect(takenOff(draft([2]), 'none')).toEqual([]);
    expect(takenOff(draft([0, 1]), 'p')).toEqual([]);
    expect(takenOff(draft([2], { sheets: { active: 0, pages: [{}, {}] } }), 'p')).toEqual([]);
  });
  it('keeps the contour that became the sheet', () => {
    expect(takenOff(draft([3, 4], { nesting: { stock: { kind: 'outline', contour: { source: 2 } } } }), 'p')).toEqual([]);
  });
});
