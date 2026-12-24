import { describe, expect, it } from 'vitest';
import { available, status } from './recipe';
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
});
