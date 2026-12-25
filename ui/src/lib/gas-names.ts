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

/** A recipe's gas as the machine names it: a standard selection name takes the machine's own. */
export const gasLabel = (name: string): string => {
  const i = GAS.indexOf(name);
  return i >= 0 ? gasName(i) : t(name);
};
