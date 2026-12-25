import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n/index';
import { choiceName, gasChoices, supplyOf } from './gas-names';

afterEach(() => setLocale('en'));
describe('nitrogen and compressed air on one valve', () => {
  it('offers the nitrogen valve once for each', () => {
    expect(gasChoices([1, 3, 5])).toEqual([
      { selector: 1, supply: null }, { selector: 3, supply: null },
      { selector: 5, supply: 'N2' }, { selector: 5, supply: 'Air' },
    ]);
    setLocale('de');
    expect(gasChoices([5]).map((o) => choiceName(o, [5]))).toEqual(['Stickstoff', 'Druckluft']);
  });
  it('reads the supply from the recipe, and a staged choice before it', () => {
    expect(supplyOf('Air', { CutGasType: '5' })).toBe('Air');
    expect(supplyOf('N2', { CutGasType: '5' })).toBe('N2');
    expect(supplyOf('Air', { CutGasType: '5', OpenLaserGas: 'N2' })).toBe('N2');
    expect(supplyOf('High N₂', { CutGasType: '5' })).toBeNull();
    expect(supplyOf('Air', { CutGasType: '3' })).toBeNull();
  });
});
