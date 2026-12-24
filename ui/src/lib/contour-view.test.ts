import { describe, expect, it } from 'vitest';
import type { Features, Preview, PreviewContour } from '../api';
import { contourFacts, contourNumber, contourState } from './contour-view';
import { defaultJoints, defaultLeads } from './features';
import { setInner } from './selection-machining';

type XY = [number, number];
const ring = (r: number): XY[] => Array.from({ length: 129 }, (_, i) => [r * Math.cos((i * Math.PI) / 64), r * Math.sin((i * Math.PI) / 64)]);
const box = (w: number, h: number): XY[] => [[0, 0], [w, 0], [w, h], [0, h], [0, 0]];
const contour = (sources: number[], points: XY[], over: Partial<PreviewContour> = {}): PreviewContour => ({
  sources, layer: 'Cut', closed: true, depth: 1, inner: true, lead_target: { contour: sources[0]!, fraction: 0 }, matching_contour: null, problem: null,
  start: [0, 0], cooling: [], paths: [{ kind: 'lead_in', points: [[-50, 0], [0, 0]] }, { kind: 'cut', points }], ...over,
});
// A plate from two edges, a round hole, a letter inside that hole's disc,
// a slit and a mark.
const cuts = [
  contour([2], ring(4)), contour([3], box(2, 3), { depth: 2 }), contour([4], [[0, 0], [9, 0]], { closed: false, inner: false, depth: 0 }),
  contour([5], box(5, 5), { layer: 'Mark', inner: false, depth: 0 }), contour([1, 0], box(40, 20), { inner: false, depth: 0 }),
];
const preview = {
  contours: cuts,
  source_contours: [contour([0], [[0, 0], [40, 0], [40, 20]]), contour([1], [[40, 20], [0, 20], [0, 0]]), ...cuts.slice(0, 4)],
} as unknown as Preview;
const features = (): Features => ({
  leads: defaultLeads(), joints: defaultJoints(), cooling: null, kerf: { width: 0.1, side: 'auto' }, bridges: null, common: null,
  start: { position: 'automatic', direction: 'keep', spots: [] }, seam: 'seal', layers: [{ name: 'Mark', mode: 'mark', color: null, machining: null }],
} as unknown as Features);

describe('the contour menu', () => {
  it('knows size, length and side of what was tapped', () => {
    const hole = contourFacts(preview, features(), [2]);
    expect(hole.size!.diameter).toBeCloseTo(8, 1);
    expect(hole.length).toBeCloseTo(8 * Math.PI, 1);
    expect([hole.count, hole.sided, hole.inner, hole.chosen, hole.nested]).toEqual([1, true, true, false, false]);
    // The edges of one outline are one cut, as large as the plate.
    const plate = contourFacts(preview, features(), [0, 1]);
    expect(plate).toMatchObject({ count: 1, length: 120, inner: false, size: { width: 40, height: 20, diameter: null } });
    expect(contourNumber(plate.cuts[0]!)).toBe(1);
    expect(contourFacts(preview, features(), [3]).nested).toBe(true);
    // A mixed choice has no side, and lines and marks none to choose.
    expect(contourFacts(preview, features(), [0, 1, 2])).toMatchObject({ count: 2, sided: true, inner: null });
    expect(contourFacts(preview, features(), [4]).sided).toBe(false);
    expect(contourFacts(preview, features(), [5]).sided).toBe(false);
  });

  it('shows a side as soon as it is chosen, even where the job cannot be prepared', () => {
    const f = features();
    setInner(f, [2], false);
    expect(contourFacts(preview, f, [2])).toMatchObject({ inner: false, chosen: true });
    expect(contourFacts(preview, f, [2], false)).toMatchObject({ sided: true, inner: false });
    expect(contourFacts(preview, f, [3], false).sided).toBe(false);
  });

  it('says when leads or kerf are fixed to the other side', () => {
    const f = features();
    expect(contourFacts(preview, f, [2]).against).toBe(false);
    f.leads!.side = 'outside';
    expect([contourFacts(preview, f, [2]).against, contourFacts(preview, f, [0, 1]).against]).toEqual([true, false]);
    // The side chosen for the contour itself goes over that.
    setInner(f, [2], true);
    expect(contourFacts(preview, f, [2]).against).toBe(false);
  });

  it('still describes a contour that is not cut at the moment', () => {
    const limited = { ...preview, contours: [cuts[0]!] };
    expect(contourFacts(limited, features(), [0, 1])).toMatchObject({ cuts: [], count: 2, sided: false, length: 120 });
  });

  it('tells each setting as it applies to the contour', () => {
    const f = features();
    const state = (tool: Parameters<typeof contourState>[2], ...at: number[]) => contourState(f, at.map((i) => cuts[i]!), tool);
    expect(state('leads', 0)).toContain('2');
    expect(state('leadout', 0)).toContain('1');
    // No leads on the open slit, and joints on the outline only.
    expect([state('leads', 2), state('joints', 0)]).toEqual(['Off', 'Off']);
    expect(state('joints', 4)).not.toBe('Off');
    expect(state('leads', 0, 2)).toBe('Different');
    f.leads!.overrides = [{ location: { contour: 2, fraction: 0 }, entry: { shape: 'line', length: 7, radius: 1, angle: 45 }, exit: null }];
    expect([state('leads', 0), state('leads', 1)].map((s) => s.includes('7'))).toEqual([true, false]);
    f.start.spots = [{ contour: 2, fraction: 0.5 }];
    expect(state('start', 0)).not.toBe(state('start', 1));
  });
});
