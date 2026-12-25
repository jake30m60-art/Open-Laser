import { describe, expect, it } from 'vitest';
import type { Document } from '../api';
import { nextStep } from './next-step';

type State = { program?: string; recovery?: string; resumable?: boolean; connected?: boolean; age?: number; homed?: boolean; head?: boolean;
  headHomed?: boolean; calibrated?: boolean; quality?: string | null; stale?: string | null; draft?: boolean; captured?: boolean;
  mode?: 'head' | 'fixed'; zero?: [number, number]; laser?: 'fiber' | 'co2'; recipe?: 'fiber' | 'co2' };

// Only the fields nextStep reads; the rest of the document is irrelevant here.
function doc(s: State = {}): Document {
  const connected = s.connected ?? true;
  return {
    machine: {
      connection: connected ? { state: 'connected' } : { state: 'disconnected' },
      feedback: connected ? { age_ms: s.age ?? 50, referenced: [s.homed ?? true, s.homed ?? true], head: { referenced: s.headHomed ?? true } } : null,
      session: { homed: s.homed ?? true },
      program: s.program ? { state: s.program } : null,
    },
    files: { capabilities: [{ laser: 'fiber', height_control: true }, { laser: 'co2', height_control: false }] },
    bindings: { mode: s.laser ?? 'fiber', head_enabled: s.head ?? true, extent: [[0, 100], [0, 100]] },
    can_resume: s.resumable ?? false,
    recovery: s.recovery ? { state: s.recovery } : null,
    calibration: { current: s.calibrated ?? true, quality: s.quality ?? null, stale: s.stale ?? null },
    draft: s.draft === false ? null : { recipe: s.recipe ? { laser: s.recipe } : null, zero: s.zero ?? [10, 10], preview: { bounds: { min: { x: 0, y: 0 }, max: { x: 50, y: 50 } },
      contours: [{ paths: [{ kind: 'lead_in', points: [[-2, -2], [0, 0]] }, { kind: 'cut', points: [[0, 0], [50, 50], [0, 0]] }] }] }, placement: { mode: s.mode ?? 'head', captured: s.captured ?? true, correction_pending: false, saved: false } },
  } as unknown as Document;
}

describe('nextStep', () => {
  it('asks for the other laser before anything about Z', () => {
    expect(nextStep(doc({ recipe: 'co2', calibrated: false }))).toBe('Next: switch to the CO₂ laser');
    expect(nextStep(doc({ recipe: 'fiber', laser: 'co2' }))).toBe('Next: switch to the fiber laser');
    expect(nextStep(doc({ recipe: 'co2', laser: 'co2', calibrated: false }))).toBeNull();
    expect(nextStep(doc({ recipe: 'co2', connected: false }))).toBe('Next: connect');
  });
  it('walks connect, home XY, home Z, calibrate Z, head to the origin, in order', () => {
    expect(nextStep(doc({ connected: false }))).toBe('Next: connect');
    expect(nextStep(doc({ age: 5000 }))).toBe('Waiting for the machine');
    expect(nextStep(doc({ homed: false, headHomed: false, calibrated: false, captured: false }))).toBe('Next: home XY');
    expect(nextStep(doc({ headHomed: false, calibrated: false, captured: false }))).toBe('Next: home Z');
    expect(nextStep(doc({ calibrated: false, captured: false }))).toBe('Next: calibrate Z');
    expect(nextStep(doc({ calibrated: false, quality: 'good', stale: 'material changed' }))).toBe('Next: calibrate Z (material changed)');
    expect(nextStep(doc({ calibrated: false, quality: 'good', stale: 'W table moved' }))).toBe('Next: calibrate Z (W table moved)');
    expect(nextStep(doc({ captured: false }))).toBe('Next: move the head to where the cut begins');
    expect(nextStep(doc())).toBeNull();
  });

  it('asks for no Z calibration where CO2 cuts at a height set by hand', () => {
    expect(nextStep(doc({ laser: 'co2', calibrated: false }))).toBeNull();
    expect(nextStep(doc({ laser: 'co2', calibrated: false, captured: false }))).toBe('Next: move the head to where the cut begins');
  });

  it('skips the origin when a loaded job carries an absolute one', () => {
    expect(nextStep(doc({ mode: 'fixed', captured: true }))).toBeNull();
    expect(nextStep(doc({ mode: 'fixed', captured: false }))).toBe('Next: set origin');
  });

  it('says when the cut, leads included, would leave the travel', () => {
    expect(nextStep(doc({ zero: [2, 2] }))).toBeNull();
    expect(nextStep(doc({ zero: [0, 10] }))).toBe('Next: move the origin, the cut leaves the travel');
    expect(nextStep(doc({ zero: [10, 60] }))).toBe('Next: move the origin, the cut leaves the travel');
    expect(nextStep(doc({ zero: [0, 0], captured: false }))).toBe('Next: move the head to where the cut begins');
    expect(nextStep(doc({ zero: [0, 0], program: 'running' }))).toBeNull();
  });

  it('sends a job larger than the table to Large format', () => {
    const large = doc({ zero: [0, 0] });
    large.draft!.preview!.contours[0]!.paths[1]!.points.push([50, 180]);
    expect(nextStep(large)).toBe('Next: the job is larger than the table, divide it under Large format');
    large.draft!.error = 'preparing geometry';
    expect(nextStep(large)).toBe('Next: the job is larger than the table, divide it under Large format');
    // Divided or not: this is what is in the way, and the Start gate says it.
    large.draft!.error = 'a part or machining path reaches the sheet edge margin';
    expect(nextStep(large)).toBeNull();
  });

  it('asks for the crosses of a sheet that was pushed on, not for its origin', () => {
    const sections = (more: object) => {
      const d = doc({ zero: [10, -400], captured: false });
      d.draft!.sections = { sections: [{}, {}], active: 1, done: 1, aligned: false, found: [false, false], push: 700, ...more } as never;
      return d;
    };
    expect(nextStep(sections({}))).toBe('Next: push the sheet on and find both crosses');
    // Pushed on already, and looked for once more.
    expect(nextStep(sections({ push: 0 }))).toBe('Next: find both crosses');
    expect(nextStep(sections({ found: [true, false] }))).toBe('Next: find the other cross');
    expect(nextStep(sections({ done: 2 }))).toBe('Next: start a new sheet');
    const found = sections({ aligned: true });
    found.draft!.placement = { ...found.draft!.placement, mode: 'fixed', captured: true };
    expect(nextStep(found)).toBeNull();
  });

  it('stays quiet while a program runs or is paused', () => {
    expect(nextStep(doc({ captured: false, program: 'running' }))).toBeNull();
    expect(nextStep(doc({ captured: false, program: 'held' }))).toBeNull();
    expect(nextStep(doc({ captured: false, program: 'completed' }))).toBe('Next: move the head to where the cut begins');
  });

  it('does not ask for an origin while a stopped run can resume', () => {
    expect(nextStep(doc({ captured: false, resumable: true }))).toBeNull();
    expect(nextStep(doc({ captured: false, recovery: 'stopped' }))).toBeNull();
    expect(nextStep(doc({ captured: false, recovery: 'completed' }))).toBe('Next: move the head to where the cut begins');
  });

  it('skips the head steps without a head controller, and the origin without a job', () => {
    expect(nextStep(doc({ head: false, headHomed: false, calibrated: false, captured: false }))).toBe('Next: move the head to where the cut begins');
    expect(nextStep(doc({ draft: false }))).toBeNull();
  });
});
