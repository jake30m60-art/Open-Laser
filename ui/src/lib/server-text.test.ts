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
  it('says what a large format job needs', () => {
    expect(serverText('Section 1 of 3 is cut. Push the sheet on, then find both crosses under Large format.')).toBe('Abschnitt 1 von 3 ist geschnitten. Schieb das Blech weiter und such dann bei Großformat beide Kreuze.');
    expect(serverText('the crosses are 4.02 mm nearer together than engraved; find both again')).toBe('Die Kreuze liegen 4.02 mm näher beisammen als graviert; such beide noch einmal');
    expect(serverText('the section leaves the machine: push the sheet 35 mm to the front, then find both crosses again')).toBe('Der Abschnitt ragt über den Verfahrweg hinaus: Schieb das Blech 35 mm nach vorn und such beide Kreuze noch einmal');
    expect(serverText('a section would be 931 mm long; on this machine it can be 927 mm')).toBe('Ein Abschnitt wäre 931 mm lang; auf dieser Maschine gehen 927 mm');
    expect(serverText('the selected contours are not in this section; choose Cut everything or select others')).toBe('Die gewählten Konturen liegen nicht in diesem Abschnitt. Auf „Alles schneiden“ stellen oder andere wählen.');
    expect(serverText('a section is longer than the machine reaches; move its boundaries')).toBe('Ein Abschnitt ist länger als der Verfahrweg. Bitte seine Grenzen verschieben.');
    expect(serverText('section 2: there is nothing to cut')).toBe('Abschnitt 2: Es gibt nichts zu schneiden');
    expect(serverText('The sheet is found, turned by -0.12°. The next section is ready.')).toBe('Blech gefunden, um -0.12° gedreht. Der nächste Abschnitt ist bereit.');
    expect(serverText('Cross: another operation is active')).toMatch(/^Kreuz: /);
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
