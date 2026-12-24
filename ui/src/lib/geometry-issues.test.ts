import { expect, it } from 'vitest';
import { issueSources, excludedSources } from './geometry-issues';
import { channelBand } from './bridge-preview';
import { previewProgram } from './timeline';
import type { Preview } from '../api';
it('locates only reported placed contours and removes their raw outline from playback', () => {
  expect([...issueSources('contour 41: crosses itself')]).toEqual([41]);
  expect([...issueSources('contours 2 and 5 overlap')]).toEqual([2,5]);
  expect([...issueSources('bridge 2: endpoints cross')]).toEqual([]);
  const p={contours:[{sources:[41],paths:[{kind:'cut',points:[[0,0],[10,0]]}]},{sources:[3],paths:[{kind:'cut',points:[[0,0],[5,0]]}]}]} as Preview;
  expect(previewProgram(p,()=>1,issueSources('contour 41: crosses itself')).moves.map(m=>m.points)).toEqual([[[0,0],[5,0]]]);
});
it('shows a bridge at its actual drawing Y with the requested channel width', () => {
  expect(channelBand([0,-5],[10,-5],2)).toBe('M0.00 -4.00L10.00 -4.00L10.00 -6.00L0.00 -6.00Z');
  expect(channelBand([0,0],[0,0],2)).toBe('');
});

it('never plays a raw outline outside the explicitly selected output scope', () => {
  expect([...excludedSources(null,[3],[0,3,41])]).toEqual([0,41]);
  expect([...excludedSources('contour 41: crosses itself',null,[0,3,41])]).toEqual([41]);
});
