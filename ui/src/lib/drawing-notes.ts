// Notes about a prepared drawing in a few lines: the same note about many
// contours becomes one line that names them.
import { t } from '../i18n/index';
import { explain } from './format';

const NAMED = 6;
const SHOWN = 3;

export function drawingNotes(warnings: readonly string[]): string[] {
  const about = new Map<string, number[]>();
  for (const raw of warnings) {
    const match = /^contour (\d+)(:| is) (.+)$/s.exec(raw);
    const key = match ? match[2] === ':' ? match[3]! : `is ${match[3]}` : raw;
    about.set(key, [...(about.get(key) ?? []), ...(match ? [Number(match[1])] : [])]);
  }
  const lines = [...about].map(([key, contours]) => {
    if (contours.length < 2) return explain(contours.length ? key.startsWith('is ') ? `contour ${contours[0]} ${key}` : `contour ${contours[0]}: ${key}` : key).replace('\n', ' ');
    const names = contours.slice(0, NAMED).map((c) => c + 1).join(', ') + (contours.length > NAMED ? ' …' : '');
    const what = key.startsWith('is open') ? t('Open, so cut without kerf compensation.') : explain(key).replace('\n', ' ');
    return `${t('{0} contours ({1})', contours.length, names)}: ${what}`;
  });
  return lines.length > SHOWN ? [...lines.slice(0, SHOWN), t('and {0} more notes', lines.length - SHOWN)] : lines;
}
