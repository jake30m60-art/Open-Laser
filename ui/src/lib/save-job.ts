import { t } from '../i18n/index';
// Saving the open job, from Setup on either screen. One already saved is
// saved over or kept beside a copy; nothing else changes what is saved.
// Unsaved numbered sheets save together as a folder of jobs.
import { api } from '../api/client';
import { server } from '../stores/server.svelte';
import { osk } from './osk.svelte';
import { plural } from './format';
import { ui } from '../stores/ui.svelte';
import type { DraftView, JobView } from '../api';

type Draft = Pick<DraftView, 'name' | 'sheets' | 'preflight'>;
type Run = (action: () => Promise<void>) => void;

/** Numbered sheets not yet saved: they save as one folder. */
const numbered = (draft: Draft): boolean => draft.sheets?.pages.some((p) => !p.job) ?? false;

export const saveLabel = (draft: Draft): string =>
  numbered(draft) ? t('Save {0}', plural(draft.sheets!.pages.length, 'sheet')) : t('Save job');

export const preflightLabel = (draft: Draft): string =>
  draft.preflight.kind === 'inherit' ? t('Mode defaults')
  : draft.preflight.kind === 'off' ? t('Checklist off')
  : plural(draft.preflight.steps.length, 'custom check');

const jobNamed = (name: string): JobView | undefined =>
  server.doc?.library.jobs.find((j) => j.name.toLocaleLowerCase() === name.trim().toLocaleLowerCase());

/** `base`, numbered when a saved job already has that name. */
function freeName(base: string): string {
  for (let n = 1; ; n++) { const name = n === 1 ? base : `${base} ${n}`; if (!jobNamed(name)) return name; }
}

/** Asks for a name and saves the job under it, leaving every other as it is. */
function saveNew(suggested: string, run: Run): void {
  osk.text(t('Job name'), suggested, (typed) => {
    const name = typed.trim();
    if (!name) return;
    const taken = jobNamed(name);
    if (taken) { void saveOver(taken, false, run); return; }
    run(async () => {
      await api.saveJob(name, { copy: true });
      ui.say(t('Saved job {0}.', name));
    });
  });
}

/** Over `job`, or as a copy: asked every time, so nothing saved is lost
 *  unseen. `own` is the job the open one came from. */
async function saveOver(job: JobView, own: boolean, run: Run): Promise<void> {
  const answer = await ui.choose({
    title: t('Overwrite the saved job?'),
    body: t('“{0}” is already saved. A copy leaves it as it is.', job.name),
    confirm: t('Overwrite'), other: t('Save as a copy'),
  });
  if (answer === 'other') { saveNew(freeName(t('{0} copy', job.name)), run); return; }
  if (answer !== 'confirm') return;
  run(async () => {
    if (own && (await api.mergeReview(job.name)).conflicts.length) {
      ui.pendingJobName = job.name;
      ui.modal = 'merge';
      return;
    }
    await api.saveJob(job.name, own ? {} : { over: job.id });
    ui.say(t('Saved job {0}.', job.name));
  });
}

/** Saves the open job; `run` reports failures and holds the screen busy. */
export function saveJob(draft: Draft, job: JobView | null | undefined, run: Run): void {
  if (!numbered(draft)) {
    if (job) void saveOver(job, true, run);
    else saveNew(draft.name || t('Job'), run);
    return;
  }
  const total = draft.sheets?.pages.length ?? 1;
  osk.text(t('Folder for numbered sheets'), job?.name ?? (draft.name || t('Job')), (typed) => {
    const name = typed.trim();
    if (name) run(async () => {
      await api.saveJob(name);
      ui.say(t('Saved {0} numbered sheets in {1}.', total, name));
    });
  });
}
