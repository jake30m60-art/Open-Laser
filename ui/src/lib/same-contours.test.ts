import { describe, expect, it } from 'vitest';
import { copiesOf, hasCopies, samePlaces, twinsOf } from './same-contours';

// Two copies of a plate with a hole, a different part, and the plate again
// from a file of its own, as contours 4 and 5 of the drawing.
const placed = [
  { source: 0, copy: 0 }, { source: 1, copy: 0 }, { source: 0, copy: 1 }, { source: 1, copy: 1 },
  { source: 3, copy: 2 }, { source: 4, copy: 3 }, { source: 5, copy: 3 },
];
const contour = (source: number, matching_contour: number | null) => ({ sources: [source], matching_contour });
const contours = [contour(0, 0), contour(1, 1), contour(2, 0), contour(3, 1), contour(4, 3), contour(5, 0), contour(6, 1)];

describe('the same contour on identical parts', () => {
  it('finds it on every copy, however the part came there', () => {
    expect(twinsOf(placed, contours, [1])).toEqual({ contours: [3, 6], parts: 3 });
    expect(twinsOf(placed, contours, [2, 3])).toEqual({ contours: [0, 1, 5, 6], parts: 3 });
    expect(twinsOf(placed, contours, [4])).toEqual({ contours: [], parts: 1 });
    expect(twinsOf(placed, contours, [])).toEqual({ contours: [], parts: 0 });
    // Chosen on every part already, there is nothing left to reach.
    expect(twinsOf(placed, contours, [1, 3, 6]).contours).toEqual([]);
  });

  it('knows a contour without a match by where it came from', () => {
    const plain = contours.map((c) => ({ ...c, matching_contour: null }));
    expect(twinsOf(placed, plain, [1])).toEqual({ contours: [3], parts: 2 });
  });

  it('pairs the pieces of an outline drawn in several', () => {
    // One plate twice in the job, its outline in two pieces each.
    const twice = [{ source: 0, copy: 0 }, { source: 1, copy: 0 }, { source: 2, copy: 1 }, { source: 3, copy: 1 }];
    const joined = [{ sources: [1, 0], matching_contour: 1 }, { sources: [3, 2], matching_contour: 1 }];
    expect(twinsOf(twice, joined, [0])).toEqual({ contours: [2], parts: 2 });
    expect(twinsOf(twice, joined, [0, 1])).toEqual({ contours: [2, 3], parts: 2 });
  });

  it('takes a place along a contour only to copies of the same part', () => {
    const parts = [{ id: 'plate', first: 0, contours: 2 }, { id: 'other', first: 2, contours: 2 }, { id: 'plate', first: 4, contours: 2 }];
    expect(copiesOf(placed, parts, 1)).toEqual([3, 6]);
    expect(copiesOf(placed, parts, 4)).toEqual([]);
    expect(copiesOf(placed, parts, 99)).toEqual([]);
    expect(hasCopies(placed, parts)).toBe(true);
    expect(hasCopies(placed.slice(3, 5), parts)).toBe(false);
  });

  it('tells a drawing with other contours from one with other machining', () => {
    expect(samePlaces(placed, placed.map((p) => ({ ...p })))).toBe(true);
    expect(samePlaces(placed, placed.slice(1))).toBe(false);
    expect(samePlaces(placed, [placed[2]!, ...placed.slice(1)])).toBe(false);
    expect(samePlaces(undefined, placed)).toBe(false);
  });
});
