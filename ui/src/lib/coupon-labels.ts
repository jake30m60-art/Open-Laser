// What a calibration coupon is called on the screen. The server names the
// test, its layers and the note of the calibrated copy in English, a layer as
// "A1: Height 0.5 mm · Focus -1 mm"; here every word is put into the
// operator's language and the values stay as they are.
import { plural } from './format';
import { t } from '../i18n/index';

/** The layer a coupon's outline is cut on: `OUTLINE_LAYER` in the server's
 *  cut_calibration.rs. */
const OUTLINE = 'Coupon outline';

/** A test cut's layer: its place on the coupon, with the ring and speed
 *  tests' energy, then its values. */
const CELL = /^([A-E][1-5]|[RV][1-5] S[1-5] ×[\d.]+): (.+)$/;

/** The tests, as `coupon_for` in the server's cut_calibration.rs names them. */
export const TESTS = [
  'Focus test', 'Ring test', 'Speed test (strips)', 'Base test', 'Pierce test', 'Pierce test, smooth', 'Pierce test, thick plate',
  'Cleaning test, height and power', 'Cleaning test, radius and spirals',
];

/** One value of a test cut: "Height ×0.6", "Focus -1 mm", "4 spirals", "Preheat + recipe". */
function valueLabel(value: string): string {
  const spirals = value.match(/^(\d+) spirals?$/);
  if (spirals) return plural(Number(spirals[1]), 'spiral');
  const measured = value.match(/^([A-Za-z]+) (×?-?[\d.]+(?: mm| %)?)$/);
  return measured ? `${t(measured[1]!)} ${measured[2]!}` : t(value);
}

/** The values of a test cut, one by one, without its place on the coupon. */
export const cellValues = (label: string): string[] => label.match(CELL)?.[2]?.split(' · ').map(valueLabel) ?? [];

/** What the screens call a coupon's layer, or null for any other layer. */
export function couponLayer(name: string): string | null {
  if (name === OUTLINE) return t(OUTLINE);
  const cell = name.match(CELL);
  return cell ? `${cell[1]!}: ${cellValues(name).join(' · ')}` : null;
}

/** A job's name on the screen: a test's job by the test, the sheets of a nest
 *  by their number, any other as the operator named it. */
export function jobLabel(name: string): string {
  const test = name.replace(/^Calibration /, '');
  if (test !== name && TESTS.includes(test)) return `${t('Calibration')}: ${t(test)}`;
  return name.replace(/ · Sheet (\d{2,})$/, (_, number: string) => ` · ${t('Sheet {0}', number)}`);
}

/** One line of a recipe's note: the one a calibrated copy starts with in the
 *  operator's language, any other as it was written. */
export function noteLabel(line: string): string {
  const from = line.match(/^(?:Calibrated from|Kalibriert aus): (.+)$/);
  return from ? t('Calibrated from: {0}', from[1]) : line;
}
