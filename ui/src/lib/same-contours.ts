// The same contour on the other identical parts of the sheet, whether they
// came there by nesting, by pasting, by adding the part twice, or because
// the drawing itself holds the shape more than once.
import type { DraftPart, Placed, PreviewContour } from '../api';

type Placing = Pick<Placed, 'source' | 'copy'>;
type Matched = Pick<PreviewContour, 'sources' | 'matching_contour'>;

/** Which line of its part each placed contour is; identical parts share the
 *  numbers of their lines. */
function lines(placed: readonly Placing[], contours: readonly Matched[]): number[] {
  const first = new Map<number, readonly number[]>();
  const twin = new Map<number, number>();
  for (const { sources, matching_contour: line } of contours) {
    if (line === null) continue;
    const named = first.get(line);
    if (!named) { first.set(line, sources); continue; }
    // The pieces of an outline drawn in several come in the same order.
    if (named.length !== sources.length) continue;
    sources.forEach((source, k) => {
      const own = placed[source]?.source, same = placed[named[k]!]?.source;
      if (own !== undefined && same !== undefined && own !== same) twin.set(own, same);
    });
  }
  return placed.map((p) => twin.get(p.source) ?? p.source);
}

export interface Twins {
  /** The same contours on the other identical parts. */
  contours: number[];
  /** How many identical parts there are, with the one chosen. */
  parts: number;
}

/** Where else on the sheet the chosen contours are. */
export function twinsOf(placed: readonly Placing[], contours: readonly Matched[], chosen: readonly number[]): Twins {
  if (!chosen.length) return { contours: [], parts: 0 };
  const line = lines(placed, contours), taken = new Set(chosen);
  const count = new Map<number, number>();
  for (const c of chosen) if (line[c] !== undefined) count.set(line[c], 0);
  const others: number[] = [];
  line.forEach((l, i) => {
    const seen = count.get(l);
    if (seen === undefined) return;
    count.set(l, seen + 1);
    if (!taken.has(i)) others.push(i);
  });
  return { contours: others, parts: Math.max(0, ...count.values()) };
}

type Part = Pick<DraftPart, 'id' | 'first' | 'contours'>;

/** Each placed contour by its part in the library and its place in that. */
function names(placed: readonly Placing[], parts: readonly Part[]): string[] {
  const known = new Map<number, string>();
  return placed.map(({ source }) => {
    let name = known.get(source);
    if (name === undefined) {
      const part = parts.find((p) => source >= p.first && source < p.first + p.contours);
      name = part ? `${part.id}:${source - part.first}` : `${source}`;
      known.set(source, name);
    }
    return name;
  });
}

/** The contour's counterparts on the copies of its own part, where a place
 *  along it is the same place as well. */
export function copiesOf(placed: readonly Placing[], parts: readonly Part[], contour: number): number[] {
  const all = names(placed, parts), own = all[contour];
  return own === undefined ? [] : all.flatMap((name, i) => (name === own && i !== contour ? [i] : []));
}

/** Whether the sheet holds any part more than once. */
export const hasCopies = (placed: readonly Placing[], parts: readonly Part[]): boolean =>
  new Set(names(placed, parts)).size < placed.length;

/** Whether two drawings place the same contours in the same order, so a
 *  contour's number means the same in both. */
export const samePlaces = (a: readonly Placing[] | undefined, b: readonly Placing[] | undefined): boolean =>
  a === b || (!!a && !!b && a.length === b.length && a.every((p, i) => p.source === b[i]!.source && p.copy === b[i]!.copy));
