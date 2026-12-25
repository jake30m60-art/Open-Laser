// Recipes offered side by side under the same name: a calibrated copy next
// to its original, or two speeds for one gas. The name alone leaves the
// operator guessing which is which.

import type { RecipeView } from '../api';
import { t } from '../i18n/index';
import { gasLabel } from './gas-names';
import { materialKey } from './materials';
import { CALIBRATED } from './recipe-source';
import { SUMMARY_LABELS, summaryItems, type SummaryKey } from './summary';

/** `2026-12-25` as `25.12.2026`. */
export const calibrationDay = (iso: string): string => {
  const [y, m, d] = iso.split('-');
  return d && m && y ? `${d}.${m}.${y}` : iso;
};

/** When the recipe was calibrated, in words, or null when it never was. */
export const calibratedLabel = (recipe: Pick<RecipeView, 'attributes'>): string | null => {
  const day = recipe.attributes[CALIBRATED];
  return day ? t('calibrated {0}', calibrationDay(day)) : null;
};

const TELLING: readonly SummaryKey[] = ['speed', 'nozzle', 'focus', 'height', 'duty', 'power', 'frequency', 'gas', 'pierce'];
const value = (recipe: RecipeView, key: SummaryKey): string => summaryItems(recipe).find((i) => i.key === key)!.value;

/** Day, month and time of a change, as `25.12. 09:42`. */
function changed(epochSeconds: number): string {
  const d = new Date(epochSeconds * 1000), two = (n: number) => String(n).padStart(2, '0');
  return `${two(d.getDate())}.${two(d.getMonth() + 1)}. ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/**
 * What tells a recipe from those of the same material, thickness and gas:
 * its calibration, then the values that differ, no more than it takes, and
 * when it was last changed if none does.
 * Empty when the gas alone names it. `shown` are values the list prints anyway.
 */
export function recipeDetail(recipe: RecipeView, all: readonly RecipeView[], shown: readonly SummaryKey[] = []): string {
  const calibrated = calibratedLabel(recipe);
  const parts = calibrated ? [calibrated] : [];
  let alike = all.filter((r) => r.id !== recipe.id && materialKey(r) === materialKey(recipe)
    && r.thickness_mm === recipe.thickness_mm && gasLabel(r.gas) === gasLabel(recipe.gas) && calibratedLabel(r) === calibrated
    && shown.every((key) => value(r, key) === value(recipe, key)));
  for (const key of TELLING) {
    if (!alike.length) break;
    const own = value(recipe, key);
    const left = alike.filter((r) => value(r, key) === own);
    if (left.length < alike.length) parts.push(`${t(SUMMARY_LABELS[key])} ${own}`);
    alike = left;
  }
  // Calibrated twice with the same main values: the last change tells them apart.
  if (alike.some((r) => r.updated !== recipe.updated)) parts.push(changed(recipe.updated));
  return parts.join(' · ');
}

/** The same, ready to follow what a list says of the recipe already. */
export const andDetail = (recipe: RecipeView, all: readonly RecipeView[], shown?: readonly SummaryKey[]): string => {
  const detail = recipeDetail(recipe, all, shown);
  return detail && ` · ${detail}`;
};
