import { describe, expect, it } from 'vitest';
import type { Features, Leads } from '../api';
import { clearContours, clearSelection, freeSides, hasOwnAnything, offEverywhere, onAnywhere, selectionOf, selectionView, setInner, setSelection } from './selection-machining';
import { defaultJoints, defaultLeads, toggled } from './features';

const leads = (side: Leads['side']): Leads => ({ entry: { shape: 'line', length: 2, radius: 1, angle: 45 }, exit: null, side, closed_only: true, clearance: null, overrides: [] });
const base = (): Features => ({
  leads: leads('auto'), joints: null, cooling: null, kerf: null, bridges: null, common: null,
  start: { position: 'automatic', direction: 'keep', spots: [{ contour: 4, fraction: 0.5 }] }, seam: 'seal',
  order: { strategy: 'as_drawn', inner_first: true, circles_first: false, spread_heat: false }, skip_layers: [],
} as unknown as Features);

describe('machining for a selection of contours', () => {
  it('changes the selected contours only and keeps the job and picked places', () => {
    const f = base();
    const view = structuredClone(selectionView(f, 1, null));
    view.leads!.side = 'inside';
    setSelection(f, [1, 2], 'leads', view);
    expect(f.leads!.side).toBe('auto');
    expect(selectionView(f, 1, null).leads!.side).toBe('inside');
    expect(selectionView(f, 2, null).leads!.side).toBe('inside');
    expect(selectionView(f, 3, null).leads!.side).toBe('auto');
    expect(selectionView(f, 1, null).start.spots).toEqual(f.start.spots);
  });

  it('adds a second setting to the same selection and splits a changed one', () => {
    const f = base();
    let view = structuredClone(selectionView(f, 1, null));
    view.leads = null;
    setSelection(f, [1, 2], 'leads', view);
    view = structuredClone(selectionView(f, 1, null));
    view.kerf = { width: 0.2, side: 'auto' };
    setSelection(f, [1, 2], 'kerf', view);
    expect(f.contour_machining).toHaveLength(1);
    expect(f.contour_machining![0]!.own.sort()).toEqual(['kerf', 'leads']);
    view = structuredClone(selectionView(f, 2, null));
    view.kerf = { width: 0.4, side: 'auto' };
    setSelection(f, [2], 'kerf', view);
    expect(f.contour_machining!.map((m) => m.contours)).toEqual([[1], [2]]);
    expect(selectionView(f, 2, null).leads).toBeNull();
    expect(selectionView(f, 2, null).kerf!.width).toBe(0.4);
    expect(selectionView(f, 1, null).kerf!.width).toBe(0.2);
  });

  it('gives a part back to the job without losing the others', () => {
    const f = base();
    let view = structuredClone(selectionView(f, 1, null));
    view.leads = null;
    setSelection(f, [1], 'leads', view);
    view = structuredClone(selectionView(f, 1, null));
    view.kerf = { width: 0.2, side: 'auto' };
    setSelection(f, [1], 'kerf', view);
    clearSelection(f, [1], 'leads');
    expect(selectionView(f, 1, null).leads!.side).toBe('auto');
    expect(selectionView(f, 1, null).kerf!.width).toBe(0.2);
    clearSelection(f, [1], 'kerf');
    expect(f.contour_machining).toEqual([]);
  });

  it('turns contours round and keeps that through their other settings', () => {
    const f = base();
    const side = (c: number) => selectionOf(f, c)?.inner ?? null;
    const kerf = (c: number, width: number, contours: number[]) => {
      const view = structuredClone(selectionView(f, c, null));
      view.kerf = { width, side: 'auto' };
      setSelection(f, contours, 'kerf', view);
    };
    setInner(f, [1, 2, 3], false);
    setInner(f, [3], true);
    expect([1, 2, 3, 4].map(side)).toEqual([false, false, true, null]);
    // A setting for contours on different sides leaves each on its own.
    kerf(1, 0.2, [2, 3, 4]);
    expect([1, 2, 3, 4].map(side)).toEqual([false, false, true, null]);
    expect([1, 2, 3, 4].map((c) => selectionView(f, c, null).kerf?.width ?? null)).toEqual([null, 0.2, 0.2, 0.2]);
    // Either goes without taking the other along.
    clearSelection(f, [2], 'kerf');
    expect(side(2)).toBe(false);
    offEverywhere(f, 'kerf');
    expect([1, 2, 3, 4].map(side)).toEqual([false, false, true, null]);
    kerf(1, 0.3, [3]);
    setInner(f, [1, 2, 3], null);
    expect([1, 2, 3].map(side)).toEqual([null, null, null]);
    expect(f.contour_machining!.map((m) => m.contours)).toEqual([[3]]);
    expect('inner' in f.contour_machining![0]!).toBe(false);
  });

  it('gives contours nothing of their own back, and leaves the others theirs', () => {
    const f = base();
    const spots = () => [{ contour: 3, fraction: 0.2 }, { contour: 4, fraction: 0.4 }];
    f.start.spots = spots();
    f.joints = { ...defaultJoints(), placement: { manual: spots() } };
    f.leads = { ...defaultLeads(), overrides: spots().map((location) => ({ location, entry: defaultLeads().entry, exit: null })) };
    setInner(f, [3, 4], true);
    expect(hasOwnAnything(f, [1, 2])).toBe(false);
    expect(hasOwnAnything(f, [2, 3])).toBe(true);
    clearContours(f, [3]);
    expect(hasOwnAnything(f, [3])).toBe(false);
    expect(f.contour_machining!.map((m) => m.contours)).toEqual([[4]]);
    expect(f.start.spots).toEqual([{ contour: 4, fraction: 0.4 }]);
    expect(f.joints.placement).toEqual({ manual: [{ contour: 4, fraction: 0.4 }] });
    expect(f.leads.overrides.map((o) => o.location.contour)).toEqual([4]);
  });

  it('frees a side set for the job, a layer or the contour, where it is set', () => {
    const f = base();
    const own = (side: 'inside' | 'outside') => ({ leads: { ...defaultLeads(), side }, joints: null, cooling: null, kerf: { width: 0.1, side }, start: f.start, seam: f.seam });
    f.leads = { ...defaultLeads(), side: 'outside' };
    f.kerf = { width: 0.1, side: 'outside' };
    f.layers = [{ name: 'Text', mode: 'cut', color: null, machining: own('inside') }];
    f.contour_machining = [{ contours: [2], own: ['leads'], machining: own('outside') }];
    const layerOf = (c: number) => (c === 1 ? 'Text' : 'Cut');
    freeSides(f, [1], layerOf);
    expect([f.leads.side, f.layers[0]!.machining!.leads!.side, f.layers[0]!.machining!.kerf!.side]).toEqual(['outside', 'auto', 'auto']);
    // Contour 2 has leads of its own and takes the job's kerf.
    freeSides(f, [2], layerOf);
    expect([f.leads.side, f.kerf.side, f.contour_machining[0]!.machining.leads!.side]).toEqual(['outside', 'auto', 'auto']);
    freeSides(f, [5], layerOf);
    expect(f.leads.side).toBe('auto');
  });

  it('switching off for the job switches off layers and selections too', () => {
    const f = base();
    f.leads = null;
    f.layers = [{ name: 'A', mode: 'cut', color: null, machining: { leads: leads('auto'), joints: null, cooling: null, kerf: null, start: { position: 'keep', direction: 'keep', spots: [] }, seam: 'seal' } }];
    expect(onAnywhere(f, 'leads')).toBe(true);
    const off = toggled(f, 'leads', [], true);
    expect(off.leads).toBeNull();
    expect(off.layers![0]!.machining!.leads).toBeNull();
    expect(onAnywhere(off, 'leads')).toBe(false);
    const on = toggled(off, 'leads', [], true);
    expect(on.leads).not.toBeNull();
    const g = base();
    const view = structuredClone(selectionView(g, 1, null));
    setSelection(g, [1], 'leads', view);
    offEverywhere(g, 'leads');
    expect(g.contour_machining).toEqual([]);
  });
});
