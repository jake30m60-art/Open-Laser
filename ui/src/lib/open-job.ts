// Opens parts or a saved job in Setup. A long sheet of it that is cut in part
// is not forgotten: it goes on, or a new one is begun.
import type { PendingDraft } from '../api';
import { api } from '../api/client';
import { t } from '../i18n/index';
import { ui } from '../stores/ui.svelte';

type Source = { parts: string[] } | { job: string };

/** The setup of exactly this job, or of these parts, whose sheet is under way: the one kept last. */
export function sheetLeft(pending: PendingDraft[], source: Source): PendingDraft | undefined {
  const same = (d: PendingDraft) => 'job' in source ? d.job === source.job
    : !d.job && d.parts.length === source.parts.length && d.parts.every((id, i) => id === source.parts[i]);
  return pending.find((d) => d.sheet && !d.problem && same(d));
}

/** Asks whether the sheet under way goes on or a new one is begun; null for neither. */
function askSheet({ sheet, name }: PendingDraft): Promise<'confirm' | 'other' | null> {
  const [done, count] = sheet!;
  return ui.choose({
    title: t('Go on with the sheet begun?'),
    body: t('{0} of {1} sections of “{2}” are cut.', done, count, name),
    confirm: t('Go on with section {0}', done + 1),
    other: t('New sheet'),
  });
}

/** Takes up a setup that was left, for the sheet under way or a new one. False when that is called off. */
export async function takeUp(left: PendingDraft): Promise<boolean> {
  const answer = left.sheet ? await askSheet(left) : 'confirm';
  if (!answer) return false;
  await api.openRetained(left.key);
  if (answer === 'other') await api.changeSections({ kind: 'restart' });
  return true;
}

/** Opens parts as a new job, or a job as it was saved. False when that is called off. */
export async function openInSetup(source: Source): Promise<boolean> {
  const left = sheetLeft(await api.pendingDrafts().catch(() => []), source);
  if ('parts' in source) {
    if (left) return takeUp(left);
    await api.openParts(source.parts);
    return true;
  }
  const answer = left ? await askSheet(left) : 'other';
  if (!answer) return false;
  if (answer === 'confirm') await api.openJob(source.job, true);
  else if ((await api.openJob(source.job)).edited) ui.say(t('Opened as saved. Undo brings back the changes not saved.'));
  return true;
}
