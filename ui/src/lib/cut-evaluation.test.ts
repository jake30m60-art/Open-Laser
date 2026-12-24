import { describe, expect, it } from 'vitest';
import { baseChoice, bestCell, hints, initialRatings, peak, rate, ringCurve, type Rating } from './cut-evaluation';
import type { CutRunView } from '../api';

const SPEEDS = [25, 35, 50, 75, 100];
const ENERGIES = [1.3, 1, 0.85, 0.7, 0.5];
const FACTORS = [120, 110, 100, 90, 80];

function rings(skipped: number[] = []): CutRunView {
  const cells = SPEEDS.flatMap((speed) => ENERGIES.map((energy) => {
    const duty = Math.min(100, speed * energy);
    return { label: '', speed: speed * 0.7, speed_percent: speed, duty, duty_percent: duty, peak: null, peak_percent: null, changes: {} };
  }));
  return { kind: 'rings', title: 'Ringtest', recipe: 'r', cells, skipped, strips: false, focus: null };
}

function strips(): CutRunView {
  const cells = FACTORS.flatMap((peakFactor) => FACTORS.map((duty) => ({
    label: '', speed: 70, speed_percent: 100, duty: Math.min(100, duty * 0.8), duty_percent: duty, peak: Math.min(100, peakFactor), peak_percent: peakFactor, changes: {},
  })));
  return { kind: 'base', title: 'Grundrezept-Test', recipe: 'r', cells, skipped: [], strips: true, focus: null };
}

/** Focus across, cut height up; every cell runs the recipe's duty and peak. */
function focusStrips(): CutRunView {
  const cells = [0.6, 0.8, 1, 1.2, 1.4].flatMap((height) => [-3, -2, -1, 0, 1].map((focus) => ({
    label: `Höhe ${height} mm · Fokus ${focus} mm`, speed: 70, speed_percent: 100, duty: 80, duty_percent: 100, peak: 100, peak_percent: 100,
    changes: { CutHeight: String(height), OpenLaserManualFocus: String(focus) },
  })));
  return { kind: 'focus', title: 'Fokustest', recipe: 'r', cells, skipped: [], strips: true, focus: { column: 5, values: [-3, -2, -1, 0, 1] } };
}

const q = (quality: number): Rating => ({ pattern: quality >= 10 ? 'clean' : 'fine_burr', quality });

describe('cut calibration evaluation', () => {
  it('starts skipped cuts as not through, a pattern with its quality', () => {
    expect(initialRatings(rings([3, 4]))[3]).toEqual({ pattern: 'fail', quality: 0 });
    expect(initialRatings(rings([3, 4]))[0]).toBeNull();
    expect(rate('beaded')).toEqual({ pattern: 'beaded', quality: 5 });
  });

  it('finds the quality peak between the best cut and its better neighbour', () => {
    const xs = [130, 100, 85, 70, 50];
    // Symmetric neighbours: the best cut itself.
    expect(peak(xs, [q(4), q(7), q(9), q(7), q(4)])).toBe(85);
    // Better on the low side: moves toward 70, at most half way.
    const moved = peak(xs, [q(3), q(5), q(9), q(8), q(4)])!;
    expect(moved).toBeLessThan(85);
    expect(moved).toBeGreaterThanOrEqual(77.5);
    // Never toward a cut that did not go through.
    expect(peak(xs, [q(5), q(8), q(9), rate('fail'), null])).toBe(85);
    expect(peak(xs, [rate('fail'), null, null, null, null])).toBeNull();
  });

  it('builds a duty curve from the peak of each ring size, never falling, 100 at full speed', () => {
    // Best at ×0.85 on every ring size, worse either side.
    const ratings: Array<Rating | null> = Array.from({ length: 25 }, (_, i) => q([5, 8, 10, 8, 5][i % 5]!));
    const curve = ringCurve(rings(), ratings)!;
    expect(curve.rows.map((r) => r.duty)).toEqual([21.25, 29.75, 42.5, 63.75, 85]);
    expect(curve.nodes).toBe('0,21,25,21,35,30,50,43,75,64,100,100');
    expect(ringCurve(rings(), Array(25).fill(null))).toBeNull();
  });

  it('chooses the strip whose neighbourhood rates best', () => {
    const ratings: Array<Rating | null> = Array.from({ length: 25 }, () => q(4));
    for (const i of [6, 7, 8, 11, 12, 13, 16, 17, 18]) ratings[i] = q(9);
    ratings[24] = q(10);
    expect(baseChoice(strips(), ratings)).toEqual({ index: 12, duty: 80, peak: 100 });
    expect(baseChoice(strips(), Array(25).fill(rate('fail')))).toBeNull();
  });

  it('points to gas or focus when a defect shows whatever the energy', () => {
    expect(hints(Array(10).fill(rate('beaded')))[0]).toMatch(/Gasdruck/);
    expect(hints([rate('clean'), rate('clean'), rate('clean'), rate('clean'), rate('clean')])).toEqual([]);
  });

  it('suggests the best pierce, on a tie the later and shorter one', () => {
    const ratings: Array<Rating | null> = Array(25).fill(null);
    ratings[2] = rate('clean', 'pierce');
    ratings[7] = rate('clean', 'pierce');
    ratings[12] = rate('crater', 'pierce');
    ratings[20] = rate('fail', 'pierce');
    expect(bestCell(ratings)).toBe(7);
    expect(rate('nozzle', 'pierce').quality).toBe(2);
    expect(bestCell([rate('fail', 'pierce'), null])).toBeNull();
  });

  it('picks the focus test cell whose neighbours cut best, on a tie the middle one', () => {
    // All alike: the middle of the grid, the recipe's own focus and height.
    expect(baseChoice(focusStrips(), Array(25).fill(q(8)))?.index).toBe(12);
    // Better toward one more millimetre of focus and lower cut height.
    const ratings = Array.from({ length: 25 }, (_, i) => q(i % 5 === 3 && Math.floor(i / 5) <= 1 ? 10 : 5));
    expect(baseChoice(focusStrips(), ratings)?.index).toBe(3);
  });
});
