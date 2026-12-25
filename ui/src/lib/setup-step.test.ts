import { describe, expect, it } from 'vitest';
import { setupStep } from './setup-step';

type Job = Parameters<typeof setupStep>[0];
const layer = (more: object) => ({ name: 'Cut', output: true, chosen: true, recipe: null, mode: 'cut', ...more });
const job = (more: object = {}): Job => ({ placed: [{}], recipe: {}, layers: [layer({})], error: null, ...more }) as unknown as Job;
const kind = (more: object, ready = true, reason: string | null = null) => setupStep(job(more), ready, reason)?.kind ?? null;

describe('the next step of a job being prepared', () => {
  it('goes from the part over the material to the machine', () => {
    expect(kind({ placed: [], recipe: null })).toBe('part');
    expect(kind({ recipe: null, error: 'choose a material first' })).toBe('material');
    expect(kind({})).toBe('ready');
  });
  it('names the layer without a recipe, unless its output is off', () => {
    const layers = [layer({}), layer({ name: 'BEND', chosen: false, mode: 'mark' })];
    expect(setupStep(job({ layers }), false, null)).toMatchObject({ kind: 'layer', layer: 'BEND' });
    expect(kind({ layers: [layers[0], { ...layers[1], output: false }] })).toBe('ready');
  });
  it('sends a job longer than the table to the tool that divides it', () => {
    expect(setupStep(job(), true, null, 'divide')?.kind).toBe('large');
    // Several sheets of a nest are saved first: each is then a job of its own.
    expect(setupStep(job({ sheets: { active: 0, pages: [{ job: null }, { job: null }] } }), true, null, 'divide')?.kind).toBe('save');
    expect(setupStep(job({ sheets: { active: 0, pages: [{ job: 'a' }, { job: 'b' }] } }), true, null, 'divide')?.kind).toBe('large');
    expect(setupStep(job(), true, null, 'turned')?.text).toMatch(/turn it by 90°/);
    expect(setupStep(job(), true, null, 'too-wide')?.text).toMatch(/cannot be divided/);
    expect(setupStep(job({ recipe: null }), true, null, 'divide')?.kind).toBe('material');
  });
  it('is not ready while the machine is set to the other laser', () => {
    expect(setupStep(job(), true, null, null, 'co2')?.text).toMatch(/CO₂/);
    expect(setupStep(job(), true, null, null, null)?.kind).toBe('ready');
  });
  it('says what is wrong, and nothing while the paths are worked out', () => {
    expect(kind({ error: 'contours 1 and 2 cross' })).toBe('problem');
    expect(kind({}, false, 'an operation is being prepared')).toBe('problem');
    expect(kind({ error: 'preparing geometry' })).toBeNull();
  });
});
