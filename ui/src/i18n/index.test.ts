import { afterEach, describe, expect, it, vi } from 'vitest';
import catalog from './de.json';
import { region, setLocale, t } from './index';

afterEach(() => { setLocale('en'); vi.unstubAllGlobals(); });
describe('operator translations', () => {
  it('translates German labels while preserving unknown text', () => {
    setLocale('de');
    expect(t('Flying cut')).toBe('Flycutting');
    expect(t('Part quantity')).toBe('Teileanzahl');
    expect(t('radius')).toBe('radius');
    expect(t('Mein Teil.dxf')).toBe('Mein Teil.dxf');
  });
  it('inserts user parameters literally without treating them as translation keys', () => {
    setLocale('de');
    expect(t('Delete {0}', 'Flying cut')).toBe('Flying cut löschen');
    expect(t('Delete {0}', '$&{1}')).toBe('$&{1} löschen');
    expect(t('Delete {0}')).toBe('{0} löschen');
  });
  it('keeps every translation placeholder, including repeated parameters', () => {
    for (const [source, translated] of Object.entries(catalog)) {
      const placeholders = (s: string) => [...s.matchAll(/\{\d+\}/g)].map(m => m[0]).sort();
      expect(placeholders(translated), source).toEqual(placeholders(source));
      expect(translated.trim(), source).not.toBe('');
      expect(translated, source).not.toContain('\uFFFD');
    }
  });
  it('writes dates in the chosen language, as the browser has it', () => {
    vi.stubGlobal('navigator', { languages: ['en-US', 'de-AT', 'en-GB'] });
    expect(region()).toBe('en-US');
    setLocale('de');
    expect(region()).toBe('de-AT');
    vi.stubGlobal('navigator', { languages: ['en-US'] });
    expect(region()).toBe('de');
    expect(new Date(2026, 11, 25, 17, 1).toLocaleTimeString(region(), { hour: '2-digit', minute: '2-digit' })).toBe('17:01');
  });
  it('retains English fallback and parameters', () => {
    setLocale('en');
    expect(t('Flying cut')).toBe('Flying cut');
    expect(t('Delete {0}', 'Test')).toBe('Delete Test');
  });
});
