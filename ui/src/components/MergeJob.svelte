<script lang="ts">
  import { t } from '../i18n/index';
  import { jobLabel } from '../lib/coupon-labels';

  // Saving over a job another screen changed meanwhile: the operator chooses
  // each value both sides changed, then the job is saved.
  import { onMount } from 'svelte';
  import Modal from './Modal.svelte';
  import { api } from '../api/client';
  import { ui } from '../stores/ui.svelte';
  import { explain } from '../lib/format';
  import { conflictText } from '../lib/review-values';
  import type { MergeReview } from '../api';

  let { name, onclose }: { name: string; onclose: () => void } = $props();
  let review = $state<MergeReview | null>(null);
  let choices = $state<Record<string, boolean>>({});
  let busy = $state(false);
  let error = $state('');
  const unresolved = $derived(!review || review.conflicts.some((c) => choices[c.path] === undefined));

  onMount(() => { void api.mergeReview(name).then((r) => { review = r; }).catch((e) => { error = explain(e); }); });

  async function save(): Promise<void> {
    if (!review || busy) return;
    busy = true;
    error = '';
    try {
      const merged = review.conflicts.length
        ? await api.resolveMerge(review.token, $state.snapshot(choices), name) : { name: review.name };
      await api.saveJob(merged.name);
      ui.say(t('Saved job {0}.', jobLabel(merged.name)));
      onclose();
    } catch (e) {
      error = explain(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={t('Resolve {0}', name)} wide {onclose}>
  <p class="muted">{t('This job was also changed elsewhere. Choose the values to keep.')}</p>
  {#if error}<p class="warn-text" role="alert">{error}</p>{/if}
  {#each review?.conflicts ?? [] as conflict (conflict.path)}
    <div class="conflict">
      <strong>{conflict.path === '/part' ? t('Parts and their layout') : conflict.path}</strong>
      <small>{t('Base: {0}', conflictText(conflict.base, conflict.path))}</small>
      <button class="choice" class:chosen={choices[conflict.path] === true} onclick={() => (choices[conflict.path] = true)}
        >{t('Keep draft: {0}', conflictText(conflict.draft, conflict.path))}</button>
      <button class="choice" class:chosen={choices[conflict.path] === false} onclick={() => (choices[conflict.path] = false)}
        >{t('Keep saved: {0}', conflictText(conflict.saved, conflict.path))}</button>
    </div>
  {/each}
  <div class="row">
    <button class="btn btn-ghost" onclick={onclose}>{t("Cancel")}</button>
    <button class="btn btn-primary" disabled={busy || unresolved} onclick={save}>{t("Resolve and save")}</button>
  </div>
</Modal>

<style>
  p { margin: 0; }
  .conflict { display: grid; gap: 8px; background: var(--panel-2); padding: 12px; border-radius: 8px; }
  small { color: var(--ink-2); overflow-wrap: anywhere; }
  .choice { text-align: left; padding: 10px; border: 1px solid var(--line); background: var(--panel); border-radius: 6px; overflow-wrap: anywhere; white-space: pre-wrap; }
  .choice.chosen { border-color: var(--accent); background: var(--accent-soft); }
</style>
