import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n/index';
import { plain, serverText } from './plain';

describe('server messages in German', () => {
  beforeAll(() => setLocale('de'));
  afterAll(() => setLocale('en'));

  it('translates a known message', () => {
    expect(serverText('a move is active')).toBe('Eine Bewegung läuft noch');
  });
  it('translates a prefix and the message after it', () => {
    expect(serverText('Pendant: a move is active')).toBe('Handrad: Eine Bewegung läuft noch');
  });
  it('fills a message with values', () => {
    expect(serverText('the hold for Start must be 0.5 to 5 seconds')).toBe('Die Haltezeit für Starten muss 0.5 bis 5 Sekunden sein');
    expect(serverText('Calibration failed: no machine feedback')).toBe('Kalibrierung fehlgeschlagen: Keine Rückmeldung von der Maschine');
  });
  it('translates clause by clause', () => {
    expect(serverText('Connected; the machine configuration changed; compile again')).toContain('Verbunden');
  });
  it('says in German what is wrong with a drawing', () => {
    expect(plain('contours 2 and 3 cross or touch, so which is inside is ambiguous').text).toBe('Die Konturen 3 und 4 kreuzen oder berühren sich; innen und außen sind nicht eindeutig.');
    expect(serverText('contour 4: is not closed')).toBe('Kontur 4: ist nicht geschlossen');
    expect(serverText('joints: the width must be positive')).toBe('Mikrostege: Die Breite muss größer als 0 sein');
  });
  it('translates sentence by sentence', () => {
    const said = serverText('Imported kaputt. The drawing does not declare its units, so it was read in millimetres. If it was drawn in inches, scale it to 2540 %. Cleaned the drawing: 166 lines and arcs became 136. Removed 1 repeated line or arc.');
    expect(said).toBe('Importiert: kaputt. Die Zeichnung nennt keine Einheit und wurde in Millimetern gelesen. Ist sie in Zoll gezeichnet, skaliere sie auf 2540 %. Zeichnung bereinigt: aus 166 Linien und Bögen wurden 136. 1 doppelte Linie entfernt.');
  });
  it('leaves unknown words as they are', () => {
    expect(serverText('qwerty zzz')).toBe('qwerty zzz');
  });
  it('gives the toast a German sentence', () => {
    expect(plain('Pendant: a move is active').text).toBe('Handrad: Eine Bewegung läuft noch.');
  });
});
