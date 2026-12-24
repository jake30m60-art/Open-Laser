// The one thing to do next before cutting, in the order it is usually done:
// connect, home XY, home Z, calibrate Z, then set the origin. Alarms are left
// to the bell. A job with a saved absolute origin already has one, so it
// skips that step; an each-run origin is set again for every run. Null when
// the machine is ready.
import type { Document, Preview } from '../api';
import { frameOf } from './frame';
import type { Box } from './svg';

/** Feedback older than this is not trusted for readiness (twenty 50 ms polls). */
const FRESH_FEEDBACK_MS = 1000;

export function nextStep(doc: Document): string | null {
  const machine = doc.machine;
  if (machine.connection.state !== 'connected') return 'Next: connect';
  // While a program runs or is paused, the run's own messages say what is happening.
  if (['running', 'finishing', 'held'].includes(machine.program?.state ?? '')) return null;
  const feedback = machine.feedback;
  if (!feedback || feedback.age_ms > FRESH_FEEDBACK_MS) return 'Waiting for the machine';
  if (!machine.session.homed || !feedback.referenced.every(Boolean)) return 'Next: home XY';
  const head = doc.bindings?.head_enabled ?? false;
  if (head && !feedback.head.referenced) return 'Next: home Z';
  // Start refuses until Z is calibrated for this material at this W table height.
  if (head && !doc.calibration.current) return doc.calibration.stale ? `Next: calibrate Z (${doc.calibration.stale})` : 'Next: calibrate Z';
  // Resuming keeps the stopped run's origin, so only a new run needs one.
  const resuming = doc.can_resume || ['held', 'stopped', 'failed'].includes(doc.recovery?.state ?? '');
  if (doc.draft && !doc.draft.placement.captured && !resuming) return 'Next: set origin';
  if (doc.draft && !resuming && leavesTable(doc)) return 'Next: move the origin, the cut leaves the travel';
  return null;
}

/** Whether the paths, leads included, reach past the travel from where the
 *  origin is. Start refuses that; the server's check is the exact one. */
function leavesTable(doc: Document): boolean {
  const { bed, zero } = frameOf(doc), reach = doc.draft?.preview ? reachOf(doc.draft.preview) : null;
  if (!bed || !reach) return false;
  const slack = 0.05;
  return reach.minX + zero[0] < bed.minX - slack || reach.maxX + zero[0] > bed.maxX + slack
    || reach.minY + zero[1] < bed.minY - slack || reach.maxY + zero[1] > bed.maxY + slack;
}

// The document comes many times a second, the preview only when it changes.
const reaches = new WeakMap<Preview, Box | null>();
/** The preview's own bounds are those of the parts, without their leads. */
function reachOf(preview: Preview): Box | null {
  let box = reaches.get(preview);
  if (box !== undefined) return box;
  box = null;
  for (const contour of preview.contours) for (const path of contour.paths) for (const [x, y] of path.points) {
    box = box
      ? { minX: Math.min(box.minX, x!), maxX: Math.max(box.maxX, x!), minY: Math.min(box.minY, y!), maxY: Math.max(box.maxY, y!) }
      : { minX: x!, maxX: x!, minY: y!, maxY: y! };
  }
  reaches.set(preview, box);
  return box;
}
