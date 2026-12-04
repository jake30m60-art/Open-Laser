// Bend reliefs for sheet metal folded by hand: the bend line is cut
// through almost all its length, and what is left are torsion webs.
// Each slot runs along the line and ends in a hook that leaves it at an
// angle; the next slot starts with a hook from the other side, parallel to
// it. Between the two hooks stays a narrow diagonal web, which twists
// instead of bending, so the faces turn about their inner edges and do not
// wedge against each other. With the truss layout the webs alternate their
// lean (/ \ / \) and the fold does not walk sideways.
import { add, dist, distanceTo, scale, shapeOf, sub, type Shape, type Vec } from './geometry';
import { addEntity, addPoint, clone, type Id, type Sketch } from './model';

export interface BendOptions {
  /** Sheet thickness. */
  thickness: number;
  /** How far the sheet is folded, degrees from flat. Sets the slot width and hook length it needs. */
  angle: number;
  /** Solid material left between the outermost slots and the line's ends. */
  margin: number;
  /** Width of each slot. */
  slot: number;
  /** Width of each torsion web, measured square to the hooks. */
  web: number;
  /** Length of a hook along its own direction. */
  hook: number;
  /** Angle of the hooks to the bend line, degrees. */
  hookAngle: number;
  /** Wished length of the straight part of each slot; the count follows from it. */
  length: number;
  /** Alternate the lean of the webs. */
  truss: boolean;
}

/** Defaults that suit the sheet and the fold.
 *
 *  Slot: the torsion webs let the faces turn about their inner edges, but
 *  not exactly; the slot leaves room for the pivot to sit up to an eighth
 *  of the sheet below the inner face, which takes 2 · t/8 · tan(angle/2).
 *  Hook: a web twists by the bend angle, so its length grows with the
 *  angle to keep the twist per millimetre (and the strain) the same:
 *  3.5 · t at 90°, never shorter than 2 · t.
 *  Hook angle: the hooks reach about 1.5 · t to the side of the bend line,
 *  so longer hooks lie flatter and come no nearer to other cuts; between
 *  15° and 30°.
 *  Web as wide as the sheet, straight slot 5 · t, margin 1.5 · t but at
 *  least 3 mm. */
export function bendDefaults(thickness: number, angle = 90): BendOptions {
  const t = thickness > 0 ? thickness : 2;
  const a = angle > 0 && angle < 180 ? angle : 90;
  const slot = Math.max(0.2, Math.ceil(((t / 4) * Math.tan((a * Math.PI) / 360)) * 20 - 1e-9) / 20);
  const hook = round(Math.max(2 * t, 3.5 * t * (a / 90)));
  const hookAngle = Math.min(30, Math.max(15, Math.round((Math.asin(Math.min(1, (1.5 * t) / hook)) * 180) / Math.PI)));
  return { thickness: t, angle: a, margin: round(Math.max(3, 1.5 * t)), slot: round(slot), web: t, hook, hookAngle, length: round(5 * t), truss: true };
}

const round = (v: number): number => Math.round(v * 100) / 100;

export interface BendLayout {
  /** The centre line of every slot, from the start of the bend line to its end. */
  paths: Vec[][];
  /** Length of the straight part of each slot. */
  straight: number;
}

/** Where the slots go along the bend line from `a` to `b`, or why none fit. */
export function bendLayout(a: Vec, b: Vec, o: BendOptions): BendLayout | { error: string } {
  if (!(o.angle > 0 && o.angle < 180)) return { error: 'The bend angle must lie between 0° and 180°.' };
  if (!(o.thickness > 0 && o.slot > 0 && o.web > 0 && o.hook >= 0 && o.margin >= 0 && o.length > 0)) return { error: 'Every bend value must be above zero.' };
  if (!(o.hookAngle > 0 && o.hookAngle < 90)) return { error: 'The hook angle must lie between 0° and 90°.' };
  const total = dist(a, b);
  const u = scale(sub(b, a), 1 / (total || 1));
  const v = { x: -u.y, y: u.x };
  const at = (along: number, across: number): Vec => add(a, add(scale(u, along), scale(v, across)));
  const r0 = o.margin + o.slot / 2;
  const usable = total - 2 * r0;
  const w = (o.hookAngle * Math.PI) / 180;
  const hx = o.hook * Math.cos(w), hy = o.hook * Math.sin(w);
  // Centre lines of two neighbouring hooks lie this far apart along the bend line.
  const gap = (o.web + o.slot) / Math.sin(w);
  let n = Math.max(1, Math.round((usable + gap) / (o.length + gap)));
  while (n > 1 && (usable - (n - 1) * gap) / n < o.slot) n--;
  const straight = (usable - (n - 1) * gap) / n;
  if (!(straight > 0)) return { error: 'The bend line is too short for this margin.' };
  if (n > 2000) return { error: 'That would make more than 2000 slots.' };
  const paths: Vec[][] = [];
  let r = r0;
  for (let i = 0; i < n; i++) {
    const start = r, end = r + straight;
    const path: Vec[] = [];
    if (i > 0) path.push(at(start - hx, -side(i - 1, o.truss) * hy));
    path.push(at(start, 0), at(end, 0));
    if (i < n - 1) path.push(at(end + hx, side(i, o.truss) * hy));
    paths.push(path);
    r = end + gap;
  }
  return { paths, straight };
}

