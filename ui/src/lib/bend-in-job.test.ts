import { describe, expect, it } from 'vitest';
import { bendTarget, unplace } from './bend-in-job';
import type { DraftView } from '../api';

describe('bend line from the job', () => {
  it('maps a placed point back into the part', () => {
    // Turned a quarter and moved: (x, y) → (−y + 100, x + 50).
    const [x, y] = unplace([0, 1, -1, 0, 100, 50], [90, 70]);
    expect(x).toBeCloseTo(20);
    expect(y).toBeCloseTo(10);
  });
  it('takes both ends on one copy of one part only', () => {
    const draft = {
      parts: [{ id: 'a', first: 0, contours: 2 }, { id: 'b', first: 2, contours: 1 }],
      placed: [
        { source: 0, copy: 0, transform: [1, 0, 0, 1, 10, 0] },
        { source: 1, copy: 0, transform: [1, 0, 0, 1, 10, 0] },
        { source: 0, copy: 1, transform: [1, 0, 0, 1, 200, 0] },
        { source: 2, copy: 0, transform: [1, 0, 0, 1, 400, 0] },
      ],
    } as unknown as DraftView;
    const pick = (owner: number, point: [number, number]) => ({ owner, point, spot: { contour: owner, fraction: 0 } });
    const ok = bendTarget(draft, pick(0, [10, 0]), pick(1, [60, 40]));
    expect(ok).toEqual({ part: 'a', a: [0, 0], b: [50, 40] });
    expect('error' in bendTarget(draft, pick(0, [10, 0]), pick(2, [250, 40]))).toBe(true);
    expect('error' in bendTarget(draft, pick(0, [10, 0]), pick(3, [450, 40]))).toBe(true);
  });
});
