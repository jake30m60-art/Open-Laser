// Between the parametric sketcher (SolidCraft, embedded in the sketch page)
// and OpenLaser's own sketch, which is what gets cut, kept and shown. The
// sketcher's drawing is taken over curve by curve, exactly; its document,
// with every relation, dimension and parameter, travels along in `cad`.
import { sampled } from './curves';
import { labelAt } from './annotations';
import { angleOf, boundsOf, dist, distanceTo, midOf, shapeOf } from './geometry';
import { addEntity, addPoint, clampedKnots, emptySketch, isDimension, placedText, point, type Constraint, type Dimension, type Entity, type Id, type Sketch } from './model';
import { toDxf } from './dxf';

type At = [number, number];
type Vec = { x: number; y: number };

/** A curve as the sketcher's `sketch.inspect` reports it. */
export interface CadCurve {
  id: string;
  type: string;
  construction?: boolean;
  /** The ids of its points. */
  start?: string; end?: string; center?: string;
  start_at?: At; end_at?: At;
  center_at?: At; radius?: number;
  major_at?: At; minor_radius?: number;
  apex_at?: At; rho?: number;
  control?: boolean; periodic?: boolean; degree?: number;
  points_at?: At[]; knots?: number[]; weights?: number[];
  tangent_handles?: { at: At }[];
}

/** What the parametric sketcher keeps with a sketch. */
export interface CadDocument {
  /** Its document, as it exports and imports it. */
  text: string;
  /** The layer of each curve that has one, by the sketcher's own id. */
  layers?: Record<string, string>;
}

const vec = (p: At): Vec => ({ x: p[0], y: p[1] });

/** The Bézier poles, three to a span, of the cubic through `points`: chords
 *  set the parameter, and without handles the ends run out straight. */
export function fitPoles(points: Vec[], periodic: boolean, handles: Vec[]): Vec[] | null {
  const n = points.length - 1;
  if (n < 1 || (periodic && n < 3)) return null;
  const h = points.slice(1).map((p, i) => dist(points[i]!, p));
  if (h.some((d) => d < 1e-9)) return null;
  const at = (i: number): number => ((i % n) + n) % n;
  const count = periodic ? n : n + 1;
  let m: Vec[];
  if (handles.length) {
    if (handles.length !== count) return null;
    m = handles.map((q, i) => {
      const p = points[i]!;
      const first = i === 0 && !periodic, last = i === n && !periodic;
      const span = first ? h[0]! : last ? h[n - 1]! : (h[at(i - 1)]! + h[at(i)]!) / 2;
      const k = (last ? -3 : 3) / span;
      return { x: (q.x - p.x) * k, y: (q.y - p.y) * k };
    });
  } else {
    // Equal bending on both sides of every point. The system is strongly
    // diagonal, so sweeping over it settles to rounding within a few dozen.
    m = Array.from({ length: count }, () => ({ x: 0, y: 0 }));
    const solve = (axis: 'x' | 'y'): void => {
      const p = points.map((q) => q[axis]);
      for (let round = 0; round < 80; round++) {
        for (let i = 0; i < count; i++) {
          if (!periodic && i === 0) { m[0]![axis] = (3 * (p[1]! - p[0]!) / h[0]! - m[1]![axis]) / 2; continue; }
          if (!periodic && i === n) { m[n]![axis] = (3 * (p[n]! - p[n - 1]!) / h[n - 1]! - m[n - 1]![axis]) / 2; continue; }
          const before = periodic ? at(i - 1) : i - 1, after = periodic ? at(i + 1) : i + 1;
          const a = h[before]!, b = h[i]!;
          m[i]![axis] = (3 * (b * (p[i]! - p[before]!) / a + a * (p[i + 1]! - p[i]!) / b) - b * m[before]![axis] - a * m[after]![axis]) / (2 * (a + b));
        }
      }
    };
    solve('x'); solve('y');
  }
  const poles: Vec[] = [points[0]!];
  for (let i = 0; i < n; i++) {
    const p = points[i]!, q = points[i + 1]!, k = h[i]! / 3, u = m[i]!, v = m[periodic ? at(i + 1) : i + 1]!;
    poles.push({ x: p.x + u.x * k, y: p.y + u.y * k }, { x: q.x - v.x * k, y: q.y - v.y * k }, q);
  }
  return poles;
}

