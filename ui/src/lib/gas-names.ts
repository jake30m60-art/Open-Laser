// What the gas selections are called. The controller numbers six (low and
// high air, oxygen, nitrogen); a machine names what it really blows through
// each valve in machine.toml's [gas_names], and that name is shown wherever
// a selection or a recipe's gas is, for fiber and CO2 alike.
import { t } from '../i18n/index';
import { server } from '../stores/server.svelte';

/** The controller's six gas selections, as the machine files number them. */
export const GAS = ['Low Air', 'Low O₂', 'Low N₂', 'High Air', 'High O₂', 'High N₂'];

/** The machine's own name for a selection, when it gives one. */
export function ownName(selector: number): string | null {
  for (const c of server.doc?.files?.capabilities ?? []) {
    const route = c.gases.find((g) => g.selector === selector);
    if (route && route.name !== GAS[selector]) return route.name;
  }
  return null;
}

/** A gas selector's name: the machine's own, the standard one, or its number when the card has more. */
export const gasName = (selector: number | string): string => {
  const n = Number(selector);
  return ownName(n) ?? t(GAS[n] ?? 'Selection {0}', selector);
};

/** The recipe value that says what is connected to the nitrogen valve it cuts
 *  with: fiber lasers take nitrogen and compressed air through the same one. */
export const SUPPLY = 'OpenLaserGas';
export type Supply = 'Air' | 'N2';
export const SUPPLIES: Supply[] = ['N2', 'Air'];
const isSupply = (name: string | undefined): name is Supply => name === 'Air' || name === 'N2';
export const nitrogenValve = (selector: number | string): boolean => Number(selector) % 3 === 2;

/** What a recipe takes through the nitrogen valve: as staged, else as its gas
 *  says; null for another valve or a recipe that names neither. */
export function supplyOf(gas: string, values: Record<string, string>): Supply | null {
  if (!nitrogenValve(values['CutGasType'] ?? -1)) return null;
  const chosen = values[SUPPLY];
  return isSupply(chosen) ? chosen : isSupply(gas) ? gas : null;
}

/** One gas to choose: its valve, and on the nitrogen valve the supply. */
export type GasChoice = { selector: number; supply: Supply | null };
/** The valves as gases to choose from, the nitrogen valve once for each supply. */
export const gasChoices = (selectors: number[]): GasChoice[] =>
  selectors.flatMap((selector): GasChoice[] => (nitrogenValve(selector) ? SUPPLIES.map((supply) => ({ selector, supply })) : [{ selector, supply: null }]));
/** A choice by name; with low and high pressure both wired, the valve too. */
export const choiceName = ({ selector, supply }: GasChoice, selectors: number[]): string =>
  supply === null ? gasName(selector)
    : selectors.filter(nitrogenValve).length > 1 ? `${t(supply)} · ${gasName(selector)}` : t(supply);

/** A recipe's gas as the machine names it: a standard selection name takes the machine's own. */
export const gasLabel = (name: string): string => {
  const i = GAS.indexOf(name);
  return i >= 0 ? gasName(i) : t(name);
};
