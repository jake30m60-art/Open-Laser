import { describe, expect, it } from 'vitest';
import { momentAt, previewProgram, timelineOf, timeNear } from './timeline';
import type { Move, Preview } from '../api';

const move = (kind: Move['kind'], pass: number, from: number, to: number, seconds: number, wait_seconds = 0): Move =>
  ({ kind, pass, points: [[from, 0], [to, 0]], seconds, wait_seconds });

// Two cuts, 15 mm up in between, as an MCC100 runs them.
const moves = [
  move('travel', 0, 0, 10, 0.5),
  move('cut', 0, 10, 20, 2, 0.75),
  move('travel', 1, 20, 60, 0.5, 0.25),
  move('cut', 1, 60, 70, 2, 0.75),
];
const plan = [{ lift_mm: 0, lift_seconds: 1 }, { lift_mm: 15, lift_seconds: 0.6 }];
const program = timelineOf(moves, plan, 8.5);
const at = (time: number) => momentAt(program, time)!;

describe('the program in machine time', () => {
  it('takes as long as the machine will', () => {
    // 0.5 way, 0.7 down, 0.75 pierce, 2 cut, 0.25 end, 0.18 up, 0.5 way, 0.42 down, 0.75 pierce, 2 cut, 0.3 up, and the rest.
    expect(program.seconds).toBeCloseTo(8.5);
    expect(program.starts.map((s) => +s.toFixed(3))).toEqual([1.95, 6.05]);
  });

  it('comes down on the spot before the first cut and pierces there', () => {
    expect(at(0.25)).toMatchObject({ point: [5, 0], height: 25, done: 0, pass: 0, approaching: true });
    expect(at(0.85).point).toEqual([10, 0]);
    expect(at(0.85).height).toBeGreaterThan(5);
    expect(at(0.85).height).toBeLessThan(20);
    expect(at(1.5)).toMatchObject({ point: [10, 0], height: 0, approaching: true, cut: 0 });
  });

  it('cuts with the head down and says what is cut', () => {
    const now = at(2.95);
    expect(now).toMatchObject({ height: 0, done: 0, pass: 0, approaching: false });
    expect(now.point[0]).toBeCloseTo(15);
    expect(now.cut).toBeCloseTo(5);
  });

  it('lifts where the cut ends, travels up there and comes down where the next begins', () => {
    const up = at(4.29), across = at(4.63), down = at(5.1);
    expect(up.point).toEqual([20, 0]);
    expect(up.height).toBeGreaterThan(0);
    expect(up.height).toBeLessThan(15);
    expect(across.height).toBe(15);
    expect(across.point[0]).toBeCloseTo(40);
    expect(across).toMatchObject({ done: 1, pass: 1, approaching: true });
    expect(down.point).toEqual([60, 0]);
    expect(down.height).toBeGreaterThan(0);
    expect(down.height).toBeLessThan(15);
  });

  it('counts a pass until its laser is off, and all of them in the end', () => {
    expect(at(4.1)).toMatchObject({ done: 0, pass: 0, height: 0, approaching: false, cut: 10 });
    expect(at(4.63).cut).toBe(0);
    expect(at(8.5)).toMatchObject({ done: 2, pass: null, point: [70, 0] });
    expect(at(8.5).height).toBe(25);
    expect(at(99)).toEqual(at(8.5));
  });

  it('rises and falls on the way where the head jumps, and stays down where it is kept down', () => {
    const jumping = timelineOf(moves, [{ lift_mm: 0, lift_seconds: 0 }, { lift_mm: 8, lift_seconds: 0 }]);
    // 0.5 way, 0.75 pierce, 2 cut, 0.25 end, then the jump.
    expect(momentAt(jumping, 3.75)).toMatchObject({ height: 8, point: [40, 0] });
    expect(momentAt(jumping, 3.5)!.height).toBeCloseTo(0);
    expect(momentAt(jumping, 4)!.height).toBeCloseTo(0);
    expect(momentAt(jumping, 0.25)!.height).toBe(0);
    const kept = timelineOf(moves, [{ lift_mm: 0, lift_seconds: 0 }, { lift_mm: 0, lift_seconds: 0 }]);
    for (let time = 0; time < kept.seconds; time += 0.1) expect(momentAt(kept, time)!.height).toBe(0);
  });

  it('works a point without a move of its own before it goes on', () => {
    const points = timelineOf([move('travel', 0, 0, 10, 0.5), move('travel', 1, 10, 20, 0.5, 1), move('cut', 1, 20, 30, 1)], plan);
    // Down at the point after 0.5 s, 0.7 s of that, then the point itself.
    expect(momentAt(points, 1.7)).toMatchObject({ point: [10, 0], height: 0, pass: 0 });
    expect(momentAt(points, 2.6)).toMatchObject({ height: 15, pass: 1 });
  });

  it('finds the moment a place is cut', () => {
    expect(timeNear(program, [15, 0.5], 2)).toBeCloseTo(2.95);
    expect(timeNear(program, [65, 0], 2)).toBeCloseTo(7.05);
    // Nothing is cut on the way between.
    expect(timeNear(program, [40, 0], 5)).toBeNull();
  });

  it('has nothing to show without a program', () => {
    expect(momentAt(timelineOf([], []), 1)).toBeNull();
  });
});

describe('a job that does not compile yet', () => {
  const contour = (source: number, layer: string, from: number, to: number) => ({ sources: [source], layer, paths: [{ kind: 'cut', points: [[from, 0], [to, 0]] }] });
  const preview = { contours: [contour(0, 'Engraving', 0, 10), contour(1, 'Cut', 20, 30), contour(2, 'Cut', 30, 40)] } as unknown as Preview;
  it('plays its contours at the speed of their layer, with the moves between them', () => {
    const { moves: ways, plan: passes } = previewProgram(preview, (layer) => (layer === 'Cut' ? 10 : 100));
    expect(ways.map((m) => [m.kind, m.pass])).toEqual([['cut', 0], ['travel', 1], ['cut', 1], ['cut', 2]]);
    expect(ways.map((m) => +m.seconds.toFixed(3))).toEqual([0.1, 0.033, 1, 1]);
    expect(passes.map((p) => p.lift_mm)).toEqual([0, 10, 0]);
  });
  it('is finished at its end', () => {
    const { moves: ways, plan: passes } = previewProgram(preview, () => 10);
    const played = timelineOf(ways, passes);
    expect(momentAt(played, played.seconds)).toMatchObject({ done: 3, pass: null, point: [40, 0], height: 0 });
  });
  it('leaves out what will not be worked', () => {
    const { moves: ways } = previewProgram(preview, () => 10, new Set([1]));
    expect(ways.filter((m) => m.kind === 'cut').map((m) => m.points[0]![0])).toEqual([0, 30]);
  });
});
