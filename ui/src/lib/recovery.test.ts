import { describe, expect, it } from 'vitest';
import { restartAt } from './recovery';
import type { Compiled, RecoveryStep } from '../api';

const step = (kind: 'cut' | 'film', status = 'pending'): RecoveryStep => ({ pass: { ordinal: 0, kind, instances: [], omitted_cooling: 0, contour: 0, lift_mm: 0, lift_seconds: 0 }, status, length_mm: 20, executed: [] });
const program = (moves: Compiled['moves']): Compiled => ({ engraving_regions: [], engraving_paths: [], engraving_passes: [], dry_run: false, seconds: 1, plan: [], pierces: [], blocks: 1, moves, usage: { laser: 0, gases: [], pierces: 0, cut: 0 }, whole: null });

describe('touch restart selection', () => {
  it('finds the fraction along actual runs without bridging a travel gap', () => {
    const compiled = program([{ pass: 0, kind: 'cut', wait_seconds: 0, seconds: 1, points: [[0, 0], [10, 0]] }, { pass: 0, kind: 'travel', wait_seconds: 0, seconds: 1, points: [[10, 0], [100, 0]] }, { pass: 0, kind: 'cut', wait_seconds: 0, seconds: 1, points: [[100, 0], [110, 0]] }]);
    expect(restartAt(compiled, [step('cut')], [105, 1], 2)).toEqual({ pass: 0, fraction: .75 });
    expect(restartAt(compiled, [step('cut')], [50, 0], 2)).toBeNull();
  });
  it('chooses cutting over coincident film and excludes skipped paths', () => {
    const compiled = program([{ pass: 0, kind: 'film', wait_seconds: 0, seconds: 1, points: [[0, 0], [10, 0]] }, { pass: 1, kind: 'cut', wait_seconds: 0, seconds: 1, points: [[0, 0], [10, 0]] }]);
    expect(restartAt(compiled, [step('film'), step('cut')], [5, 0], 2)?.pass).toBe(1);
    expect(restartAt(compiled, [step('film'), step('cut', 'skipped')], [5, 0], 2)?.pass).toBe(0);
  });
  it('takes the first round of a contour cut several times, though a later one lies a hair nearer', () => {
    const round = (off: number): [number, number][] => [[0, off], [10, off], [10, 10], [0, 10], [0, off]];
    const compiled = program([{ pass: 0, kind: 'cut', wait_seconds: 0, seconds: 1, points: [...round(0), ...round(0.001).slice(1)] }]);
    expect(restartAt(compiled, [step('cut')], [4, 0.001], 2)?.fraction).toBeCloseTo(4 / 80, 3);
  });
});
