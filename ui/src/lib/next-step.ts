// The one thing to do next before cutting, in the order it is usually done:
// connect, home XY, home Z, calibrate Z, then the origin. Alarms are left to
// the bell. A job with a saved absolute origin already has one, so it skips
// that step; a floating one is where the head stands at every start, so the
// head is to be moved there. Null when the machine is ready.
import type { Document, LaserMode, Preview } from '../api';
import { frameOf } from './frame';
import { sectionStep, toPush } from './sections';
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
  // Before anything about Z: a CO2 job needs no calibration, the fiber laser would ask for one.
  const other = otherLaser(doc);
  if (other) return other === 'co2' ? 'Next: switch to the CO₂ laser' : 'Next: switch to the fiber laser';
  const head = doc.bindings?.head_enabled ?? false;
  if (head && !feedback.head.referenced) return 'Next: home Z';
  // Start refuses until Z is calibrated for this material at this W table
  // height. CO2 at a height set by hand is not calibrated.
  const measured = doc.files.capabilities.find((c) => c.laser === doc.bindings?.mode)?.height_control ?? true;
  if (head && measured && !doc.calibration.current) return doc.calibration.stale ? `Next: calibrate Z (${doc.calibration.stale})` : 'Next: calibrate Z';
  // A sheet that is pushed on is placed by its crosses.
  const sections = doc.draft?.sections, section = sectionStep(sections);
  if (section?.kind === 'finished') return 'Next: start a new sheet';
  if (section?.kind === 'find') {
    if (section.cross) return 'Next: find the other cross';
    return toPush(sections!) ? 'Next: push the sheet on and find both crosses' : 'Next: find both crosses';
  }
  // Resuming keeps the stopped run's origin, so only a new run needs one.
  const resuming = doc.can_resume || ['held', 'stopped', 'failed'].includes(doc.recovery?.state ?? '');
  if (doc.draft && !doc.draft.placement.captured && !resuming) return doc.draft.placement.mode === 'head' ? 'Next: move the head to where the cut begins' : 'Next: set origin';
  // A job that cannot be prepared says itself what is in the way.
  const broken = !!doc.draft?.error && doc.draft.error !== 'preparing geometry';
  if (doc.draft && !broken && !resuming && leavesTable(doc)) {
    return tooLarge(doc) ? 'Next: the job is larger than the table, divide it under Large format' : 'Next: move the origin, the cut leaves the travel';
  }
  return null;
}

/** The laser the open job is for, when the machine is set to the other one. */
export function otherLaser(doc: Document): LaserMode | null {
  const wanted = doc.draft?.recipe?.laser, mode = doc.bindings?.mode;
  return wanted && mode && wanted !== mode && doc.machine.connection.state === 'connected' ? wanted : null;
}

/** Whether the paths, leads included, reach past the travel from where the
 *  origin is. Start refuses that; the server's check is the exact one. */
function leavesTable(doc: Document): boolean {
  const { bed, zero } = frameOf(doc), reach = doc.draft?.preview ? reachOf(doc.draft.preview) : null;
  // A later section was checked where its crosses were found, turned as it lies.
  if (!bed || !reach || (doc.draft!.sections?.active ?? 0) > 0) return false;
  const slack = 0.05;
  return reach.minX + zero[0] < bed.minX - slack || reach.maxX + zero[0] > bed.maxX + slack
    || reach.minY + zero[1] < bed.minY - slack || reach.maxY + zero[1] > bed.maxY + slack;
}

/** No origin helps: the cut is longer or wider than the travel itself. */
function tooLarge(doc: Document): boolean {
  const { bed } = frameOf(doc), reach = reachOf(doc.draft!.preview!);
  return !!bed && !!reach && (reach.maxX - reach.minX > bed.maxX - bed.minX || reach.maxY - reach.minY > bed.maxY - bed.minY);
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
