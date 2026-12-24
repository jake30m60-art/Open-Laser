import { afterEach, expect, it } from 'vitest';
import type { RecipeView } from '../api';
import { setLocale } from '../i18n/index';
import { materialLabel, recentRecipes } from './materials';

afterEach(() => setLocale('en'));

it('translates a material and keeps the note behind it', () => {
  setLocale('de');
  expect(materialLabel('Stainless Steel')).toBe('Edelstahl');
  expect(materialLabel('Stainless Steel (Gweike)')).toBe('Edelstahl (Gweike)');
  expect(materialLabel('Mein Blech')).toBe('Mein Blech');
  setLocale('en');
  expect(materialLabel('Brass (Gweike)')).toBe('Brass (Gweike)');
});

it('offers what was chosen last first, then the saved jobs, once each', () => {
  const recipes = ['a', 'b', 'c', 'd'].map((key) => ({ key }) as RecipeView);
  const jobs = [{ updated: 1, recipe: { key: 'a' } }, { updated: 5, recipe: { key: 'b' } }, { updated: 3, recipe: { key: 'gone' } }];
  const keys = (used: string[], most?: number) => recentRecipes(recipes, used, jobs, most).map((r) => r.key);
  expect(keys([])).toEqual(['b', 'a']);
  expect(keys(['c', 'a', 'gone'])).toEqual(['c', 'a', 'b']);
  expect(keys(['c', 'a'], 2)).toEqual(['c', 'a']);
});
