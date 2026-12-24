import { describe, expect, it } from 'vitest';
import type { PartView } from '../api';
import { listed, partChange, shownTags, SKETCH_TAG } from './library-parts';

const part = (over: Partial<PartView> = {}): PartView => ({
  id: 'p', name: 'Halter', folder: null, file_name: 'Halter.dxf', bounds: null, contours: 1, has_image: false, outline: [], layers: [],
  favourite: false, calibration: false, from_sketch: true, sketch_only: false, updated: 0, tags: [], notes: '', quantity: 1, ...over,
});

describe('parts of sketches', () => {
  it('leaves a part made only to cut a sketch, and test coupons, out of the lists', () => {
    expect(listed(part())).toBe(true);
    expect(listed(part({ sketch_only: true }))).toBe(false);
    expect(listed(part({ calibration: true }))).toBe(false);
  });

  it('marks and unmarks a part without touching its other tags', () => {
    expect(shownTags(['a'], false)).toEqual(['a', SKETCH_TAG]);
    expect(shownTags(['a', SKETCH_TAG], false)).toEqual(['a', SKETCH_TAG]);
    expect(shownTags(['a', SKETCH_TAG], true)).toEqual(['a']);
  });

  it('cuts a new sketch without a part in the list, and saves one on request', () => {
    expect(partChange('Halter', null, undefined, false)).toEqual({ name: 'Halter', folder: null, tags: [SKETCH_TAG] });
    expect(partChange('Halter', 'f', undefined, true)).toEqual({ name: 'Halter', folder: 'f', tags: [] });
  });

  it('gives the version that is cut what its part has, but leaves the part alone', () => {
    const saved = part({ name: 'Drehgriff', favourite: true, notes: 'innen', tags: ['x'], quantity: 4, folder: 'g' });
    // Cut only: a version of its own, out of the lists, never a favourite there.
    expect(partChange('Drehgriff', null, saved, false)).toEqual({ name: 'Drehgriff', folder: 'g', tags: ['x', SKETCH_TAG], favourite: false, notes: 'innen', quantity: 4 });
    // Saved over: it takes the place of the part, star and notes included.
    expect(partChange('Drehgriff', 'h', saved, true)).toEqual({ name: 'Drehgriff', folder: 'g', tags: ['x'], favourite: true, notes: 'innen', quantity: 4 });
  });

  it('treats an imported drawing the same: it changes only when saved over', () => {
    expect(partChange('Halter', null, part({ from_sketch: false, favourite: true }), false).tags).toEqual([SKETCH_TAG]);
  });
});