/** Knots of cubic Bézier spans joined end to end. */
const spanKnots = (poles: number): number[] => {
  const spans = (poles - 1) / 3;
  return [0, 0, 0, 0, ...Array.from({ length: spans - 1 }, (_, i) => [i + 1, i + 1, i + 1]).flat(), spans, spans, spans, spans];
};

/** The Bézier poles of the closed uniform cubic over a loop of control points. */
function loopPoles(p: Vec[]): Vec[] {
  const n = p.length, at = (i: number): Vec => p[i % n]!;
  const mix = (...parts: [number, Vec][]): Vec => parts.reduce((s, [k, q]) => ({ x: s.x + k * q.x, y: s.y + k * q.y }), { x: 0, y: 0 });
  const joint = (i: number): Vec => mix([1 / 6, at(i)], [4 / 6, at(i + 1)], [1 / 6, at(i + 2)]);
  const poles = [joint(0)];
  for (let i = 0; i < n; i++) poles.push(mix([2 / 3, at(i + 1)], [1 / 3, at(i + 2)]), mix([1 / 3, at(i + 1)], [2 / 3, at(i + 2)]), joint(i + 1));
  poles[poles.length - 1] = poles[0]!;
  return poles;
}

/** A curve's poles, or null when it is of a kind not known here. */
function splineOf(c: CadCurve): { poles: Vec[]; degree: number; knots: number[]; weights?: number[] } | null {
  const points = (c.points_at ?? []).map(vec);
  if (points.length < 2) return null;
  if (!c.control) {
    const poles = fitPoles(points, !!c.periodic, (c.tangent_handles ?? []).map((t) => vec(t.at)));
    return poles && { poles, degree: 3, knots: spanKnots(poles.length) };
  }
  const degree = Math.min(c.degree ?? 3, points.length - 1);
  if (c.periodic) {
    if (degree !== 3 || c.knots || c.weights?.some((w) => w !== 1)) return null;
    const poles = loopPoles(points);
    return { poles, degree, knots: spanKnots(poles.length) };
  }
  const knots = c.knots ?? clampedKnots(points.length, degree);
  const clamped = knots.length === points.length + degree + 1
    && knots.slice(0, degree + 1).every((k) => k === knots[0]) && knots.slice(-degree - 1).every((k) => k === knots.at(-1));
  if (!clamped || (c.weights && c.weights.length !== points.length)) return null;
  return { poles: points, degree, knots, ...(c.weights ? { weights: c.weights } : {}) };
}

/** The sketcher's curves as a sketch, and which curve each entity is. Null
 *  when one that gets cut is of a kind not known here. */
export function fromCad(curves: readonly CadCurve[]): { sketch: Sketch; ids: Map<Id, string> } | null {
  const sketch = emptySketch();
  const ids = new Map<Id, string>();
  const known = new Map<string, Id>();
  // Curves that meet share their point, as everywhere in a sketch.
  const at = (p: Vec): Id => {
    const key = `${Math.round(p.x * 1e6)},${Math.round(p.y * 1e6)}`;
    const found = known.get(key);
    if (found !== undefined) return found;
    const id = addPoint(sketch, p.x, p.y);
    known.set(key, id);
    return id;
  };
  for (const c of curves) {
    let id: Id | null = null;
    if (c.type === 'line' && c.start_at && c.end_at) {
      if (dist(vec(c.start_at), vec(c.end_at)) < 1e-6) continue;
      id = addEntity(sketch, { kind: 'line', a: at(vec(c.start_at)), b: at(vec(c.end_at)) });
    } else if (c.type === 'circle' && c.center_at && c.radius) {
      id = addEntity(sketch, { kind: 'circle', c: at(vec(c.center_at)), r: c.radius });
    } else if (c.type === 'arc' && c.center_at && c.start_at && c.end_at) {
      id = addEntity(sketch, { kind: 'arc', c: at(vec(c.center_at)), a: at(vec(c.start_at)), b: at(vec(c.end_at)) });
    } else if (c.type === 'ellipse' && c.center_at && c.major_at && c.minor_radius && !c.start_at) {
      id = addEntity(sketch, { kind: 'ellipse', c: at(vec(c.center_at)), m: at(vec(c.major_at)), r: c.minor_radius });
    } else if (c.type === 'conic' && c.start_at && c.end_at && c.apex_at && c.rho) {
      const w = c.rho / (1 - c.rho);
      id = addEntity(sketch, {
        kind: 'spline', degree: 2, knots: [0, 0, 0, 1, 1, 1], poles: [at(vec(c.start_at)), at(vec(c.apex_at)), at(vec(c.end_at))],
        ...(Math.abs(w - 1) > 1e-12 ? { weights: [1, w, 1] } : {}),
      });
    } else if (c.type === 'spline') {
      const spline = splineOf(c);
      if (spline) id = addEntity(sketch, { kind: 'spline', ...spline, poles: spline.poles.map(at) });
    }
    if (id === null) { if (c.construction) continue; return null; }
    if (c.construction) sketch.entities.at(-1)!.construction = true;
    ids.set(id, c.id);
  }
  return { sketch, ids };
}

