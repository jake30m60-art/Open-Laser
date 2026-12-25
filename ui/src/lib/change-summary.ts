// What a judged pierce or cleaning test would write into the recipe, in the
// words of the recipe page instead of the file's field names.
import { t } from '../i18n/index';
import { bankOf, duration, field, isOn, mode, shown, stageCount, type Values } from './recipe';

/** The settings a cleaning test varies, in the order they are read. */
const CLEANING = ['CleanResidue_WorkH', 'CleanResidue_Power', 'CleanResidue_WorkR', 'CleanResidue_SpiralTimes'];
const SMOOTH = ['SmoothPierceDrillHeight', 'SmoothPierceDrillPower'];

/** The pierce as it runs with `changes` in `recipe`, a line per stage, or the
 *  cleaning values that change. Technical doubles of a value are left out. */
export function changeSummary(recipe: Values, changes: Values): string[] {
  const values = { ...recipe, ...changes };
  const cleaning = CLEANING.filter((key) => key in changes);
  if ('CleanResidue_Enable' in changes && !isOn(changes['CleanResidue_Enable'])) return [t('No cleaning')];
  if (cleaning.length) return [cleaning.map((key) => `${t(field(key).label)} ${shown(key, values[key] ?? '')}`).join(' · ')];
  if (mode(values) === 'smooth') return [SMOOTH.filter((key) => key in values).map((key) => `${t(field(key).label)} ${shown(key, values[key]!)}`).join(' · ')];
  const count = stageCount(values);
  return Array.from({ length: count }, (_, stage) => {
    const bank = bankOf(count, stage);
    const [height, time, duty] = [`DrillHeight${bank}`, `DrillDelay${bank}`, `DrillPower${bank}`];
    return `${t('Stage {0}', stage + 1)}: ${t('{0} high', shown(height, values[height] ?? ''))} · ${shown(time, duration(values, bank).value)} · ${t('Duty cycle')} ${shown(duty, values[duty] ?? '')}`;
  });
}
