// The program in machine time, for the simulation: where the head is at any
// moment, how high it stands above the sheet, and what has been cut by then.
import type { Move, PassView, Preview } from '../api';

type Point = [number, number];
/** What a timeline needs to know of a pass. */
type Pass = Pick<PassView, 'lift_mm' | 'lift_seconds'>;

/** A stretch of time in which the head does one thing. */
interface Stretch {
  /** When it begins and how long it lasts, in seconds. */
  at: number;
  seconds: number;
  /** The move it runs, or the one it stands before. */
  move: number;
  runs: boolean;
  /** The head's height above the sheet at its beginning and its end, in mm,
   *  and how much higher it jumps in between. */
  from: number;
  to: number;
  jump: number;
  /** The pass it belongs to, whether that one is being cut already, and how
   *  much of it is by then, in mm. */
  pass: number;
  cutting: boolean;
  cut: number;
}

export interface Timeline {
  moves: readonly Move[];
  stretches: readonly Stretch[];
  /** When each pass begins to cut, in seconds. */
  starts: readonly number[];
  seconds: number;
  passes: number;
}

/** What the simulation shows at one moment. */
export interface Moment {
  point: Point;
  /** How high the head stands above the sheet, in mm. */
  height: number;
  /** Passes finished. */
  done: number;
  /** The pass on the way to or worked on, or null once all are finished. */
  pass: number | null;
  /** Whether the head is still on the way there. */
  approaching: boolean;
  /** How much of that pass is cut, in mm. */
  cut: number;
}

/** The head's height before the first pass, where it comes down from its
 *  upper end, in mm. */
const TOP = 25;
/** The share of a lift that goes up; the rest comes down and settles. */
const UP = 0.3;
/** What a head that lifts while it travels needs to come up or down, in seconds. */
const JUMP = 0.15;

/** Whether the laser is at work along a move, the ends of micro-joints and
 *  the like included. */
export const works = (move: Move): boolean => move.kind !== 'travel' && move.kind !== 'cleaning';

/** Lays out what the machine does one after the other. `seconds` is the whole
 *  duration where that is known. */
export function timelineOf(moves: readonly Move[], plan: readonly Pass[], seconds = 0): Timeline {
  const stretches: Stretch[] = [];
  const starts: number[] = [];
  const whole = plan[0]?.lift_seconds ?? 0;
  let at = 0, height = whole > 0 ? TOP : 0, pass = 0, cutting = false, cut = 0;
  const add = (move: number, duration: number, to = height, runs = false, jump = 0): void => {
    if (duration > 0 || runs) stretches.push({ at, seconds: Math.max(0, duration), move, runs, from: height, to, jump, pass, cutting, cut });
    at += Math.max(0, duration);
    height = to;
  };
  const begin = (next: number): void => { if (next !== pass) { pass = next; cutting = false; cut = 0; } };
  const lower = (move: number): void => { if (height > 0) add(move, (plan[pass]?.lift_seconds ?? 0) * (1 - UP), 0); };

  moves.forEach((move, i) => {
    const next = move.pass ?? pass;
    // A pass without a move of its own, such as a point, is worked before the way to the next.
    if (next !== pass) lower(i);
    if (move.kind === 'travel') {
      add(i, move.wait_seconds);
      begin(next);
      const { lift_mm = 0, lift_seconds = 0 } = plan[pass] ?? {};
      if (lift_mm > 0 && lift_seconds > 0 && height < lift_mm) add(i, lift_seconds * UP, lift_mm);
      add(i, move.seconds, height, true, lift_seconds > 0 ? 0 : lift_mm);
      return;
    }
    begin(next);
    lower(i);
    add(i, move.wait_seconds);
    if (works(move) && !cutting) { cutting = true; starts[pass] = at; }
    add(i, move.seconds, 0, true);
    if (works(move)) cut += lengthOf(move);
  });
  // Up again after the last pass, and what else the end takes.
  if (whole > 0 && moves.length) add(moves.length, whole * UP, TOP);
  if (moves.length) add(moves.length, seconds - at);
  return { moves, stretches, starts: starts.filter((s) => s !== undefined), seconds: at, passes: plan.length };
}

/** Each move's length from its start to every point of it. */
const lengths = new WeakMap<Move, Float64Array>();
export function along(move: Move): Float64Array {
  let known = lengths.get(move);
  if (!known) {
    known = new Float64Array(move.points.length);
    for (let i = 1; i < move.points.length; i++) {
      const a = move.points[i - 1]!, b = move.points[i]!;
      known[i] = known[i - 1]! + Math.hypot(b[0] - a[0], b[1] - a[1]);
    }
    lengths.set(move, known);
  }
  return known;
}
const lengthOf = (move: Move): number => along(move)[move.points.length - 1] ?? 0;

