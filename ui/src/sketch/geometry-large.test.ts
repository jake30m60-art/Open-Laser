import { expect, it } from 'vitest';
import { appendSketch } from './append-drawing';
import { boundsOf, unionBounds } from './geometry';
import type { Sketch } from './model';

// A sieve sheet: more points than a function call takes arguments.
const MANY = 300_000;

it('measures a drawing with very many points', () => {
  const pts = Array.from({ length: MANY }, (_, i) => ({ x: i % 1240, y: i % 2440 }));
  expect(boundsOf({ kind: 'poly', pts } as Parameters<typeof boundsOf>[0])).toEqual({ minX: 0, minY: 0, maxX: 1239, maxY: 2439 });
  expect(unionBounds(pts.map((p) => ({ minX: p.x, minY: p.y, maxX: p.x + 1, maxY: p.y + 1 })))).toEqual({ minX: 0, minY: 0, maxX: 1240, maxY: 2440 });
  expect(unionBounds([])).toBeNull();
});

it('adds a sketch with very many points', () => {
  const sketch = (count: number) => ({ points: Array.from({ length: count }, (_, i) => ({ id: i + 1, x: i, y: 0 })), entities: [], constraints: [], next: count + 1 }) as unknown as Sketch;
  const target = sketch(2);
  appendSketch(target, sketch(MANY));
  expect(target.points).toHaveLength(MANY + 2);
  expect(target.points.at(-1)!.id).toBe(MANY + 2);
});
