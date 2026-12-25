import { describe, expect, it } from 'vitest';
import { fits, oriented, pushes } from './sheet-sizes';

describe('sheet sizes', () => {
  it('lays the long side along the long side of the bed', () => {
    expect(oriented(3000, 1500, { width: 3050, height: 1550 })).toEqual([3000, 1500]);
    expect(oriented(3000, 1500, { width: 1550, height: 3050 })).toEqual([1500, 3000]);
    expect(oriented(3000, 1500, null)).toEqual([3000, 1500]);
  });

  it('lays a sheet too long for the bed along Y, to be pushed on', () => {
    const bed = { width: 1371, height: 950 };
    expect(oriented(1000, 500, bed)).toEqual([1000, 500]);
    expect(oriented(2500, 1250, bed)).toEqual([1250, 2500]);
    expect(pushes([1250, 2500], bed)).toBe(true);
    expect(pushes([2500, 1250], bed)).toBe(false);
    expect(pushes([1000, 500], bed)).toBe(false);
    // Too wide either way: it stays as sold and cannot be used.
    expect(oriented(3000, 1500, bed)).toEqual([3000, 1500]);
    expect(pushes([1500, 3000], bed)).toBe(false);
    expect(pushes([1250, 2500], null)).toBe(false);
  });

  it('checks the sheet against the bed', () => {
    expect(fits([3000, 1500], { width: 3050, height: 1550 })).toBe(true);
    expect(fits([4000, 2000], { width: 3050, height: 1550 })).toBe(false);
    expect(fits([4000, 2000], null)).toBe(true);
  });
});
