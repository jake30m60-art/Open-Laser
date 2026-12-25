import { afterEach, beforeEach, expect, it } from 'vitest';
import type { Features } from '../api';
import { setLocale } from '../i18n/index';
import { drawingNotes } from './drawing-notes';
import { explain, technicalDetail } from './format';
import { remedy, without } from './remedy';

beforeEach(() => setLocale('de'));
afterEach(() => setLocale('en'));

it('says what to do on its own line, with contours numbered as on the screen', () => {
  const [wrong, fix] = explain('contour 0: crosses itself').split('\n');
  expect(wrong).toBe('Kontur 1: kreuzt sich selbst.');
  expect(fix).toContain('Zeichnung reparieren');
  expect(explain('flying cut: the run-up must be 0 to 50 mm')).toContain('\n0 bis 50 mm eintragen');
});

it('names the tool an error is about', () => {
  expect(remedy('flying cut: the overcut must be 0 to 2 mm')?.tool).toBe('fly');
  expect(remedy('contour 3: kerf compensation leaves 0 pieces; reduce the kerf or revise the geometry')?.tool).toBe('kerf');
  expect(remedy('contours 0 and 1 cross or touch, so which is inside is ambiguous')?.tool).toBeNull();
  expect(remedy('home XY first')).toBeNull();
});

it('switches a tool off for the job and for single contours, and nothing else', () => {
  const machining = { joints: { width: 1 }, leads: { side: 'auto' } };
  const features = { ...machining, fly: { contours: [1] }, seam: { overcut: 2 }, contour_machining: [{ contours: [1], own: ['joints'], machining }] } as unknown as Features;
  const next = without(features, 'joints');
  expect(next.joints).toBeNull();
  expect(next.contour_machining![0]!.machining.joints).toBeNull();
  expect(next.leads).toEqual(features.leads);
  expect('fly' in without(features, 'fly')).toBe(false);
  expect(without(features, 'seam').seam).toBe('seal');
});

it('says how far a cut runs past the travel, and on which side', () => {
  expect(explain('the positioned cut leaves machine travel by 18 mm on the left; adjust the sheet position'))
    .toBe('Der Schnitt ragt links 18 mm über den Verfahrweg hinaus.\nNullpunkt oder Teil verschieben oder das Blech drehen.');
});

it('keeps the technical words of a failed calculation behind Details', () => {
  const raw = 'the cutting path could not be calculated: corner cap repair did not settle';
  expect(explain(raw)).toContain('Schneidweg konnte nicht berechnet werden');
  expect(technicalDetail(explain(raw))).toBe(raw);
  expect(explain('the cutting path could not be calculated: gas pressure exceeds the analog maximum')).toContain('Gasdruck ist höher');
  for (const long of ['sample budget exhausted', 'the program exceeds 32 million samples; split the layout into smaller jobs']) {
    expect(explain(`the cutting path could not be calculated: ${long}`)).toContain('größeren Linienabstand');
    expect(explain(long)).toContain('länger als gut zwei Stunden');
  }
});

it('puts the same note about many contours on one line', () => {
  const open = [0, 1, 2].map((i) => `contour ${i} is open, so it is cut without kerf compensation`);
  expect(drawingNotes(open)).toEqual(['3 Konturen (1, 2, 3): Offen, darum ohne Schnittfuge geschnitten.']);
  expect(drawingNotes(open.slice(0, 1))[0]).toContain('Kontur 1 ist offen');
});