/** A sketch as the sketcher's document keeps it; its points go by number. */
interface Stored {
  curves?: { id: string; type: string; a?: number; b?: number; c?: number; r?: number }[];
  constraints?: { type: string; p?: number; q?: number; output?: string; value?: number }[];
  patterns?: { entities: string[]; instances: { curves: string[] }[] }[];
  groups?: { curves: string[] }[];
}
const storedIn = (text: string): Stored[] =>
  ((JSON.parse(text) as { features?: { sketch?: Stored }[] }).features ?? []).flatMap((f) => f.sketch ?? []);

/** The curves that belong to a group, such as those of a text: they move as
 *  one, so nothing is done to a single one of them. */
export const groupedCurves = (text: string): Set<string> =>
  new Set(storedIn(text).flatMap((s) => s.groups ?? []).flatMap((g) => g.curves));

/** The curve each copy in the sketcher's document was made from: a pattern
 *  lists its copies, and a mirrored curve hangs on the points of the one it
 *  mirrors. */
export function copiesIn(text: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const { curves = [], constraints = [], patterns = [] } of storedIn(text)) {
    const mirrored = new Map(constraints.flatMap((c) => (c.type === 'symmetric' ? [[c.q, c.p] as const] : [])));
    const key = (c: (typeof curves)[number], at: (p: number) => number): string =>
      [c.type, c.r?.toFixed(4), ...[c.a, c.b, c.c].flatMap((p) => (p === undefined ? [] : [at(p)])).sort()].join();
    const known = new Map(curves.map((c) => [key(c, (p) => p), c.id]));
    for (const c of curves) {
      const from = known.get(key(c, (p) => mirrored.get(p) ?? p));
      if (from !== undefined && from !== c.id) out.set(c.id, from);
    }
    const ids = new Set(curves.map((c) => c.id));
    for (const { entities, instances } of patterns) {
      const from = entities.filter((id) => ids.has(id));
      for (const copy of instances) copy.curves.forEach((id, i) => { if (from[i] !== undefined) out.set(id, from[i]); });
    }
  }
  return out;
}

/** Where a curve lies: its ends, its centre, the points that shape it. */
const spotsOf = (c: CadCurve): Vec[] => [c.start_at, c.end_at, c.center_at, ...(c.points_at ?? [])].flatMap((p) => (p ? [vec(p)] : []));
const alike = (a: CadCurve, b: CadCurve): boolean => a.type === b.type && Math.abs((a.radius ?? 0) - (b.radius ?? 0)) < 1e-4;

/** Whether the curves `before` still lie where they did, among `after`. */
export function unmoved(before: readonly CadCurve[], after: readonly CadCurve[]): boolean {
  const now = new Map(after.map((c) => [c.id, c]));
  return before.every((c) => {
    const n = now.get(c.id), at = spotsOf(c);
    return !!n && Math.abs((n.radius ?? 0) - (c.radius ?? 0)) < 1e-3 && spotsOf(n).every((p, i) => dist(p, at[i]!) < 1e-3);
  });
}

/** Whether `c` runs beside `s` at a distance of `gap`. */
function beside(s: CadCurve, c: CadCurve, gap: number): boolean {
  const [a, b] = spotsOf(s), [p, q] = spotsOf(c);
  if (s.type !== c.type || !a || !p) return false;
  if (s.type === 'circle' || s.type === 'arc') {
    return dist(vec(s.center_at!), vec(c.center_at!)) < 1e-4 && Math.abs(Math.abs(s.radius! - c.radius!) - gap) < 1e-4;
  }
  if (s.type !== 'line' || !b || !q) return false;
  const long = dist(a, b), along = { x: (b.x - a.x) / long, y: (b.y - a.y) / long };
  const off = (at: Vec): number => along.x * (at.y - a.y) - along.y * (at.x - a.x);
  const mid = along.x * ((p.x + q.x) / 2 - a.x) + along.y * ((p.y + q.y) / 2 - a.y);
  return Math.abs(Math.abs(off(p)) - gap) < 1e-4 && Math.abs(off(p) - off(q)) < 1e-4 && mid > -gap && mid < long + gap;
}

