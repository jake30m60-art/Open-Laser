import { describe, expect, it } from 'vitest';
import { copiedFrom, copiesIn, fitPoles, fromCad, fromCadDxf, keepLayers, offsetsIn, overConstruction, toCadDxf, toCadRelations, unmoved, withRelations, type CadCurve } from './cad';
import { sampled } from './curves';
import { contourLayers, toDxf } from './dxf';
import { addEntity, addPoint, clone, emptySketch, point, type Sketch, type Spline } from './model';

const near = (got: { x: number; y: number }, want: [number, number], digits = 3) => {
  expect(got.x).toBeCloseTo(want[0], digits);
  expect(got.y).toBeCloseTo(want[1], digits);
};
const vec = (points: [number, number][]) => points.map(([x, y]) => ({ x, y }));

// The numbers are SolidCraft 0.69.1's own: what it reports of a curve, and
// the same curve in its SVG export.
describe('curves of the parametric sketcher', () => {
  it('shares the points where lines and arcs meet', () => {
    const got = fromCad([
      { id: 'l1', type: 'line', start_at: [0, 0], end_at: [40, 0] },
      { id: 'a1', type: 'arc', center_at: [40, 10], radius: 10, start_at: [40, 0], end_at: [40, 20] },
      { id: 'l2', type: 'line', start_at: [40, 20], end_at: [0, 0], construction: true },
      { id: 'l3', type: 'line', start_at: [5, 5], end_at: [5, 5] },
    ])!;
    expect(got.sketch.points).toHaveLength(4);
    expect(got.sketch.entities.map((e) => [e.kind, !!e.construction])).toEqual([['line', false], ['arc', false], ['line', true]]);
    expect([...got.ids.values()]).toEqual(['l1', 'a1', 'l2']);
  });

  it('draws a fitted spline as it does', () => {
    const poles = fitPoles(vec([[0, 60], [10, 75], [25, 55], [40, 70]]), false, [])!;
    near(poles[1]!, [3.311, 67.7867]);
    near(poles[2]!, [6.622, 75.5734]);
    near(poles[4]!, [14.6844, 74.2048]);
    near(poles[5]!, [19.4975, 57.3324]);
    near(poles[8]!, [34.8345, 61.5104]);
  });

  it('gives the same spline by its tangent handles', () => {
    const points = vec([[0, 60], [10, 75], [25, 55], [40, 70]]);
    const handles = vec([[3.3110241257843103, 67.78670924882206], [14.031163996333493, 74.31569655972498], [30.085800512281452, 52.84419612207774], [34.834530239831544, 61.51042336756973]]);
    const free = fitPoles(points, false, [])!, held = fitPoles(points, false, handles)!;
    free.forEach((p, i) => near(held[i]!, [p.x, p.y], 6));
  });

  it('closes a fitted loop smoothly', () => {
    const poles = fitPoles(vec([[100, 0], [120, 10], [130, -10], [110, -20], [100, 0]]), true, [])!;
    near(poles[1]!, [102.5, 7.5], 6);
    near(poles.at(-2)!, [97.5, -7.5], 6);
    expect(poles).toHaveLength(13);
  });

  it('closes a loop of control points', () => {
    const { sketch } = fromCad([{ id: 's4', type: 'spline', control: true, degree: 3, periodic: true, points_at: [[200, 0], [220, 0], [220, 20], [200, 20]] }])!;
    const spline = sketch.entities[0] as Spline;
    near(point(sketch, spline.poles[0]!), [216.6667, 3.3333]);
    expect(spline.poles.at(-1)).toBe(spline.poles[0]);
    expect(spline.knots).toHaveLength(spline.poles.length + 4);
    near(sampled(sketch, spline).at(-1)!, [216.6667, 3.3333]);
  });

  it('keeps trimmed ellipses and conics exact', () => {
    const { sketch } = fromCad([
      { id: 's1', type: 'spline', control: true, degree: 2, knots: [0, 0, 0, 1, 1, 2, 2, 2], weights: [1, 0.7331921151361832, 1, 0.7071067811865476, 1],
        points_at: [[51.5028271079148, 42.02261686331949], [70, 42.580154138202424], [70, 50], [70, 58], [50, 58]] },
      { id: 'n1', type: 'conic', start_at: [0, 0], end_at: [30, 0], apex_at: [15, 20], rho: 0.4 },
    ])!;
    for (const p of sampled(sketch, sketch.entities[0] as Spline)) expect(((p.x - 50) / 20) ** 2 + ((p.y - 50) / 8) ** 2).toBeCloseTo(1, 9);
    // The conic's shoulder lies rho of the way from its chord to its apex.
    const conic = sampled(sketch, sketch.entities[1] as Spline);
    near(conic[(conic.length - 1) / 2]!, [15, 8], 9);
  });

  it('says so when a curve to cut is of an unknown kind', () => {
    const odd: CadCurve = { id: 'x1', type: 'helix' };
    expect(fromCad([odd])).toBeNull();
    expect(fromCad([{ ...odd, construction: true }])!.sketch.entities).toHaveLength(0);
    const lines = fromCadDxf('0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n5\n21\n0\n0\nARC\n10\n5\n20\n5\n40\n5\n50\n270\n51\n0\n0\nENDSEC\n0\nEOF');
    expect(lines.entities.map((e) => e.kind)).toEqual(['line', 'arc']);
    expect(lines.points).toHaveLength(4);
  });
});

