import { afterEach, expect, it } from 'vitest';
import { setLocale } from '../i18n/index';
import { notice } from './notice';

afterEach(() => setLocale('en'));

it('translates a sentence of the server and keeps its numbers', () => {
  setLocale('de');
  expect(notice('Removed 1 repeated line or arc.')).toBe('1 doppelte Linie entfernt.');
  expect(notice('Closed 3 gaps of up to 0.050 mm.')).toBe('3 Lücken bis 0.050 mm geschlossen.');
});

it('leaves what it does not know as it came', () => {
  setLocale('de');
  expect(notice('Skipped WIPEOUT at line 12: nothing to cut.')).toBe('Skipped WIPEOUT at line 12: nothing to cut.');
});