/** Which side the hooks of gap `k` lean to: always the same, or alternating for the truss. */
const side = (k: number, truss: boolean): number => (truss && k % 2 === 1 ? -1 : 1);

/** One closed slot around a centre line: straight sides mitred at the bends, round ends.
 *  Arcs run counter-clockwise, as the sketch keeps them. */
export function slotOutline(path: Vec[], width: number): Shape[] {
  const r = width / 2;
  const k = path.length;
  const dirs = path.slice(1).map((q, i) => { const d = sub(q, path[i]!); return scale(d, 1 / (Math.hypot(d.x, d.y) || 1)); });
  const normals = dirs.map((d) => ({ x: -d.y, y: d.x }));
  const offset = (sign: number): Vec[] => path.map((p, i) => {
    if (i === 0) return add(p, scale(normals[0]!, sign * r));
    if (i === k - 1) return add(p, scale(normals[k - 2]!, sign * r));
    const m = add(normals[i - 1]!, normals[i]!);
    const ml = Math.hypot(m.x, m.y) || 1;
    const n = scale(m, 1 / ml);
    const f = 1 / (n.x * normals[i]!.x + n.y * normals[i]!.y);
    return add(p, scale(n, sign * r * f));
  });
  const left = offset(1), right = offset(-1);
  const shapes: Shape[] = [];
  for (let i = 0; i < k - 1; i++) shapes.push({ kind: 'line', a: left[i]!, b: left[i + 1]! });
  const endAngle = Math.atan2(normals[k - 2]!.y, normals[k - 2]!.x);
  shapes.push({ kind: 'arc', c: path[k - 1]!, r, start: endAngle - Math.PI, end: endAngle });
  for (let i = k - 1; i > 0; i--) shapes.push({ kind: 'line', a: right[i]!, b: right[i - 1]! });
  const startAngle = Math.atan2(normals[0]!.y, normals[0]!.x);
  shapes.push({ kind: 'arc', c: path[0]!, r, start: startAngle, end: startAngle + Math.PI });
  return shapes;
}

/** Points along a shape, about every `step`, ends included. */
function samples(shape: Shape, step: number): Vec[] {
  if (shape.kind === 'line') {
    const n = Math.max(1, Math.ceil(dist(shape.a, shape.b) / step));
    return Array.from({ length: n + 1 }, (_, i) => add(shape.a, scale(sub(shape.b, shape.a), i / n)));
  }
  if (shape.kind === 'arc') {
    let span = shape.end - shape.start;
    while (span <= 0) span += 2 * Math.PI;
    const n = Math.max(2, Math.ceil((span * shape.r) / step));
    return Array.from({ length: n + 1 }, (_, i) => { const t = shape.start + (span * i) / n; return { x: shape.c.x + shape.r * Math.cos(t), y: shape.c.y + shape.r * Math.sin(t) }; });
  }
  if (shape.kind === 'circle') {
    const n = Math.max(8, Math.ceil((2 * Math.PI * shape.r) / step));
    return Array.from({ length: n }, (_, i) => ({ x: shape.c.x + shape.r * Math.cos((2 * Math.PI * i) / n), y: shape.c.y + shape.r * Math.sin((2 * Math.PI * i) / n) }));
  }
  return shape.pts;
}

/** The narrowest material between the slots, and between them and `others`:
 *  the web that would tear or warp first. */