describe('a sketch of OpenLaser in the parametric sketcher', () => {
  const marked = (): Sketch => {
    const s = emptySketch();
    const a = addPoint(s, 0, 0), b = addPoint(s, 40, 0), c = addPoint(s, 0, 10), d = addPoint(s, 40, 10);
    addEntity(s, { kind: 'line', a, b });
    addEntity(s, { kind: 'line', a: c, b: d, layer: 'BEND_MARK' });
    addEntity(s, { kind: 'circle', c: a, r: 5, construction: true });
    return s;
  };

  it('takes construction along, and each text on its own', () => {
    const s = marked();
    s.texts = [{ id: 90, value: 'A', family: 'sans', size: 5, bold: false, alignment: 'left', x: 1, y: 2, outline: [[[0, 0], [2, 0], [2, 2], [0, 0]]], width: 2, height: 2 }];
    const { curves, texts } = toCadDxf(s);
    expect(curves!.match(/\r\nCIRCLE\r\n/g)).toHaveLength(1);
    expect(curves).not.toContain('LWPOLYLINE');
    expect(texts).toHaveLength(1);
    expect(toDxf(s)).not.toContain('CIRCLE');
    const back = fromCad([{ id: 'l1', type: 'line', start_at: [0, 0], end_at: [40, 0] }, { id: 'c1', type: 'circle', center_at: [0, 0], radius: 5 }])!;
    expect(overConstruction(back.sketch, s).map((id) => back.ids.get(id))).toEqual(['c1']);
  });

  it('keeps what is only marked apart from what is cut', () => {
    const first = fromCad([{ id: 'l1', type: 'line', start_at: [0, 0], end_at: [40, 0] }, { id: 'l2', type: 'line', start_at: [0, 10], end_at: [40, 10] }])!;
    const layers = keepLayers(first.sketch, first.ids, marked(), {});
    expect(layers).toEqual({ l2: 'BEND_MARK' });
    expect(first.sketch.entities.map((e) => e.layer)).toEqual([undefined, 'BEND_MARK']);
    // Moved it is still the same curve; the piece a trim left of it has a new name.
    const moved = fromCad([{ id: 'l2', type: 'line', start_at: [0, 30], end_at: [40, 30] }, { id: 'l7', type: 'line', start_at: [0, 10], end_at: [15, 10] }])!;
    expect(keepLayers(moved.sketch, moved.ids, first.sketch, layers)).toEqual({ l2: 'BEND_MARK', l7: 'BEND_MARK' });
  });

  it('is on its own again once changed without it', () => {
    const s: Sketch = { ...marked(), cad: { text: '{}' } };
    expect(clone(s).cad).toBeUndefined();
  });
});

/** A plate of 100 by 50 with a bend line across, drawn over as the sketcher numbers it. */
const plate = (): CadCurve[] => [
  { id: 'l1', type: 'line', start: 'p1', end: 'p2', start_at: [0, 0], end_at: [100, 0] },
  { id: 'l2', type: 'line', start: 'p2', end: 'p3', start_at: [100, 0], end_at: [100, 50] },
  { id: 'l3', type: 'line', start: 'p3', end: 'p4', start_at: [100, 50], end_at: [0, 50] },
  { id: 'l4', type: 'line', start: 'p4', end: 'p1', start_at: [0, 50], end_at: [0, 0] },
  { id: 'l5', type: 'line', start: 'p5', end: 'p6', start_at: [30, 0], end_at: [30, 50] },
];
const shift = (curves: CadCurve[], x: number, y: number, first: number): CadCurve[] => curves.map((c, i) => ({
  ...c, id: `l${first + i}`, start_at: [c.start_at![0] + x, c.start_at![1] + y], end_at: [c.end_at![0] + x, c.end_at![1] + y],
}));

