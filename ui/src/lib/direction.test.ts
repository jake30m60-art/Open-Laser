import { describe, expect, it } from 'vitest';
import { arrowAlong } from './direction';

describe('arrowAlong', () => {
  it('points the way the path runs, in the middle of its longest stretch', () => {
    const d = arrowAlong([[0, 0], [10, 0]], 1)!;
    expect(d.startsWith('M5.5 0L4.5 ')).toBe(true);
    const back = arrowAlong([[10, 0], [0, 0]], 1)!;
    expect(back.startsWith('M4.5 0L5.5 ')).toBe(true);
  });

  it('keeps off the corners', () => {
    const d = arrowAlong([[0, 0], [10, 0], [10, 2]], 1)!;
    expect(d.startsWith('M5.5 0L')).toBe(true);
  });

  it('leaves out paths too short for one', () => {
    expect(arrowAlong([[0, 0], [2, 0]], 1)).toBeNull();
    expect(arrowAlong([[0, 0]], 1)).toBeNull();
  });

  it('leaves small and narrow shapes readable, but for the one asked for', () => {
    const box = (w: number, h: number) => [[0, 0], [w, 0], [w, h], [0, h], [0, 0]];
    expect(arrowAlong(box(2, 2), 1)).toBeNull();
    expect(arrowAlong(box(20, 0.5), 1)).toBeNull();
    expect(arrowAlong(box(2, 2), 1, true)).not.toBeNull();
    expect(arrowAlong(box(20, 0.5), 1, true)).not.toBeNull();
    // Zoomed in, the arrow is smaller in the drawing and has room again.
    expect(arrowAlong(box(2, 2), 0.25)).not.toBeNull();
    expect(arrowAlong(box(20, 0.5), 0.25)).not.toBeNull();
    // An open line has no inside to cover.
    expect(arrowAlong([[0, 0], [20, 0], [20, 0.5]], 1)).not.toBeNull();
  });

  it('stays on the same side when the contour is cut the other way', () => {
    const square = [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]];
    const forward = arrowAlong(square, 1)!, back = arrowAlong([...square].reverse(), 1)!;
    // Both on the top side, pointing opposite ways.
    expect(forward.startsWith('M4.5 10L')).toBe(true);
    expect(back.startsWith('M5.5 10L')).toBe(true);
  });
});
