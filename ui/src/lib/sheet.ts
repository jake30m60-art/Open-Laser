// Where the job's rectangular sheet lies on the bed: at its own origin, set at
// the head or found by the edge search; without one it belongs to its parts,
// as nesting lays them, and moves with the job origin. The server checks the
// cut against the same place.
import type { DraftView } from '../api';

/** The sheet's outline in machine millimetres, or null without a rectangular sheet. `zero` is what the machine adds to a drawing coordinate. */
export function sheetOnBed(draft: DraftView | null | undefined, zero: readonly [number, number], turned = false): [number, number][] | null {
  const stock = draft?.nesting?.stock;
  if (stock?.kind !== 'rectangle') return null;
  const width = stock.bounds.max.x - stock.bounds.min.x;
  const height = stock.bounds.max.y - stock.bounds.min.y;
  const [x, y] = draft!.sheet_corner ?? [stock.bounds.min.x + zero[0], stock.bounds.min.y + zero[1]];
  const square: [number, number][] = [[x, y], [x + width, y], [x + width, y + height], [x, y + height]];
  // As it lies: a sheet measured at an angle turns about its corner, as the
  // machine paths do. Setup keeps it square.
  return turned ? square.map((p) => turnedWithSheet(draft, p)) : square;
}

/** A machine point turned with a sheet measured at an angle, about its
 *  corner; `sense` −1 turns it back. */
export function turnedWithSheet(draft: DraftView | null | undefined, [px, py]: readonly [number, number], sense: 1 | -1 = 1): [number, number] {
  const angle = sense * (draft?.sheet_angle_deg ?? 0), corner = draft?.sheet_corner;
  if (!angle || !corner) return [px, py];
  const [x, y] = corner;
  const [sin, cos] = [Math.sin(angle * Math.PI / 180), Math.cos(angle * Math.PI / 180)];
  return [x + cos * (px - x) - sin * (py - y), y + sin * (px - x) + cos * (py - y)];
}