/** The curve each one set off from another was made from: the sketcher's
 *  document keeps the first curve of such a run and how far off it is. */
export function offsetsIn(text: string, curves: readonly CadCurve[]): Map<string, string> {
  const out = new Map<string, string>();
  for (const { type, output, value = 0 } of storedIn(text).flatMap((s) => s.constraints ?? [])) {
    const first = type === 'offset_distance' ? curves.find((c) => c.id === output) : undefined;
    if (!first) continue;
    const run = new Set([first]);
    for (const c of run) for (const next of curves) if ([next.start, next.end].some((p) => p !== undefined && (p === c.start || p === c.end))) run.add(next);
    for (const c of run) {
      const from = curves.find((s) => !run.has(s) && beside(s, c, Math.abs(value)));
      if (from) out.set(c.id, from.id);
    }
  }
  return out;
}

/** What `copies` were made from, when one shift or turn leads to all of them
 *  from curves of `sources`; those first in the list are tried first. */
export function copiedFrom(copies: readonly CadCurve[], sources: readonly CadCurve[]): Map<string, string> {
  const first = copies[0], [to, toward] = first ? spotsOf(first) : [];
  if (!first || !to) return new Map();
  // The curves by where they start, on a grid of hundredths.
  const cell = (n: number): number => Math.floor(n * 100);
  const starts = new Map<string, { source: CadCurve; spots: Vec[] }[]>();
  for (const source of sources) {
    const spots = spotsOf(source), [p] = spots;
    if (!p) continue;
    const key = `${cell(p.x)},${cell(p.y)}`, there = starts.get(key);
    if (there) there.push({ source, spots }); else starts.set(key, [{ source, spots }]);
  }
  const startingAt = ({ x, y }: Vec) => [...new Set([-1e-4, 1e-4].flatMap((dx) => [-1e-4, 1e-4].map((dy) => `${cell(x + dx)},${cell(y + dy)}`)))].flatMap((key) => starts.get(key) ?? []);
  for (const source of sources) {
    const [from, along] = spotsOf(source);
    if (!from || !alike(source, first)) continue;
    const turn = toward && along ? angleOf(to, toward) - angleOf(from, along) : 0;
    const cos = Math.cos(turn), sin = Math.sin(turn);
    const back = ({ x, y }: Vec): Vec => ({ x: from.x + cos * (x - to.x) + sin * (y - to.y), y: from.y - sin * (x - to.x) + cos * (y - to.y) });
    const made = new Map<string, string>();
    for (const copy of copies) {
      const at = spotsOf(copy).map(back);
      const its = at[0] && startingAt(at[0]).find((s) => alike(s.source, copy) && s.spots.every((p, i) => !!at[i] && dist(p, at[i]) < 1e-4));
      if (!its) break;
      made.set(copy.id, its.source.id);
    }
    if (made.size === copies.length) return made;
  }
  return new Map();
}

/** The lines, arcs and circles of the sketcher's own DXF export: how a curve
 *  not known here still gets cut, in short lines along it. */
export function fromCadDxf(text: string): Sketch {
  const curves: CadCurve[] = [];
  const lines = text.split(/\r?\n/);
  let kind = '';
  let v: Record<string, number> = {};
  const flush = (): void => {
    const p = (x: string, y: string): At => [v[x] ?? 0, v[y] ?? 0];
    if (kind === 'LINE') curves.push({ id: '', type: 'line', start_at: p('10', '20'), end_at: p('11', '21') });
    else if (kind === 'CIRCLE') curves.push({ id: '', type: 'circle', center_at: p('10', '20'), radius: v['40'] });
    else if (kind === 'ARC') {
      const [x, y] = p('10', '20'), r = v['40'] ?? 0;
      const on = (deg: number): At => [x + r * Math.cos(deg * Math.PI / 180), y + r * Math.sin(deg * Math.PI / 180)];
      curves.push({ id: '', type: 'arc', center_at: [x, y], radius: r, start_at: on(v['50'] ?? 0), end_at: on(v['51'] ?? 0) });
    }
  };
  for (let i = 0; i + 1 < lines.length; i += 2) {
    const code = lines[i]!.trim(), value = lines[i + 1]!.trim();
    if (code === '0') { flush(); kind = value; v = {}; } else v[code] = Number(value);
  }
  flush();
  return fromCad(curves)!.sketch;
}

