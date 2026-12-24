// Plain-language status. The server and controller explain refusals in
// precise, technical words ("missing setting ManuParam.FC.ShortNoUpMaxLength",
// "no reply to read of register 1000"). Operators read one plain line; the
// original text stays available as a detail on tap.
import type { AlarmView, Gate } from '../api';
import { diagnosticText } from './units.svelte';
import { t } from '../i18n/index';
import catalog from '../i18n/de.json';

/** A reason in plain words, with the original kept when it was reworded. */
export interface Plain {
  text: string;
  /** The original technical text, when `text` rewords it. */
  detail: string | null;
}

const sentence = (text: string): string => {
  const trimmed = text.trim();
  if (!trimmed) return '';
  const first = trimmed[0]!.toUpperCase() + trimmed.slice(1);
  return /[.!?…]$/.test(first) ? first : `${first}.`;
};

/** Refusals whose own words are already plain, reworded only lightly. */
const EXACT: Record<string, string> = {
  'connect the machine first': 'Connect the machine first.',
  'the machine is not connected': 'Connect the machine first.',
  'home XY first': 'Home the machine first.',
  'home XY before positioning this sheet': 'Home XY before setting origin',
  'open a part first': 'Open a part first.',
  'choose a material first': 'Choose a material first.',
  'set a job origin first': 'Set the job origin first.',
  'no head controller': 'This machine has no height-sensing head.',
  'no manual Z control configured': 'Manual head moves are not set up for this machine.',
  'no program is running': 'Nothing is running.',
  'nothing is held': 'Nothing is paused.',
  'already connected': 'Already connected.',
  'connecting': 'Connecting…',
  'an operation is being prepared': 'Please wait: the machine is getting ready.',
  'another operation is active': 'Please wait for the current move to finish.',
  'controller alarms are active': 'An alarm is active. Tap for details.',
  'the machine is not configured': 'Machine files not loaded. Import the machine backup in Settings.',
  'the machine files are not bound': 'Machine files not loaded. Import the machine backup in Settings.',
  'no machine files': 'Machine files not loaded. Import the machine backup in Settings.',
  'the controller task has stopped': 'OpenLaser lost the controller. Reconnect.',
};

/** Technical patterns, in order; the first match wins. */
const PATTERNS: Array<[RegExp, (match: RegExpMatchArray) => string]> = [
  [/^alarms are active: (.+)$/, (m) => {
    const names = m[1]!.split('; ').map((name) => t(name));
    return names.length === 1 ? t('Alarm: {0}.', names[0]) : t('{0} alarms: {1} and {2} more.', names.length, names[0], names.length - 1);
  }],
  [/^([^:;]+) is active$/, (m) => t('Please wait: {0} is in progress.', t(m[1]!.toLowerCase()))],
  [/machine files have no \S+/, () => t('Alarm: machine backup is missing a setting. Tap for details.')],
  [/missing setting \S+/, () => t('The machine files are missing a setting. Re-import the machine backup in Settings.')],
  [/^setting \S+: /, () => t('A machine setting is not valid. Check the machine backup in Settings.')],
  [/no reply to \S+ of register/, () => t('The controller did not answer. Check its power and network cable.')],
  [/^socket: /, () => t('Could not open a network connection to the controller.')],
  [/the controller refused/, () => t('The controller refused a command, even when it was sent again. Check the machine before continuing.')],
  [/^bad reply: /, () => t('The controller sent an unexpected reply. Reconnect.')],
  [/^XML /, () => t('The machine backup file could not be read.')],
  [/machine files did not bind/, () => t('Connected, but the machine files are not loaded. Import the machine backup in Settings.')],
];

/** The catalog's texts with placeholders, as patterns: the longest fixed
 *  wording first, so "Calibration failed: {0}" wins over "{0} failed: {1}". */
let templates: Array<[RegExp, string]> | null = null;
function templateList(): Array<[RegExp, string]> {
  templates ??= Object.keys(catalog)
    .filter((key) => /\{\d+\}/.test(key) && key.replace(/\{\d+\}/g, '').trim().length >= 3)
    .sort((a, b) => b.replace(/\{\d+\}/g, '').length - a.replace(/\{\d+\}/g, '').length)
    .flatMap((key): Array<[RegExp, string]> => {
      // A placeholder used twice would name its group twice: such a text is skipped.
      try { return [[new RegExp(`^${key.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{(\d+)\}/g, '(?<p$1>.+?)')}$`, 's'), key]]; }
      catch { return []; }
    });
  return templates;
}

/**
 * A server text in the operator's language: as the catalog has it, as one
 * of its texts with placeholders (the values themselves translated where
 * the catalog knows them), as "Prefix: rest", or clause by clause. Unknown
 * words stay as they are.
 */
