import { describe, expect, it } from 'vitest';
import { available, curvePoints, energyCurve, energyFloor, status } from './recipe';
import type { CapabilitiesView } from '../api';

describe('CO2 assist gas', () => {
  it('chooses among the same valves as fiber', () => {
    const a = available(undefined, 'co2');
    expect(a.gas).toBe(true);
    expect(a.gases).toEqual([0, 1, 2, 3, 4, 5]);
    expect(a.fixedGas).toBeNull();
    expect(status('CutGasType', { CutGasType: '5' }, a)).toBe('active');
  });

  it('offers the wired valves of the machine', () => {
    const caps = [{ laser: 'co2', gases: [{ selector: 3, valve: true, pressure: false }, { selector: 5, valve: true, pressure: false }, { selector: 0, valve: false, pressure: false }] }] as CapabilitiesView[];
    const a = available(caps, 'co2');
    expect(a.gas).toBe(true);
    expect(a.gases).toEqual([3, 5]);
    expect(a.pressure(5)).toBe(false);
  });

  it('is asked for only where the recipe names a valve the machine lacks', () => {
    const a = { ...available(undefined, 'co2'), gases: [3] };
    expect(status('CutGasType', { CutGasType: '5' }, a)).toBe('unresolved');
    expect(status('RecentFile', { RecentFile: '' }, a)).toBe('unavailable');
  });
});

describe('constant energy per millimetre', () => {
  it('falls in proportion to the speed above its minimum duty', () => {
    expect(energyCurve(25)).toBe('0,25,25,25,100,100');
    expect(curvePoints(energyCurve(25))).toEqual([[0, 25], [25, 25], [100, 100]]);
    expect(energyCurve(0)).toBe('0,0,100,100');
    expect(energyCurve(100)).toBe('0,100,100,100');
    expect(energyCurve(-5)).toBe('0,0,100,100');
    expect(energyCurve(22.6)).toBe('0,23,23,23,100,100');
  });

  it('recognises its own curves only', () => {
    expect(energyFloor('0,30,30,30,100,100')).toBe(30);
    expect(energyFloor('0, 0, 100, 100')).toBe(0);
    expect(energyFloor('0,25,14,38,37,69,59,92,76,100,100,100')).toBeNull();
  });
});
