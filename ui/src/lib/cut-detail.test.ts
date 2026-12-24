import { expect, it } from 'vitest';
import type { Features, PreviewContour } from '../api';
import { beside, cutDetail, lengthOf, shortened, tailOf } from './cut-detail';

const square: [number, number][] = [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]];
const contour = (paths: PreviewContour['paths'], closed = true): PreviewContour => ({
  lead_target: null, matching_contour: null, closed, depth: 0, inner: false, layer: '0', sources: [0], paths, cooling: [], start: [0, 0], problem: null,
});
const features = (more: Partial<Features>): Features => ({ leads: null, joints: null, cooling: null, kerf: null, bridges: null, common: null, fly: null, seam: 'seal', ...more }) as unknown as Features;

it('takes the last stretch of a line, across its corners', () => {
  expect(tailOf(square, 4)).toEqual([[0, 4], [0, 0]]);
  expect(tailOf(square, 12)).toEqual([[2, 10], [0, 10], [0, 0]]);
  expect(tailOf(square, 99)).toEqual(square);
});

it('shows what an overcut cuts twice and what a gap leaves', () => {
  const past = contour([{ kind: 'cut', points: [...square, [3, 0]] }]);
  expect(cutDetail(past, features({ seam: { overcut: 3 } })).seam).toEqual({ kind: 'overcut', points: [[0, 0], [3, 0]], length: 3 });
  const short = contour([{ kind: 'cut', points: [...square.slice(0, 4), [0, 2]] }]);
  expect(cutDetail(short, features({ seam: { gap: 2 } })).seam).toEqual({ kind: 'gap', points: [[0, 2], [0, 0]], length: 2 });
  expect(cutDetail(past, features({})).seam).toBeNull();
  // The seam of an open contour is left alone.
  expect(cutDetail(contour(past.paths, false), features({ seam: { overcut: 3 } })).seam).toBeNull();
});

it('finds an overcut across joints, which split the cut', () => {
  const split = contour([{ kind: 'cut', points: square }, { kind: 'joint', points: [[0, 0], [1, 0]] }, { kind: 'cut', points: [[1, 0], [3, 0]] }]);
  expect(lengthOf(cutDetail(split, features({ seam: { overcut: 3 } })).seam!.points)).toBeCloseTo(3);
});

it('says when a lead was shortened for want of room', () => {
  const line = { shape: 'line' as const, length: 4, radius: 1, angle: 45 };
  const own = features({ leads: { entry: line, exit: null, side: 'auto', closed_only: false, clearance: null, overrides: [] } });
  expect(shortened(contour([]), own, 'entry', [[0, 0], [2, 0]])).toBe(4);
  expect(shortened(contour([]), own, 'entry', [[0, 0], [4, 0]])).toBeNull();
  expect(shortened(contour([]), own, 'exit', null)).toBeNull();
});

it('puts the second pass on the side away from the lead', () => {
  expect(beside([[0, 0], [10, 0]], 1, [0, 5])).toEqual([[0, -1], [10, -1]]);
  expect(beside([[0, 0], [10, 0]], 1, [0, -5])).toEqual([[0, 1], [10, 1]]);
});
