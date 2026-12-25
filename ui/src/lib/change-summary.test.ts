import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n/index';
import { changeSummary } from './change-summary';

const recipe = { ManuType: '2', DrillHeight0: '6', DrillDelay0: '888', GradualTime0: '888', DrillPower0: '88', DrillHeight1: '15', DrillDelay1: '300', DrillPower1: '45' };

describe('what a judged pierce test changes', () => {
  beforeAll(() => setLocale('de'));
  afterAll(() => setLocale('en'));

  it('names the stages that run, not the file fields', () => {
    expect(changeSummary(recipe, { DrillDelay0: '710', GradualTime0: '710', DrillHeight0: '4.2', BeforeLaserOffDelay0: '444' }))
      .toEqual(['Stufe 1: 4.2 mm hoch · 710 ms · Duty Cycle 88 %']);
  });
  it('lists an added stage first, as it runs first', () => {
    expect(changeSummary(recipe, { ManuType: '3', DrillHeight1: '11', DrillDelay1: '888', DrillPower1: '30' }))
      .toEqual(['Stufe 1: 11 mm hoch · 888 ms · Duty Cycle 30 %', 'Stufe 2: 6 mm hoch · 888 ms · Duty Cycle 88 %']);
  });
  it('gives the values of a cleaning test', () => {
    expect(changeSummary(recipe, { CleanResidue_Enable: '1', CleanResidue_WorkH: '5', CleanResidue_Power: '40' }))
      .toEqual(['Arbeitshöhe 5 mm · Duty Cycle 40 %']);
    expect(changeSummary(recipe, { CleanResidue_Enable: '0' })).toEqual(['Ohne Reinigung']);
  });
});
