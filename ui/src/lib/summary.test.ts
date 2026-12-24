import { afterEach, describe, expect, it } from 'vitest';
import { SUMMARY_LABELS, nozzleText, pierceText, summaryItems, summaryLine, type SummarySource } from './summary';
import { field, gasName, isOn, stageCount, type Values } from './recipe';
import { units } from './units.svelte';
import type { LaserMode } from '../api';

afterEach(() => units.set('metric'));

const values = { CutSpeed: '25', CutPeakCurrent: '90', CutPower: '80', CutFreq: '5000', CutGasType: '5', CutAirPressure: '12', CutHeight: '0.8',
  OpenLaserNozzleDiameter: '1.5', OpenLaserNozzleType: 'double', OpenLaserManualFocus: '-2', OpenLaserLens: '150', ManuType: '3' };

/** The summary of a recipe's values, from the keys the server's
 *  `RecipeSummary` reads. */
function summaryOf(values: Values, laser: LaserMode): SummarySource {
  const get = (key: string): string | null => values[key] ?? null;
  const [duty, other] = laser === 'co2' ? ['CutDuty', 'CutPower'] : ['CutPower', 'CutDuty'];
  const gas = get('CutGasType');
  const kind = get('OpenLaserNozzleType');
  return {
    laser,
    gas: gas === null ? '' : gasName(gas),
    summary: {
      speed: get('CutSpeed'),
      peak: get('CutPeakCurrent'),
      duty: get(duty!) ?? get(other!),
      frequency: get('CutFreq'),
      gas,
      pressure: laser === 'co2' ? null : get('CutAirPressure'),
      height: get('CutHeight'),
      setup: {
        nozzle_diameter_mm: get('OpenLaserNozzleDiameter'),
        nozzle: kind === 'single' || kind === 'double' ? kind : null,
        focus_mm: get('OpenLaserManualFocus'),
        lens_mm: get('OpenLaserLens'),
      },
      pierce_stages: stageCount(values),
      smooth_pierce: isOn(values['EnableSmoothPierce']),
    },
  };
}

describe('the material summary', () => {
  it('lists every value in one order under one set of names', () => {
    const items = summaryItems(summaryOf(values, 'fiber'));
    expect(items.map((i) => [i.label, i.value])).toEqual([
      ['Cut Speed', '25 mm/s'], ['Peak Current', '90 %'], ['Cut Power', '80 %'], ['Cut Freq', '5000 Hz'], ['Gas', 'High N₂ · 12 bar'],
      ['Nozzle', '1.5 mm double'], ['Focus', '-2 mm'], ['Lens', '150 mm'], ['Cut Height', '0.8 mm'], ['Pierce', '2 stages'],
    ]);
  });

  it('never calls the duty cycle power', () => {
    expect(SUMMARY_LABELS.power).toBe('Peak Current');
    expect(SUMMARY_LABELS.duty).toBe('Cut Power');
    expect(field('CutPeakCurrent').label).toBe('Peak Current');
    expect(field('CutPower').label).toBe('Cut Power');
    expect(field('CutDuty').label).toBe('Cut Power');
    expect(field('DrillPower2').label).toBe('Drill Power');
    expect(field('DrillPeakCurrent2').label).toBe('Drill Peak Current');
    expect(field('CutHeight').label).toBe('Cut Height');
  });

  it('marks what the recipe does not say and leaves it off the line', () => {
    const source = summaryOf({ CutSpeed: '10', CutDuty: '40', CutGasType: '3', EnableSmoothPierce: '1' }, 'co2');
    const items = summaryItems(source);
    expect(items.find((i) => i.key === 'power')).toMatchObject({ value: '—', set: false });
    expect(items.find((i) => i.key === 'gas')).toMatchObject({ value: 'High Air', set: true });
    expect(summaryLine(source)).toBe('Cut Speed 10 mm/s · Cut Power 40 % · Gas High Air · Pierce Smooth');
  });

  it('shows lengths and pressures in the chosen units', () => {
    units.set('imperial');
    const line = summaryLine(summaryOf(values, 'fiber'), ['speed', 'gas', 'height']);
    expect(line).toBe('Cut Speed 59.055 in/min · Gas High N₂ · 174.05 psi · Cut Height 0.0315 in');
  });

  it('reads nozzle and piercing as one value each', () => {
    expect(nozzleText('2.0', 'single')).toBe('2 mm single');
    expect(nozzleText(null, 'double')).toBe('Double');
    expect(nozzleText(null, null)).toBeNull();
    expect(pierceText({ pierce_stages: 0, smooth_pierce: false })).toBe('None');
    expect(pierceText({ pierce_stages: 1, smooth_pierce: false })).toBe('1 stage');
  });
});