/** Points spread along a curve, its middle among them. */
function along(sketch: Sketch, e: Entity): Vec[] {
  const shape = shapeOf(sketch, e);
  if (e.kind === 'line') { const a = point(sketch, e.a), b = point(sketch, e.b); return [0.25, 0.5, 0.75].map((t) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })); }
  if (e.kind === 'circle') { const c = point(sketch, e.c); return [0.3, 2.4, 4.5].map((t) => ({ x: c.x + e.r * Math.cos(t), y: c.y + e.r * Math.sin(t) })); }
  if (e.kind === 'arc') { const m = midOf(shape); return [point(sketch, e.a), ...(m ? [m] : []), point(sketch, e.b)]; }
  const all = sampled(sketch, e);
  return [0.25, 0.5, 0.75].map((t) => all[Math.round(t * (all.length - 1))]!);
}

/** Finds, for curves of `next`, the one `among` those of `before` that each
 *  runs along, for what it hands down. */
function originsAmong(next: Sketch, before: Sketch, among: Entity[]): (e: Entity) => Entity | undefined {
  const near = 0.02;
  const all = among.map((o) => { const shape = shapeOf(before, o); return { o, shape, box: boundsOf(shape) }; });
  return (e) => {
    if (!all.length) return undefined;
    const at = along(next, e);
    return all.find(({ shape, box }) => at.every((p) =>
      p.x > box.minX - near && p.x < box.maxX + near && p.y > box.minY - near && p.y < box.maxY + near && distanceTo(shape, p) < near))?.o;
  };
}

/** Gives each entity its layer: by the curve it is, by the one it is a copy
 *  of, or by the curve of the sketch before that it is a piece of. Returns
 *  the layers by curve. */
export function keepLayers(next: Sketch, ids: Map<Id, string>, before: Sketch, layers: Record<string, string>, copies?: Map<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  const layered = before.entities.filter((e) => e.layer && e.layer !== '0');
  if (!layered.length && !Object.keys(layers).length) return out;
  const origin = originsAmong(next, before, layered);
  for (const e of next.entities) {
    const id = ids.get(e.id), from = id === undefined ? undefined : copies?.get(id);
    const layer = (id !== undefined ? layers[id] : undefined) ?? (from !== undefined ? out[from] ?? layers[from] : undefined) ?? origin(e)?.layer;
    if (!layer) continue;
    e.layer = layer;
    if (id !== undefined) out[id] = layer;
  }
  return out;
}

/** The entities of `next` drawn over construction of `before`. */
export function overConstruction(next: Sketch, before: Sketch): Id[] {
  const origin = originsAmong(next, before, before.entities.filter((e) => e.construction));
  return next.entities.filter(origin).map((e) => e.id);
}

/** What a sketch drawn elsewhere takes into the sketcher: its curves,
 *  construction with them, and each text as a drawing of its own. */
export function toCadDxf(sketch: Sketch): { curves: string | null; texts: string[] } {
  const bare = { ...sketch, texts: undefined, entities: sketch.entities.map((e) => ({ ...e, construction: false })) } as Sketch;
  return {
    curves: bare.entities.length ? toDxf(bare) : null,
    texts: (sketch.texts ?? []).filter((t) => placedText(t).length).map((t) => toDxf({ ...emptySketch(), texts: [t] })),
  };
}

/** One of the sketcher's commands. */
export interface CadCommand { command: string; params: Record<string, unknown> }
/** A relation written into the sketcher's document. That takes any number at
 *  once; after a command the whole sketch is solved, and an imported sheet
 *  has a thousand straight edges. */
export interface CadRelation { type: 'horizontal' | 'vertical' | 'concentric'; curves: string[] }

/** The sketcher's document `text` with `relations` added to its sketch. */
export function withRelations(text: string, relations: readonly CadRelation[]): string {
  const file = JSON.parse(text) as { features: { sketch?: { curves: { id: string }[]; constraints?: object[]; counters?: { k?: number } } }[] };
  const { sketch } = file.features.find((f) => f.sketch)!;
  const at = new Map(sketch!.curves.map((c, i) => [c.id, i]));
  const constraints = (sketch!.constraints ??= []), counters = (sketch!.counters ??= {});
  for (const { type, curves } of relations) {
    const [a, b] = curves.map((id) => at.get(id));
    counters.k = (counters.k ?? 0) + 1;
    constraints.push({ id: `k${counters.k}`, type, ...(type === 'concentric' ? { a, b } : { l: a }) });
  }
  return JSON.stringify(file);
}

