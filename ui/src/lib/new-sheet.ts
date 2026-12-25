// Starting over on a new sheet while a large job is half cut.
import { t } from '../i18n/index';
import { ui } from '../stores/ui.svelte';

/** Asks before the progress of a sheet that is half cut is given up. */
export function askNewSheet(): Promise<boolean> {
  return ui.confirm({
    title: t('Start a new sheet?'),
    body: t('The next cut begins with section 1 again. What is left of the sheet under way can then no longer be cut in place.'),
    confirm: t('New sheet'), danger: true,
  });
}