export function narrowest(slots: Shape[][], others: Shape[], step = 0.1): number {
  let best = Infinity;
  const pts = slots.map((outline) => outline.flatMap((s) => samples(s, step)));
  const box = pts.map((ps) => ps.reduce((b, p) => ({ minX: Math.min(b.minX, p.x), minY: Math.min(b.minY, p.y), maxX: Math.max(b.maxX, p.x), maxY: Math.max(b.maxY, p.y) }), { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity }));
  const near = (i: number, s: Shape): boolean => {
    const b = box[i]!;
    const probe = s.kind === 'line' ? [s.a, s.b] : s.kind === 'poly' ? s.pts : null;
    if (!probe) return true;
    const reach = Math.min(best, 50);
    const lo = { x: Math.min(...probe.map((p) => p.x)), y: Math.min(...probe.map((p) => p.y)) };
    const hi = { x: Math.max(...probe.map((p) => p.x)), y: Math.max(...probe.map((p) => p.y)) };
    return !(lo.x > b.maxX + reach || hi.x < b.minX - reach || lo.y > b.maxY + reach || hi.y < b.minY - reach);
  };
  for (let i = 0; i < slots.length; i++) {
    for (let j = i + 1; j < slots.length; j++) {
      for (const s of slots[j]!) if (near(i, s)) for (const p of pts[i]!) best = Math.min(best, distanceTo(s, p));
    }
    for (const s of others) if (near(i, s)) for (const p of pts[i]!) best = Math.min(best, distanceTo(s, p));
  }
  return best;
}

export interface BendResult {
  sketch: Sketch;
  created: Id[];
  /** The narrowest web in the finished part. */
  narrowest: number;
  /** The hook angle used: flatter than asked when the hooks came too near other cuts. */
  hookAngle: number;
  slots: number;
  straight: number;
}

/** The outlines the bend would cut, with the hook angle flattened as far as
 *  needed (and allowed) to keep every web at least `web` wide. */
export function planBend(a: Vec, b: Vec, o: BendOptions, others: Shape[], flatten: boolean): { outlines: Shape[][]; layout: BendLayout; narrowest: number; hookAngle: number } | { error: string } {
  let angle = o.hookAngle;
  let best: { outlines: Shape[][]; layout: BendLayout; narrowest: number; hookAngle: number } | null = null;
  for (;;) {
    const layout = bendLayout(a, b, { ...o, hookAngle: angle });
    if ('error' in layout) return best ?? layout;
    const outlines = layout.paths.map((p) => slotOutline(p, o.slot));
    const n = narrowest(outlines, others);
    if (!best || n > best.narrowest + 1e-6) best = { outlines, layout, narrowest: n, hookAngle: angle };
    if (n >= o.web - 1e-6 || !flatten || angle <= 10) return best;
    angle = Math.max(10, angle - 2.5);
  }
}

/** Cuts the bend line from `line` into torsion slots. The line itself turns
 *  into construction geometry: it marks the bend but is not cut. */
export function bendRelief(source: Sketch, line: Id, o: BendOptions, flatten = true): BendResult | { error: string } {
  const e = source.entities.find((x) => x.id === line);
  if (!e || e.kind !== 'line') return { error: 'Click a straight line as the bend line.' };
  const pa = source.points.find((p) => p.id === e.a)!, pb = source.points.find((p) => p.id === e.b)!;
  const others = source.entities.filter((x) => x.id !== line && !x.construction).map((x) => shapeOf(source, x));
  const plan = planBend(pa, pb, o, others, flatten);
  if ('error' in plan) return plan;
  const s = clone(source);
  const bend = s.entities.find((x) => x.id === line)!;
  bend.construction = true;
  const created: Id[] = [];
  for (const outline of plan.outlines) created.push(...addOutline(s, outline));
  return { sketch: s, created, narrowest: plan.narrowest, hookAngle: plan.hookAngle, slots: plan.layout.paths.length, straight: plan.layout.straight };
}


/** Adds one closed outline to the sketch, neighbours sharing their end
 *  points. The outline is walked clockwise: its lines run the way they are
 *  walked, its arcs (kept counter-clockwise) are walked from end to start. */
function addOutline(s: Sketch, outline: Shape[]): Id[] {
  const corner = outline.map((shape) => {
    const first = shape.kind === 'line' ? shape.a : shape.kind === 'arc' ? polarOf(shape, shape.end) : null;
    if (!first) throw new Error('slot outlines hold lines and arcs');
    return addPoint(s, first.x, first.y);
  });
  return outline.map((shape, i) => {
    const from = corner[i]!, to = corner[(i + 1) % outline.length]!;
    if (shape.kind === 'line') return addEntity(s, { kind: 'line', a: from, b: to });
    if (shape.kind !== 'arc') throw new Error('slot outlines hold lines and arcs');
    const c = addPoint(s, shape.c.x, shape.c.y);
    return addEntity(s, { kind: 'arc', c, a: to, b: from });
  });
}

const polarOf = (shape: Extract<Shape, { kind: 'arc' }>, angle: number): Vec => ({ x: shape.c.x + shape.r * Math.cos(angle), y: shape.c.y + shape.r * Math.sin(angle) });
