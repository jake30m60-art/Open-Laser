import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n/index';
import { checkText } from './preflight';

afterEach(() => setLocale('en'));
describe('checklist texts', () => {
  const gas = { text: 'Gas supply is ready · High N₂', action: { kind: 'gas_test' as const, selector: 5, pressure: 8, duration_ms: 500 } };
  it('translates the gas check and its gas each on its own', () => {
    expect(checkText(gas)).toBe('Gas supply is ready · High N₂');
    setLocale('de');
    expect(checkText(gas)).toBe('Gasversorgung ist bereit · Stickstoff, Hochdruck');
  });
  it('names what must be connected to the nitrogen valve', () => {
    setLocale('de');
    expect(checkText({ ...gas, text: 'Gas supply is ready · Air' })).toBe('Gasversorgung ist bereit · Druckluft');
    expect(checkText({ ...gas, text: 'Gas supply is ready · N2' })).toBe('Gasversorgung ist bereit · Stickstoff');
  });
  it('keeps the words of the operator', () => {
    setLocale('de');
    expect(checkText({ ...gas, text: 'Flasche offen · High N₂' })).toBe('Flasche offen · Stickstoff, Hochdruck');
    expect(checkText({ text: 'Tisch frei', action: null })).toBe('Tisch frei');
  });
});
