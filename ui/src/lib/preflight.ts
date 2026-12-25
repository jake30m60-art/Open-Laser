import { t } from '../i18n/index';
import { GAS, SUPPLIES, gasName } from './gas-names';
import { distance, unitLabel } from '../lib/units.svelte';
import type { Anchor, Check, CheckAction } from '../api';

export const BED_POINTS: Array<[Anchor, string]> = [
  ['front_left', 'Front left'], ['front_center', 'Front center'], ['front_right', 'Front right'],
  ['left', 'Left center'], ['center', 'Bed center'], ['right', 'Right center'],
  ['back_left', 'Back left'], ['back_center', 'Back center'], ['back_right', 'Back right'],
];
export const ACTIONS: Array<[CheckAction['kind'] | 'none', string]> = [
  ['none', 'No action'], ['home', 'Home'], ['origin', 'Go to job origin'],
  ['move_to', 'Move to bed point'], ['move_xy', 'Move to XY'], ['calibrate', 'Calibrate head'], ['job_gas_test', 'Gas test'],
];
export const movesMachine = (action: CheckAction | null): boolean => !!action && ['home', 'origin', 'move_to', 'move_xy', 'calibrate'].includes(action.kind);
/** Every checklist action is held: it moves, opens gas, or sets the origin. */
export const holdKind = (action: CheckAction): 'move' | 'zero' => action.kind === 'set_origin' || action.kind === 'set_origin_at' ? 'zero' : 'move';
export const canAutoCheck = (action: CheckAction | null): boolean => !!action && !['gas_test', 'job_gas_test', 'set_origin', 'set_origin_at'].includes(action.kind);
/** A check as the operator reads it. For a job's gas test the server puts the
 *  gas behind the text, so the two are translated each on its own. */
export function checkText({ text, action }: Pick<Check, 'text' | 'action'>): string {
  if (action?.kind === 'gas_test') {
    const gas = ` · ${GAS[action.selector]}`;
    if (text.endsWith(gas)) return `${t(text.slice(0, -gas.length))} · ${gasName(action.selector)}`;
    // On the nitrogen valve the recipe says what must be connected.
    const supply = SUPPLIES.find((s) => text.endsWith(` · ${s}`));
    if (supply) return `${t(text.slice(0, -supply.length - 3))} · ${t(supply)}`;
  }
  return t(text);
}
export function actionName(action: CheckAction): string {
  const point = 'point' in action ? t(BED_POINTS.find(([p]) => p === action.point)?.[1] ?? '') : '';
  if (action.kind === 'gas_test' || action.kind === 'job_gas_test') return t('Test gas');
  if (action.kind === 'move_xy') return t('Move to {0}, {1} {2}', distance(action.x), distance(action.y), unitLabel('mm'));
  if (action.kind === 'move_to') return t('Move to {0}', point);
  if (action.kind === 'set_origin' || action.kind === 'set_origin_at') return t('Verify sheet position on Run');
  return t(ACTIONS.find(([kind]) => kind === action.kind)?.[1] ?? '');
}
