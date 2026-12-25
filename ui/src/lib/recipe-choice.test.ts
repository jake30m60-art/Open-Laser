import { expect, it } from 'vitest';
import type { RecipeView } from '../api';
import { andDetail, calibratedLabel, recipeDetail } from './recipe-choice';

const recipe = (id: string, over: { gas?: string; speed?: string; focus?: string; calibrated?: string; thickness?: number; updated?: number } = {}): RecipeView => ({
  id, name: 'Stainless Steel', laser: 'fiber', gas: over.gas ?? 'Air', thickness_mm: over.thickness ?? 1, updated: over.updated ?? 0,
  attributes: (over.calibrated ? { OpenLaserCalibrated: over.calibrated } : {}) as Record<string, string>,
  summary: {
    speed: over.speed ?? '300', peak: '80', duty: '80', frequency: '5000', gas: '5', pressure: '8', height: '0.5',
    setup: { nozzle_diameter_mm: '2', nozzle: 'single', focus_mm: over.focus ?? '-1', lens_mm: null }, pierce_stages: 0, smooth_pierce: false,
  },
} as unknown as RecipeView);

it('leaves a recipe its gas alone names as it is', () => {
  const all = [recipe('a'), recipe('b', { gas: 'N2' }), recipe('c', { thickness: 2, speed: '100' })];
  expect(all.map((r) => recipeDetail(r, all))).toEqual(['', '', '']);
});

it('names the calibrated copy next to its original', () => {
  const all = [recipe('a'), recipe('b', { calibrated: '2026-12-25', focus: '0' })];
  expect(recipeDetail(all[0]!, all)).toBe('');
  expect(recipeDetail(all[1]!, all)).toBe('calibrated 25.12.2026');
  expect(calibratedLabel(all[0]!)).toBeNull();
});

it('adds the values that differ, no more than it takes', () => {
  const all = [recipe('a'), recipe('b', { focus: '0' }), recipe('c', { speed: '250', focus: '0' })];
  const said = all.map((r) => recipeDetail(r, all));
  expect(new Set(said).size).toBe(3);
  expect(said[0]).toMatch(/Cut Speed .*Focus/);
  expect(said[2]).toMatch(/^Cut Speed [^·]*$/);
});

it('does not repeat what the list shows already', () => {
  const all = [recipe('a'), recipe('b', { speed: '250' }), recipe('c', { focus: '0' })];
  expect(all.map((r) => andDetail(r, all, ['speed']))).toEqual([' · Focus -1 mm', '', ' · Focus 0 mm']);
});

it('tells two calibrations of one day by the time', () => {
  const all = [recipe('a', { calibrated: '2026-12-25', updated: 1_798_185_600 }), recipe('b', { calibrated: '2026-12-25', updated: 1_798_189_200 })];
  const said = all.map((r) => recipeDetail(r, all));
  expect(said[0]).not.toBe(said[1]);
  expect(said[0]).toMatch(/^calibrated 25\.12\.2026 · \d\d\.\d\d\. \d\d:\d\d$/);
});
