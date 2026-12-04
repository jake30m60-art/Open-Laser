import { describe, expect, it } from 'vitest';
import { cutBends, loneLineAt } from './bend-session.svelte';
import { bendDefaults } from '../sketch/bend-relief';
import { addEntity, addPoint, emptySketch } from '../sketch/model';

/** A 100 × 60 plate with a bend line drawn across it at x = 40. */
function plate() {
  const s = emptySketch();
  const c = [[0, 0], [100, 0], [100, 60], [0, 60]].map(([x, y]) => addPoint(s, x!, y!));
  for (let i = 0; i < 4; i++) addEntity(s, { kind: 'line', a: c[i]!, b: c[(i + 1) % 4]! });
  const bend = addEntity(s, { kind: 'line', a: addPoint(s, 40, 0), b: addPoint(s, 40, 60) });
  return { s, bend };
}

describe('bend lines in the Prepare tab', () => {
  it('takes a line drawn on its own as the bend line, not an outline edge', () => {
    const { s, bend } = plate();
    expect(loneLineAt(s, [40, 30], 0.1)).toBe(bend);
    expect(loneLineAt(s, [100, 30], 0.1)).toBeNull();
    expect(loneLineAt(s, [41, 30], 0.1)).toBeNull();
  });
  it('cuts the drawn line into slots and stops cutting the line itself', () => {
    const { s, bend } = plate();
    const cut = cutBends(s, [{ a: [40, 0], b: [40, 60], line: bend, source: 4 }], bendDefaults(2));
    if ('error' in cut) throw new Error(cut.error);
    expect(cut.count).toBeGreaterThan(1);
    expect(cut.sketch.entities.find((e) => e.id === bend)?.construction).toBe(true);
    expect(s.entities.find((e) => e.id === bend)?.construction).toBeFalsy();
  });
  it('lays two bend lines, the second clear of the first', () => {
    const { s, bend } = plate();
    const two = cutBends(s, [{ a: [40, 0], b: [40, 60], line: bend, source: 4 }, { a: [70, 0], b: [70, 60], line: null, source: null }], bendDefaults(2));
    const one = cutBends(s, [{ a: [40, 0], b: [40, 60], line: bend, source: 4 }], bendDefaults(2));
    if ('error' in two || 'error' in one) throw new Error('no bend');
    expect(two.count).toBeGreaterThan(one.count);
    expect(two.narrowest).toBeGreaterThan(0);
  });
});
