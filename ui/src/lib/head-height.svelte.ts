// How high the head stands above the sheet, for the circle that marks it on
// the drawing: small where it cuts, larger the higher it is.
import type { HeadView } from '../api';

/** A lift that shows at full size, and one too small to show, as on an
 *  uneven sheet, in mm. */
const HIGH = 25, FLAT = 1.5;
/** The head commands that hold it at the sheet: following it, and feeling for its edge. */
const FOLLOWING = [104, 117];
/** This near to its upper end it is up, wherever the sheet lies, in mm. */
const TOP = 5;
/** How long it has to keep its height to count as arrived, in ms. */
const SETTLED = 150;

/** The circle for a head `lift` mm above the sheet: 0 at cutting height, 1 well
 *  above it. A small lift already shows. */
export const sizeOf = (lift: number): number => Math.sqrt(Math.max(0, Math.min(1, (lift - FLAT) / (HIGH - FLAT))));

export class HeadHeight {
  /** How high the machine's head stands above the sheet, in mm. */
  lift = $state(0);
  /** Where the sheet lies on the head's scale, which grows downwards, once felt. */
  private sheet: number | null = null;
  private height = 0;
  private moved = -Infinity;

  /** Takes in the head as the machine reports it. */
  see(head: HeadView | null | undefined, now = performance.now()): void {
    if (!head?.referenced) { this.lift = 0; return; }
    if (Math.abs(head.height_mm - this.height) > 1) { this.height = head.height_mm; this.moved = now; }
    if (FOLLOWING.includes(head.command) && now - this.moved > SETTLED) this.sheet = head.height_mm;
    this.lift = this.sheet === null ? (head.height_mm < TOP ? HIGH : 0) : Math.max(0, this.sheet - head.height_mm);
  }
}

export const headHeight = new HeadHeight();
