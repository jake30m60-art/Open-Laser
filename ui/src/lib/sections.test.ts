import { describe, expect, it } from 'vitest';
import type { SectionsView } from '../api';
import { boundariesBeside, boundariesOf, atCross, crossAt, crossesTilt, crossPath, draggedBoundaries, movedBoundaries, otherSections, sameBoundaries, sectionStep, sectionsBox, tableFit, withBoundaries } from './sections';

const section = (from: number, to: number, marks: SectionsView['sections'][number]['marks'] = null) =>
  ({ from, to, cuts: 1, paths: [[[0, from], [100, to]]] as [number, number][][], marks });
const job = (more: Partial<SectionsView> = {}): SectionsView => ({
  max_length: 850, longest: 927, overlap: 1, edge: 20, mark_size: 10, own_boundaries: false, own_marks: false, mark: null,
  sections: [section(10, 800, [[-10, 820], [110, 820]]), section(800, 1600, [[-10, 1620], [110, 1620]]), section(1600, 2000)],
  active: 0, done: 0, started: false, found: [false, false], targets: null, aligned: false, distance_off: null, push: null,
  can_go_back: false, blocked: null, ...more,
});

describe('a drawing on the table', () => {
  const table: [number, number] = [1371, 950];
  it('is divided along Y only, turned first where that helps', () => {
    expect(tableFit([600, 900], table)).toBe('fits');
    expect(tableFit([600, 2400], table)).toBe('divide');
    expect(tableFit([2400, 600], table)).toBe('turn-divide');
    expect(tableFit([900, 1300], table)).toBe('turned');
    expect(tableFit([1500, 2400], table)).toBe('too-wide');
  });
});

describe('a job cut in sections', () => {
  it('asks for the crosses one after the other, then for the cut', () => {
    expect(sectionStep(null)).toBeNull();
    expect(sectionStep(job({ sections: [section(0, 700)] }))).toBeNull();
    expect(sectionStep(job())).toEqual({ kind: 'cut' });
    expect(sectionStep(job({ active: 1, done: 1 }))).toEqual({ kind: 'find', cross: 0 });
    expect(sectionStep(job({ active: 1, done: 1, found: [true, false] }))).toEqual({ kind: 'find', cross: 1 });
    expect(sectionStep(job({ active: 1, done: 1, found: [false, true] }))).toEqual({ kind: 'find', cross: 0 });
    expect(sectionStep(job({ active: 1, done: 1, found: [true, true], aligned: true }))).toEqual({ kind: 'cut' });
    expect(sectionStep(job({ active: 2, done: 3 }))).toEqual({ kind: 'finished' });
  });
  it('takes the cross the head is at', () => {
    const s = job({ active: 1, done: 1, targets: [[100, 400], [900, 402]] });
    expect(crossAt(s, [103, 390, 0])).toBe(0);
    expect(crossAt(s, [880, 420, 0])).toBe(1);
    expect(crossAt(job(), [880, 420, 0])).toBe(0);
    expect(atCross(s, [880, 420, 0])).toBe(true);
    expect(atCross(s, [500, 400, 0])).toBe(false);
    expect(atCross(job(), [100, 400, 0])).toBe(false);
  });
  it('measures the boundaries from the lower end and moves them in the drawing', () => {
    const { sections } = job();
    expect(boundariesOf(sections)).toEqual([790, 1590]);
    expect(movedBoundaries(sections, 927, [1], -90)).toEqual([800, 1510]);
    // Dragged, a boundary stops at whole millimetres from the lower end.
    expect(draggedBoundaries(sections, 927, [0], -20.4)).toEqual([780, 1600]);
    expect(sameBoundaries(sections, draggedBoundaries(sections, 927, [0], 0.4))).toBe(true);
    expect(sameBoundaries(sections, [780, 1600])).toBe(false);
  });
  it('moves a whole section by its two boundaries, one at an end by the one it has', () => {
    const { sections } = job();
    expect([0, 1, 2].map((i) => boundariesBeside(sections, i))).toEqual([[0], [0, 1], [1]]);
    expect(movedBoundaries(sections, 927, [0, 1], 100)).toEqual([900, 1700]);
  });
  it('lets the others give way and stops where the machine no longer reaches', () => {
    const { sections } = job();
    // The section behind may be 927 mm long: its far end is drawn along.
    expect(movedBoundaries(sections, 927, [0], -200)).toEqual([600, 1527]);
    // Neither shorter than a hand's width nor longer than the travel.
    expect(movedBoundaries(sections, 927, [1], 5000)).toEqual([937, 1864]);
    for (const [moved, by] of [[[0], 5000], [[0], -5000], [[1], 5000], [[1], -5000], [[0, 1], 5000], [[0, 1], -5000]] as [number[], number][]) {
      const ends = [10, ...movedBoundaries(sections, 927, moved, by), 2000];
      for (let i = 1; i < ends.length; i++) {
        expect(ends[i]! - ends[i - 1]!).toBeGreaterThanOrEqual(50 - 1e-9);
        expect(ends[i]! - ends[i - 1]!).toBeLessThanOrEqual(927 + 1e-9);
      }
    }
  });
  it('shows a boundary where it is dragged, its crosses along with it', () => {
    const shown = withBoundaries(job(), [700, 1600]).sections;
    expect(shown.map((s) => [s.from, s.to])).toEqual([[10, 700], [700, 1600], [1600, 2000]]);
    expect(shown[0]!.marks).toEqual([[-10, 720], [110, 720]]);
    expect(shown[1]!.marks).toEqual([[-10, 1620], [110, 1620]]);
    // Another division has come in between.
    expect(withBoundaries(job(), [700]).sections).toEqual(job().sections);
  });
  it('tells how far the found sheet is from lying straight', () => {
    expect(crossesTilt(job())).toBeNull();
    expect(crossesTilt(job({ aligned: true, targets: [[100, 300], [900, 302.5]] }))).toBe(2.5);
  });
  it('frames every section with its crosses', () => {
    expect(sectionsBox(job().sections)).toEqual({ minX: -10, maxX: 110, minY: 10, maxY: 2000 });
    expect(sectionsBox([])).toBeNull();
  });
  it('draws the sections cut apart from those to come, and never the one up now', () => {
    const { done, ahead } = otherSections(job({ active: 1, done: 1 }));
    expect(done).toBe('M0.00 10.00L100.00 800.00');
    expect(ahead).toBe('M0.00 1600.00L100.00 2000.00');
  });
  it('draws a cross about its middle', () => {
    expect(crossPath([5, 7], 10)).toBe('M0 7h10M5 2v10');
  });
});