describe('a sketch of the built-in sketcher in the parametric one', () => {
  it('brings its relations and dimensions along', () => {
    const s = emptySketch();
    const [a, b, c, d, m] = [[0, 0], [80, 0], [80, 40], [40, 40], [40, 20]].map(([x, y]) => addPoint(s, x!, y!)) as [number, number, number, number, number];
    const base = addEntity(s, { kind: 'line', a, b }), side = addEntity(s, { kind: 'line', a: b, b: c });
    const hole = addEntity(s, { kind: 'circle', c: m, r: 6 }), ring = addEntity(s, { kind: 'circle', c: m, r: 9 });
    const arc = addEntity(s, { kind: 'arc', c: b, a: c, b: d });
    s.constraints.push(
      { id: s.next++, kind: 'distance', a, b, axis: 'aligned', value: 80, at: [0, -10] },
      { id: s.next++, kind: 'horizontal', line: base }, { id: s.next++, kind: 'perpendicular', a: base, b: side },
      { id: s.next++, kind: 'on', point: m, curve: side }, { id: s.next++, kind: 'midpoint', point: m, line: base },
      { id: s.next++, kind: 'symmetric', a, b, line: side }, { id: s.next++, kind: 'fix', point: a },
      { id: s.next++, kind: 'offset', point: m, line: base, value: 20, at: [5, 0] },
      { id: s.next++, kind: 'diameter', curve: hole, value: 12, at: [15, 15] },
      { id: s.next++, kind: 'angle', a: base, b: side, value: 90, at: [-12, 8], driven: true },
      { id: s.next++, kind: 'radius', curve: arc, value: 40, at: [0, 0] },
    );
    const drawn: CadCurve[] = [
      { id: 'l1', type: 'line', start: 'p1', end: 'p2', start_at: [0, 0], end_at: [80, 0] },
      { id: 'l2', type: 'line', start: 'p2', end: 'p3', start_at: [80, 0], end_at: [80, 40] },
      { id: 'c1', type: 'circle', center: 'p4', center_at: [40, 20], radius: 6 },
      { id: 'c2', type: 'circle', center: 'p5', center_at: [40, 20], radius: 9 },
      // An arc it has otherwise than it was: what hangs on it stays behind.
      { id: 'a1', type: 'arc', start: 'p3', end: 'p7', center: 'p6', start_at: [80, 40], end_at: [41, 40], center_at: [80, 0], radius: 40 },
    ];
    expect(ring).toBeGreaterThan(0);
    const { relations, commands, lost } = toCadRelations(s, drawn);
    expect(lost).toBe(1);
    // Two circles around one point.
    expect(relations).toEqual([{ type: 'concentric', curves: ['c1', 'c2'] }, { type: 'horizontal', curves: ['l1'] }]);
    const said = commands.map(({ command, params: { if_redundant: _, ...params } }) => [command.replace('sketch.', ''), params]);
    expect(said).toEqual([
      ['constraint.perpendicular', { a: 'l1', b: 'l2' }],
      ['constraint.coincident', { a: 'p4', b: 'l2' }],
      ['constraint.midpoint', { point: 'p4', line: 'l1' }],
      ['constraint.symmetry', { a: 'p1', b: 'p2', line: 'l2' }],
      ['constraint.fix', { entity: 'p1', fixed: true }],
      ['dimension', { entities: ['p1', 'p2'], type: 'aligned', text_at: [40, -10], value: 80 }],
      ['dimension', { entities: ['p4', 'l1'], type: 'distance', text_at: [45, 20], value: 20 }],
      ['dimension', { entities: ['c1'], type: 'diameter', text_at: [55, 35], value: 12 }],
      ['dimension', { entities: ['l1', 'l2'], type: 'angle', text_at: [68, 8], driven: true }],
    ]);
  });

  it('writes what it can into the document at once', () => {
    const bare = { app: 'x', features: [{ name: 'Base' }, { sketch: { points: [], curves: [{ id: 'l1' }, { id: 'c1' }, { id: 'c2' }], constraints: [{ id: 'k4', type: 'fix', p: 1 }], counters: { k: 4, l: 1 } } }] };
    const full = JSON.parse(withRelations(JSON.stringify(bare), [{ type: 'concentric', curves: ['c1', 'c2'] }, { type: 'vertical', curves: ['l1'] }]));
    expect(full.features[1].sketch).toEqual({ ...bare.features[1]!.sketch, counters: { k: 6, l: 1 }, constraints: [
      { id: 'k4', type: 'fix', p: 1 }, { id: 'k5', type: 'concentric', a: 1, b: 2 }, { id: 'k6', type: 'vertical', l: 0 },
    ] });
    expect(full.features[0]).toEqual(bare.features[0]);
  });

  it('tells whether that moved anything', () => {
    expect(unmoved(plate(), [...plate().reverse(), ...shift(plate(), 0, 80, 6)])).toBe(true);
    expect(unmoved(plate(), plate().slice(1))).toBe(false);
    expect(unmoved(plate(), shift(plate(), 0, 0.01, 1))).toBe(false);
    expect(unmoved([{ id: 'c1', type: 'circle', center_at: [0, 0], radius: 5 }], [{ id: 'c1', type: 'circle', center_at: [0, 0], radius: 5.1 }])).toBe(false);
  });
});

