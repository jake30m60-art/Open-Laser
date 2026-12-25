import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import catalog from '../i18n/de.json';
import { setLocale } from '../i18n/index';
import { cellValues, couponLayer, jobLabel, noteLabel, TESTS } from './coupon-labels';
import { layerLabel, newEngravingLayer } from './drawing-layers';

const german = catalog as Record<string, string>;
const rust = import.meta.glob('../../../crates/openlaser-server/src/cut_calibration.rs', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
const source = Object.values(rust)[0]!.split('#[cfg(test)]')[0]!;

beforeEach(() => setLocale('de'));
afterEach(() => setLocale('en'));

describe('calibration coupon names', () => {
  it('puts every word of a test cut into the operator’s language', () => {
    expect(couponLayer('A1: Height 0.5 mm · Focus -1 mm')).toBe('A1: Höhe 0.5 mm · Fokus -1 mm');
    expect(couponLayer('R1 S2 ×0.85: v 15 % · Duty 31 %')).toBe('R1 S2 ×0.85: v 15 % · Duty 31 %');
    expect(couponLayer('B3: Duty 90 % · Peak 100 %')).toBe('B3: Duty 90 % · Spitze 100 %');
    expect(couponLayer('A1: Preheat + recipe · Time ×1.4')).toBe('A1: Vorwärmen + Rezept · Zeit ×1.4');
    expect(couponLayer('D5: Lower, shorter · Time ×0.7')).toBe('D5: Tiefer, kürzer · Zeit ×0.7');
    expect(couponLayer('C4: Radius ×1 · 1 spiral')).toBe('C4: Radius ×1 · 1 Spirale');
    expect(couponLayer('C1: Radius ×1 · 4 spirals')).toBe('C1: Radius ×1 · 4 Spiralen');
    expect(couponLayer('C5: Radius ×1 · no cleaning')).toBe('C5: Radius ×1 · ohne Reinigung');
    expect(couponLayer('Coupon outline')).toBe('Außenkontur');
    expect(cellValues('A2: Height ×0.6 · Power ×1.2')).toEqual(['Höhe ×0.6', 'Leistung ×1.2']);
    expect(layerLabel('A2: Height ×0.6 · Power ×1.2')).toBe('A2: Höhe ×0.6 · Leistung ×1.2');
  });

  it('leaves the operator’s own layers, jobs and notes alone', () => {
    for (const name of ['0', 'A1', 'A1 Height', 'Gravur 2', 'Outline']) expect(couponLayer(name)).toBeNull();
    expect(layerLabel('Outline')).toBe('Outline');
    for (const name of ['Halter', 'Calibration plate', 'Ring test']) expect(jobLabel(name)).toBe(name);
    expect(noteLabel('Autor: Gweike')).toBe('Autor: Gweike');
  });

  it('names the job after its test and the copy after its recipe', () => {
    expect(jobLabel('Calibration Ring test')).toBe('Kalibrierung: Ringtest');
    expect(jobLabel('Halter · Sheet 02')).toBe('Halter · Blech 02');
    expect(jobLabel('Halter · Sheet metal')).toBe('Halter · Sheet metal');
    expect(noteLabel('Calibrated from: Edelstahl 3.xml')).toBe('Kalibriert aus: Edelstahl 3.xml');
    // Copies made before the note was English.
    setLocale('en');
    expect(noteLabel('Kalibriert aus: Edelstahl 3.xml')).toBe('Calibrated from: Edelstahl 3.xml');
    expect(couponLayer('A1: Height 0.5 mm · Focus -1 mm')).toBe('A1: Height 0.5 mm · Focus -1 mm');
  });

  it('names engraving layers in the operator’s language, whichever they were made in', () => {
    expect(newEngravingLayer([{ name: '0' }, { name: 'Gravur 1' }])).toBe('Gravur 2');
    expect(['Engraving', 'Engraving 2', 'Gravur 3'].map(layerLabel)).toEqual(['Gravur', 'Gravur 2', 'Gravur 3']);
    setLocale('en');
    expect(newEngravingLayer([{ name: '0' }])).toBe('Engraving 1');
    expect(['Engraving', 'Engraving 2', 'Gravur 3', 'Gravur'].map(layerLabel)).toEqual(['Engraving', 'Engraving 2', 'Engraving 3', 'Gravur']);
  });

  it('knows every test and every word the server writes, and none of them is German', () => {
    const tests = [...source.matchAll(/(?:\(coupon, |motion\)\?, |let name = if coupon\.strips \{ |\} else \{ )"([^"]+)"/g)].map((m) => m[1]!);
    expect([...new Set(tests)].sort()).toEqual([...TESTS].sort());
    const words = [...source.matchAll(/factor\("([^"]+)"/g), ...source.matchAll(/Self::\w+ => "([^"]+)"/g)].map((m) => m[1]!);
    expect(words.length).toBeGreaterThan(10);
    // The German screen says "Duty" as well.
    expect([...TESTS, ...words].filter((word) => word !== 'Duty' && german[word] === undefined)).toEqual([]);
    expect([...source.matchAll(/"[^"\n]*[äöüÄÖÜß][^"\n]*"/g)].map((m) => m[0])).toEqual([]);
  });
});
