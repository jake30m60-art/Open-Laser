import { describe, expect, it } from 'vitest';
import { BoundsIndex, boundsOfShapes, pickArea, pickLine, fillAreas, editableContours } from './viewer-geometry';
import { selectContour } from './picking';
import type { Preview, PreviewContour } from '../api';
const box = (id: number, lo: number, hi: number, layer = '0'): PreviewContour => ({ sources:[id], layer, closed:true, lead_target:null, matching_contour:null, problem:null, depth:0, inner:false, start:[lo,lo], cooling:[], paths:[{kind:'cut',points:[[lo,lo],[hi,lo],[hi,hi],[lo,hi],[lo,lo]]}] });
describe('engraving connected faces', () => {
  it('chooses the ring or the inner face independently, including a nested island', () => {
    const outer=box(0,0,10), hole=box(1,2,8), island=box(2,4,6); const shapes=new Map([[0,[outer,hole,island]]]);
    expect(pickArea(shapes,[1,1])?.contour.sources).toEqual([0]);
    expect(pickArea(shapes,[3,3])?.contour.sources).toEqual([1]);
    expect(pickArea(shapes,[5,5])?.contour.sources).toEqual([2]);
    expect(fillAreas([outer,hole,island],[0,1,2])).toEqual([{contour:0,holes:[1]},{contour:1,holes:[2]},{contour:2,holes:[]}]);
    expect(pickArea(shapes,[3,3], c=>c.sources[0]!==1)?.contour.sources).toEqual([0]);
  });
  it('takes a face whose outline is cut in pieces by joints, or left open at its seam', () => {
    const joined={...box(0,0,10),paths:[{kind:'lead_in',points:[[-1,-1],[0,0]]},{kind:'cut',points:[[0,0],[10,0],[10,4]]},{kind:'joint',points:[[10,4],[10,5]]},{kind:'cut',points:[[10,5],[10,10],[0,10],[0,0]]},{kind:'lead_out',points:[[0,0],[1,-1]]}]} as PreviewContour;
    const gap={...box(0,0,10),paths:[{kind:'cut',points:[[0,0],[10,0],[10,10],[0,10],[0,.3]]}]} as PreviewContour;
    const hole=box(1,3,7);
    for (const outer of [joined,gap]) {
      const shapes=new Map([[0,[outer,hole]]]);
      expect(pickArea(shapes,[1,5])?.contour.sources).toEqual([0]);
      expect(pickArea(shapes,[9,5])?.contour.sources).toEqual([0]);
      expect(pickArea(shapes,[5,5])?.contour.sources).toEqual([1]);
      expect(pickArea(shapes,[12,5])).toBeNull();
      expect(fillAreas([outer,hole],[0])).toEqual([{contour:0,holes:[1]}]);
      expect(pickLine(new Map([[0,[outer]]]),new BoundsIndex(boundsOfShapes(shapes)),[5,5],.1)?.contour.sources).toEqual([0]);
    }
  });
  it('discards computed hatch as picking geometry and keeps the inner contour', () => {
    const outer=box(0,0,10,'Engraving'), inner=box(1,2,8);
    const region={...outer,paths:[...outer.paths,...inner.paths]};
    const scan={...outer,closed:false,paths:[{kind:'cut',points:[[0,1],[10,1]]}]} as PreviewContour;
    expect(editableContours([scan,inner],[region]).map(c=>[c.sources,c.paths.length])).toEqual([[[1],1],[[0],1]]);
  });
  it('selects one contour and toggles the final member off without expanding its part', () => {
    expect(selectContour([1,2],[3],false)).toEqual([3]);
    expect(selectContour([3],[3],false)).toEqual([]);
    expect(selectContour([1],[2],true)).toEqual([1,2]);
    expect(selectContour([1,2],[1],true)).toEqual([2]);
    expect(selectContour([2],[2],true)).toEqual([]);
    // An outline drawn in pieces is taken and dropped as one.
    expect(selectContour([1],[4,5],false)).toEqual([4,5]);
    expect(selectContour([4,5],[4,5],false)).toEqual([]);
    expect(selectContour([1,4],[4,5],true)).toEqual([1,4,5]);
    expect(selectContour([1,4,5],[4,5],true)).toEqual([1]);
  });
});