describe('copies in the parametric sketcher', () => {
  it('knows them from the pattern or the mirror line', () => {
    const text = JSON.stringify({ features: [{ name: 'no sketch' }, { sketch: {
      curves: [
        { id: 'l1', type: 'line', a: 1, b: 2 }, { id: 'c1', type: 'circle', c: 3, r: 5 }, { id: 'a1', type: 'arc', c: 6, a: 4, b: 5 },
        // A mirrored arc runs the other way; a mirrored line may start on the mirror line.
        { id: 'l4', type: 'line', a: 1, b: 12 }, { id: 'c2', type: 'circle', c: 13, r: 5 }, { id: 'a2', type: 'arc', c: 14, a: 16, b: 15 },
        { id: 'l7', type: 'line', a: 20, b: 21 }, { id: 'c7', type: 'circle', c: 22, r: 5 }, { id: 'l8', type: 'line', a: 23, b: 24 },
      ],
      constraints: [{ type: 'symmetric', p: 2, q: 12 }, { type: 'symmetric', p: 3, q: 13 }, { type: 'symmetric', p: 6, q: 14 }, { type: 'symmetric', p: 4, q: 15 }, { type: 'symmetric', p: 5, q: 16 }, { type: 'equal' }],
      patterns: [{ entities: ['p9', 'l1', 'c1'], instances: [{ curves: ['l7', 'c7'] }] }],
    } }] });
    expect(Object.fromEntries(copiesIn(text))).toEqual({ l4: 'l1', c2: 'c1', a2: 'a1', l7: 'l1', c7: 'c1' });
  });

  it('knows what was set off from another curve', () => {
    const line = (id: string, start: string, end: string, start_at: [number, number], end_at: [number, number]): CadCurve => ({ id, type: 'line', start, end, start_at, end_at });
    const curves: CadCurve[] = [
      line('l1', 'p1', 'p2', [0, 0], [90, 0]), { id: 'a1', type: 'arc', start: 'p2', end: 'p3', center: 'p4', start_at: [90, 0], end_at: [100, 10], center_at: [90, 10], radius: 10 },
      line('l2', 'p3', 'p5', [100, 10], [100, 50]), { id: 'c1', type: 'circle', center: 'p6', center_at: [40, 25], radius: 8 },
      line('l5', 'p11', 'p12', [0, -5], [90, -5]), { id: 'a2', type: 'arc', start: 'p12', end: 'p13', center: 'p14', start_at: [90, -5], end_at: [105, 10], center_at: [90, 10], radius: 15 },
      line('l6', 'p13', 'p15', [105, 10], [105, 50]), { id: 'c2', type: 'circle', center: 'p16', center_at: [40, 25], radius: 5 },
      // Drawn on from the run later, and one beside another by chance.
      line('l7', 'p15', 'p17', [105, 50], [130, 80]), line('l8', 'p20', 'p21', [0, 5], [90, 5]),
    ];
    const text = JSON.stringify({ features: [{ sketch: { constraints: [{ type: 'offset_distance', output: 'l5', value: 5 }, { type: 'offset_distance', output: 'c2', value: 3 }, { type: 'offset_distance', output: 'l99', value: 5 }, { type: 'equal' }] } }] });
    expect(Object.fromEntries(offsetsIn(text, curves))).toEqual({ l5: 'l1', a2: 'a1', l6: 'l2', c2: 'c1' });
    expect(offsetsIn('{}', curves).size).toBe(0);
  });

  it('finds what was set down elsewhere, turned or not', () => {
    expect(Object.fromEntries(copiedFrom(shift(plate(), 0, 80, 6), plate()))).toEqual({ l6: 'l1', l7: 'l2', l8: 'l3', l9: 'l4', l10: 'l5' });
    // Of lines of one length the one that was selected counts.
    const [bend] = shift([plate()[4]!], 200, 0, 6);
    expect(copiedFrom([bend!], [plate()[4]!, ...plate()]).get('l6')).toBe('l5');
    // A quarter turn, among curves that fit only in part.
    const turned = plate().slice(3).map((c, i): CadCurve => ({ id: `l${20 + i}`, type: 'line', start_at: [300 - c.start_at![1], c.start_at![0]], end_at: [300 - c.end_at![1], c.end_at![0]] }));
    expect(Object.fromEntries(copiedFrom(turned, plate()))).toEqual({ l20: 'l4', l21: 'l5' });
    expect(copiedFrom([{ id: 'l30', type: 'line', start_at: [0, 0], end_at: [7, 0] }], plate()).size).toBe(0);
    expect(copiedFrom([], plate()).size).toBe(0);
  });

  it('puts them on the layer of their original', () => {
    const before = fromCad(plate())!, layers = { l5: 'BEND' };
    const next = fromCad([...plate(), ...shift(plate(), 0, 80, 6), ...shift(plate(), 0, 160, 11)])!;
    const copies = new Map([['l10', 'l5'], ['l15', 'l10'], ['l6', 'l1']]);
    expect(keepLayers(next.sketch, next.ids, before.sketch, layers, copies)).toEqual({ l5: 'BEND', l10: 'BEND', l15: 'BEND' });
    expect(next.sketch.entities.map((e) => e.layer ?? '').join('')).toBe('BENDBENDBEND');
  });
});

