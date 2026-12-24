import { describe, expect, it } from 'vitest';
import { reached, trailOf } from './cut-trail';
import type { Move } from '../api';

const path = (...points: [number, number][]): Move => ({ kind: 'cut', pass: 0, wait_seconds: 0, seconds: 1, points });
/** A lead-in, then a square of 10 mm around and back to its start. */
const square = [path([-5, 0], [0, 0]), path([0, 0], [10, 0], [10, 10], [0, 10], [0, 0])];

describe('what is cut behind the head', () => {
  it('draws the first millimetres of a pass over all its moves', () => {
    expect(trailOf(square, 0)).toBe('');
    expect(trailOf(square, 2.5)).toBe('M-5.00 0.00L-2.50 0.00');
    expect(trailOf(square, 20)).toBe('M-5.00 0.00L0.00 0.00M0.00 0.00L10.00 0.00L10.00 5.00');
    expect(trailOf(square, 99)).toBe('M-5.00 0.00L0.00 0.00M0.00 0.00L10.00 0.00L10.00 10.00L0.00 10.00L0.00 0.00');
  });

  it('follows the head once around, though it ends where it begins', () => {
    let length = 0;
    const seen: number[] = [];
    for (const head of [[-5, 0], [-1, 0], [0.02, 0.01], [6, 0], [10, 3], [4, 10], [0, 6], [0, 1], [0, 0]] as [number, number][]) {
      length = reached(square, length, head);
      seen.push(Math.round(length));
    }
    expect(seen).toEqual([0, 4, 5, 11, 18, 31, 39, 44, 45]);
  });

  it('never goes back and ignores a head that is somewhere else', () => {
    expect(reached(square, 20, [6, 0])).toBe(20);
    expect(reached(square, 20, [200, 200])).toBe(20);
  });

  it('finds the head again after a long time without a report', () => {
    expect(reached([path([0, 0], [1000, 0])], 10, [900, 0.2])).toBe(900);
  });
});