/** Whether curve `c` is the entity `e`, drawn over. */
function drawnFrom(sketch: Sketch, e: Entity, c: CadCurve | undefined): c is CadCurve {
  if (c?.type !== e.kind) return false;
  const on = (id: Id, at?: At): boolean => !!at && dist(point(sketch, id), vec(at)) < 1e-3;
  if (e.kind === 'line') return on(e.a, c.start_at) && on(e.b, c.end_at);
  if (e.kind === 'arc') return on(e.a, c.start_at) && on(e.b, c.end_at) && on(e.c, c.center_at);
  return e.kind === 'circle' && on(e.c, c.center_at);
}

/** What holds a sketch of the built-in sketcher in shape, for the sketcher
 *  that drew its curves over as `drawn`, one after the other: what goes into
 *  its document, then the points its curves share, its other relations and
 *  its dimensions. `lost` counts the dimensions of curves it does not have
 *  as they were. */
export function toCadRelations(sketch: Sketch, drawn: readonly CadCurve[]): { relations: CadRelation[]; commands: CadCommand[]; lost: number } {
  type Ref = string | undefined;
  const curves = new Map<Id, string>(), points = new Map<Id, string>(), centres = new Map<Id, string>();
  const relations: CadRelation[] = [], commands: CadCommand[] = [];
  const hold = (kind: string, params: Record<string, Ref>, more = {}): CadCommand | null =>
    Object.values(params).includes(undefined) ? null : { command: `sketch.constraint.${kind}`, params: { ...params, ...more, if_redundant: 'refuse' } };
  const size = (d: Dimension, type: string, ...entities: Ref[]): CadCommand | null => {
    const text = labelAt(sketch, d);
    return entities.includes(undefined) ? null
      : { command: 'sketch.dimension', params: { entities, type, text_at: [text.x, text.y], ...(d.driven ? { driven: true } : { value: d.value }) } };
  };
  sketch.entities.forEach((e, i) => {
    const c = drawn[i];
    if (!drawnFrom(sketch, e, c)) return;
    curves.set(e.id, c.id);
    const its: [Id, Ref][] = e.kind === 'line' ? [[e.a, c.start], [e.b, c.end]] : e.kind === 'arc' ? [[e.a, c.start], [e.b, c.end], [e.c, c.center]] : e.kind === 'circle' ? [[e.c, c.center]] : [];
    for (const [id, at] of its) {
      const known = points.get(id);
      if (at === undefined || known === at) continue;
      const other = at === c.center ? centres.get(id) : undefined;
      if (known === undefined) points.set(id, at);
      else if (other !== undefined) relations.push({ type: 'concentric', curves: [other, c.id] });
      else commands.push(hold('coincident', { a: known, b: at })!);
    }
    if ((e.kind === 'arc' || e.kind === 'circle') && !centres.has(e.c)) centres.set(e.c, c.id);
  });
  const command = (c: Constraint): CadCommand | null => {
    const curve = (id: Id): Ref => curves.get(id), at = (id: Id): Ref => points.get(id);
    switch (c.kind) {
      case 'horizontal': case 'vertical': {
        const line = curve(c.line);
        if (line !== undefined) relations.push({ type: c.kind, curves: [line] });
        return null;
      }
      case 'midpoint': return hold('midpoint', { point: at(c.point), line: curve(c.line) });
      case 'on': return hold('coincident', { a: at(c.point), b: curve(c.curve) });
      case 'symmetric': return hold('symmetry', { a: at(c.a), b: at(c.b), line: curve(c.line) });
      case 'fix': return hold('fix', { entity: at(c.point) }, { fixed: true });
      case 'distance': return size(c, c.axis, at(c.a), at(c.b));
      case 'offset': return size(c, 'distance', at(c.point), curve(c.line));
      case 'angle': return size(c, 'angle', curve(c.a), curve(c.b));
      case 'diameter': case 'radius': return size(c, c.kind, curve(c.curve));
      default: return hold(c.kind, { a: curve(c.a), b: curve(c.b) });
    }
  };
  const sizes = sketch.constraints.filter(isDimension).map(command);
  commands.push(...[...sketch.constraints.filter((c) => !isDimension(c)).map(command), ...sizes].filter((c) => c !== null));
  return { relations, commands, lost: sizes.filter((c) => c === null).length };
}