describe('curves drawn into an imported contour', () => {
  /** Lines between corners, each on its layer. */
  const drawn = (...lines: [number, number, number, number, string?][]): (string | undefined)[] => {
    const s = emptySketch(), corners = new Map<string, number>();
    const at = (x: number, y: number): number => { const key = `${x},${y}`; if (!corners.has(key)) corners.set(key, addPoint(s, x, y)); return corners.get(key)!; };
    const ids = lines.map(([x, y, u, v, layer]) => addEntity(s, { kind: 'line', a: at(x, y), b: at(u, v), ...(layer ? { layer } : {}) }));
    const found = contourLayers(s);
    return ids.map((id) => found.get(id));
  };

  it('go on its layer', () => {
    // A corner cut off, and one cut off in two strokes, drawn either way round.
    expect(drawn([0, 0, 90, 0, 'CUT'], [100, 10, 100, 50, 'CUT'], [90, 0, 100, 10], [100, 50, 10, 50, 'CUT'], [0, 40, 0, 0, 'CUT'], [4, 44, 10, 50], [4, 44, 0, 40]))
      .toEqual([undefined, undefined, 'CUT', undefined, undefined, 'CUT', 'CUT']);
  });

  it('stay as they are where they close none', () => {
    // A line on from a bend line, a hole, and a plate the bend line ends on.
    expect(drawn([0, 25, 100, 25, 'BEND'], [100, 25, 120, 25])).toEqual([undefined, undefined]);
    expect(drawn([0, 0, 100, 0, 'CUT'], [10, 10, 20, 10], [20, 10, 20, 20], [20, 20, 10, 10])).toEqual([undefined, undefined, undefined, undefined]);
    expect(drawn([0, 0, 100, 0], [100, 0, 100, 25], [100, 25, 100, 50], [100, 50, 0, 50], [0, 50, 0, 25], [0, 25, 0, 0], [0, 25, 100, 25, 'BEND'])).toEqual(Array(7).fill(undefined));
  });

  it('are written with it', () => {
    const s = emptySketch();
    const [a, b, c] = [[0, 0], [10, 0], [5, 8]].map(([x, y]) => addPoint(s, x!, y!)) as [number, number, number];
    addEntity(s, { kind: 'line', a, b, layer: 'CUT' }); addEntity(s, { kind: 'line', a: b, b: c, layer: 'CUT' }); addEntity(s, { kind: 'line', a: c, b: a });
    expect(toDxf(s).split('\r\n').filter((_, i, all) => i % 2 && all[i - 1] === '8')).toEqual(['CUT', 'CUT', 'CUT']);
  });
});