/** The last index whose value is not beyond `value`, in an ascending list. */
function last(count: number, value: number, at: (index: number) => number): number {
  let low = 0, high = count - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (at(middle) <= value) low = middle; else high = middle - 1;
  }
  return low;
}

/** Where a move is after `distance` mm of it. */
function placeOn(move: Move, distance: number): Point {
  const walked = along(move), points = move.points as Point[];
  const i = last(points.length, distance, (index) => walked[index]!);
  const a = points[i]!, b = points[i + 1];
  if (!b) return a;
  const share = (distance - walked[i]!) / (walked[i + 1]! - walked[i]!);
  return [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share];
}

const ease = (t: number): number => t * t * (3 - 2 * t);

/** Where everything stands `time` seconds into the program. */
export function momentAt(timeline: Timeline, time: number): Moment | null {
  const { moves, stretches, passes } = timeline;
  if (!stretches.length) return null;
  const s = stretches[last(stretches.length, time, (i) => stretches[i]!.at)]!;
  const share = s.seconds > 0 ? Math.max(0, Math.min(1, (time - s.at) / s.seconds)) : 1;
  const move = moves[s.move];
  const run = move && s.runs ? share * lengthOf(move) : 0;
  const point = move ? placeOn(move, run) : moves.at(-1)!.points.at(-1) as Point;
  const edge = Math.min(0.5, JUMP / Math.max(s.seconds, 1e-3));
  const height = s.from + (s.to - s.from) * ease(share) + s.jump * ease(Math.min(1, Math.min(share, 1 - share) / edge));
  const finished = !move || time >= timeline.seconds;
  return {
    point, height,
    done: finished ? passes : s.pass,
    pass: finished ? null : s.pass,
    approaching: !s.cutting,
    cut: s.cut + (move && works(move) ? run : 0),
  };
}

/** When the head cuts nearest to `point`, or null where nothing is cut within
 *  `reach` mm of it. */
export function timeNear(timeline: Timeline, point: Point, reach: number): number | null {
  let nearest = reach, time: number | null = null;
  for (const s of timeline.stretches) {
    const move = timeline.moves[s.move];
    if (!s.runs || !move || !works(move)) continue;
    const walked = along(move), whole = lengthOf(move);
    for (let i = 1; i < move.points.length; i++) {
      const a = move.points[i - 1]!, b = move.points[i]!, span = walked[i]! - walked[i - 1]!;
      if (!span) continue;
      const dx = b[0] - a[0], dy = b[1] - a[1];
      const t = Math.max(0, Math.min(1, ((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / (span * span)));
      const distance = Math.hypot(point[0] - a[0] - t * dx, point[1] - a[1] - t * dy);
      if (distance < nearest) { nearest = distance; time = s.at + s.seconds * (walked[i - 1]! + t * span) / whole; }
    }
  }
  return time;
}

/** How fast and how high the head moves between contours in a job that does
 *  not compile yet, in mm/s, mm and seconds. */
const TRAVEL = 300, LIFT = 10, LIFT_SECONDS = 0.65;

/** What the preview knows of the way the head will go, for a job the machine
 *  cannot run yet: every contour that is worked, at its layer's speed. */
export function previewProgram(preview: Preview | null, speed: (layer: string) => number, excluded: ReadonlySet<number> = new Set()): { moves: Move[]; plan: Pass[] } {
  const moves: Move[] = [], plan: Pass[] = [];
  const add = (kind: Move['kind'], points: Point[], mmPerSecond: number): void => {
    const move: Move = { kind, pass: plan.length - 1, wait_seconds: 0, seconds: 0, points };
    move.seconds = lengthOf(move) / Math.max(0.1, mmPerSecond);
    moves.push(move);
  };
  for (const contour of preview?.contours ?? []) {
    const paths = contour.paths.filter((path) => path.points.length > 1);
    if (!paths.length || contour.sources.some((source) => excluded.has(source))) continue;
    const from = moves.at(-1)?.points.at(-1) as Point | undefined, to = paths[0]!.points[0] as Point;
    const apart = !!from && Math.hypot(to[0] - from[0], to[1] - from[1]) > 1e-6;
    plan.push(apart ? { lift_mm: LIFT, lift_seconds: LIFT_SECONDS } : { lift_mm: 0, lift_seconds: 0 });
    if (apart) add('travel', [from, to], TRAVEL);
    for (const path of paths) add(path.kind, path.points as Point[], path.kind === 'travel' ? TRAVEL : speed(contour.layer));
  }
  return { moves, plan };
}