export function serverText(raw: string, depth = 0): string {
  const whole = t(raw);
  if (whole !== raw || depth > 4) return whole;
  for (const [pattern, key] of templateList()) {
    const match = raw.match(pattern);
    if (!match?.groups) continue;
    const values = Object.keys(match.groups).sort().map((name) => serverText(match.groups![name]!, depth + 1));
    return t(key, ...values);
  }
  const prefixed = raw.match(/^([A-Za-z][\w /-]{0,40}): (.+)$/s);
  if (prefixed) return `${t(prefixed[1]!)}: ${serverText(prefixed[2]!, depth + 1)}`;
  if (raw.includes('; ')) return raw.split('; ').map((part) => serverText(part, depth + 1)).join('; ');
  return raw;
}

/** A vendor parameter path such as `ManuParam.FC.ShortNoUpMaxLength`. */
const PARAMETER = /\b[A-Z]\w*Param\.[\w.]+/g;
/** A raw register or bit reference that means nothing to an operator. */
const REGISTER = /\b(controller group \d+ bit \d+|axis \d+ detail bit \d+|head bit \d+|register \d+)\b/;

/** The fix every row shares when homing the head clears them all. */
const HOME_HEAD = /^Home the head\b/;

/**
 * One refusal or error in plain words. With the active `alarms`, a refusal
 * caused by alarms that one action clears names that action instead.
 */
export function plain(reason: string | null | undefined, alarms: AlarmView[] = []): Plain {
  const raw = (reason ?? '').trim();
  if (!raw) return { text: '', detail: null };
  const blocking = alarms.filter((alarm) => alarm.blocking);
  if (raw.startsWith('alarms are active') && blocking.length > 0 && blocking.every((alarm) => HOME_HEAD.test(alarm.fix))) {
    return { text: t('Head needs homing. Tap for details.'), detail: null };
  }
  const exact = EXACT[raw];
  if (exact) return { text: t(exact), detail: null };
  // The catalog's own German for this very text comes before any rewording.
  const listed = t(raw);
  if (listed !== raw) return { text: sentence(listed), detail: null };
  for (const [pattern, word] of PATTERNS) {
    const match = raw.match(pattern);
    if (match) {
      const text = word(match);
      // Alarm names are already plain; everything else keeps its original.
      return { text: diagnosticText(text), detail: pattern.source.startsWith('^alarms') ? null : raw };
    }
  }
  if (raw.search(PARAMETER) >= 0 || REGISTER.test(raw)) {
    const text = raw.replace(PARAMETER, 'a machine setting').replace(REGISTER, 'a controller signal');
    return { text: sentence(diagnosticText(text)), detail: raw };
  }
  // Any other server text in German where the catalog knows it, as written,
  // with its values, after its prefix, clause by clause, or as a sentence.
  const known = serverText(raw);
  if (known !== raw) return { text: sentence(known), detail: null };
  return { text: t(sentence(diagnosticText(raw))), detail: null };
}

/** A control and whether it is available now. */
export type NamedGate = [name: string, gate: Gate];

/** Why each unavailable control is unavailable, grouped by reason. */
export function blockedControls(gates: NamedGate[]): Array<{ names: string[]; reason: Plain }> {
  const byReason = new Map<string, string[]>();
  for (const [name, gate] of gates) {
    if (gate.ok || !gate.reason) continue;
    byReason.set(gate.reason, [...(byReason.get(gate.reason) ?? []), name]);
  }
  return [...byReason].map(([reason, names]) => ({ names, reason: plain(reason) }));
}

/** Alarm rows grouped by the one action that clears them. */
export interface AlarmGroup {
  /** The rows the action relieves, blocking ones first. */
  alarms: AlarmView[];
  /** The relief shared by every row in the group. */
  relief: AlarmView['relief'];
}

/**
 * Head homing clears several rows at once ("Head needs homing", "Head
 * fault"); those share one card and one Home head button. Every other row
 * keeps its own card.
 */
export function groupAlarms(alarms: AlarmView[]): AlarmGroup[] {
  const homes = alarms.filter((alarm) => alarm.relief.moves_axes);
  const joins = (alarm: AlarmView) => homes.length > 0 && (alarm.relief.moves_axes || HOME_HEAD.test(alarm.fix));
  // The rows that offer homing name the card.
  const homing = [...homes, ...alarms.filter((alarm) => joins(alarm) && !alarm.relief.moves_axes)];
  const groups: AlarmGroup[] = homing.length ? [{ alarms: homing, relief: homes[0]!.relief }] : [];
  for (const alarm of alarms) if (!joins(alarm)) groups.push({ alarms: [alarm], relief: alarm.relief });
  return groups;
}

/**
 * An alarm's name in the operator's language. The input alarms carry the
 * name the machine backup gives the input, which is shown as it is.
 */
export function alarmName(title: string): string {
  const listed = t(title);
  if (listed !== title) return listed;
  const feedback = /^(.+) feedback alarm$/.exec(title);
  if (feedback) return t('{0}: no feedback', feedback[1]);
  const input = /^(.+) alarm$/.exec(title);
  return input ? t('Alarm: {0}', input[1]) : title;
}

/** The distinct plain names of a set of rows, in order. */
export const alarmTitles = (alarms: AlarmView[]): string[] => [...new Set(alarms.map((alarm) => alarm.title))];
