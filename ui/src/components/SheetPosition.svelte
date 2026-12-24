<script module lang="ts">
  // The absolute origin a job last had: back from floating, it returns there.
  let kept: { job: number; at: [number, number] } | null = null;
</script>

<script lang="ts">
  import { t } from '../i18n/index';

  import { distance, unitLabel } from '../lib/units.svelte';
  import { plain } from '../lib/plain';
  import { api } from '../api/client';
  import type { PlacementChange } from '../api';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { access } from '../lib/access.svelte';
  import { osk } from '../lib/osk.svelte';
  import HoldButton from './HoldButton.svelte';
  import SheetMeasure, { measuring } from './SheetMeasure.svelte';
  import { withBusy } from '../lib/busy';
  import { explain } from '../lib/format';

  let { compact = false }: { compact?: boolean } = $props();

  let busy = $state(false);
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);
  const placement = $derived(draft?.placement);
  const fixed = $derived(placement?.mode === 'fixed');
  // Free again after a finished run: the next part of a series is cut at another place.
  const disabled = $derived(busy || !access.canControl || !!doc.machine.operation || !draft || doc.machine.program?.state === 'held');
  const position = $derived(doc.machine.feedback?.position_mm.slice(0, 2) as [number, number] | undefined);

  /** Why the origin cannot be set now, once a machine is connected. */
  const originHint = $derived(!disabled && position && !doc.readiness.set_origin.ok && doc.readiness.set_origin.reason
    ? plain(doc.readiness.set_origin.reason).text : null);
  // Floating: each start takes the origin where the head stands. Absolute: it
  // stays at one place of the machine, set at the head or typed.
  const setOrigin = (): Promise<void> => change({ kind: 'fixed_head' });
  $effect(() => { if (fixed && draft?.origin) kept = { job: draft.generation, at: [draft.origin[0], draft.origin[1]] }; });
  const before = (): [number, number] | null => (draft && kept?.job === draft.generation ? kept.at : null);

  /** Absolute takes the place it had, else the one the head is at, where a
   *  floating cut would have begun as well. */
  function choose(absolute: boolean): void {
    if (absolute === fixed) return;
    const at = before();
    void change(!absolute ? { kind: 'head' } : at ? { kind: 'fixed', origin: at } : { kind: 'fixed_head' });
  }
  function type(axis: 0 | 1): void {
    const at = draft?.origin;
    if (disabled || !at) return;
    osk.number(`${t("Job origin")} ${axis === 0 ? 'X' : 'Y'}`, at[axis], 'mm', (value) => {
      void change({ kind: 'fixed', origin: axis === 0 ? [value, at[1]] : [at[0], value] });
    });
  }

  async function change(value: PlacementChange): Promise<void> {
    if (busy) return;
    await withBusy((b) => (busy = b), () => api.placement(value));
  }

  async function resetPoint(point: [number, number] | null): Promise<void> {
    if (busy) return;
    await withBusy((b) => (busy = b), () => api.setOriginPoint(point));
  }

  /** A rectangular sheet on the job: its own origin, apart from the job's. */
  const sheetLaid = $derived(draft?.nesting?.stock.kind === 'rectangle');
  async function setSheetOrigin(at?: 'clear'): Promise<void> {
    if (busy) return;
    await withBusy((b) => (busy = b), async () => {
      await api.setSheetOrigin(at);
      ui.say(at ? t('The sheet moves with the job origin again') : t('Sheet origin set at the head'));
    });
  }
</script>

{#if draft && placement}
  <section class="sheet-position" class:compact aria-label={t("Job origin")}>
    {#if measuring.open}<SheetMeasure />
    {:else}
    <div class="modes" role="group" aria-label={t("Job origin")}>
      <button aria-pressed={!fixed} {disabled} title={t("The origin follows the head; each start takes it where it stands")} onclick={() => choose(false)}><i class="ic ic-target"></i>{t("Floating")}</button>
      <button aria-pressed={fixed} disabled={disabled || (!fixed && !before() && !doc.readiness.set_origin.ok)} title={t("The origin stays at one place on the table")} onclick={() => choose(true)}><i class="ic ic-pin"></i>{t("Absolute")}</button>
    </div>
    {#if fixed && draft.origin}
      <div class="modes">
        {#each [0, 1] as const as axis (axis)}
          <button class="field" {disabled} title={t("Tap to type it")} onclick={() => type(axis)}><span>{axis === 0 ? 'X' : 'Y'}</span><strong>{distance(draft.origin[axis])}</strong><small>{unitLabel('mm')}</small></button>
        {/each}
      </div>
      <HoldButton class="set-origin" kind="zero" disabled={disabled || !doc.readiness.set_origin.ok} title={t("Set the origin where the head is")} onhold={setOrigin}>{t("Set it here instead")}</HoldButton>
    {:else}
      <p class="says">{t("The cut starts where the head stands.")}</p>
    {/if}
    {#if originHint}<p class="why">{originHint}</p>{/if}
    <div class="origin-line">
      <span>{draft.origin_point ? t("On the part: the point picked in the drawing") : t("On the part: front-left corner")}</span>
      {#if draft.origin_point}<button class="text-button" disabled={disabled} onclick={() => resetPoint(null)}>{t("Corner")}</button>{/if}
    </div>
    {#if sheetLaid}
      <div class="sheet-line">
        <div class="origin-line">
          <span><strong>{t("Sheet origin")}</strong> · {#if draft.sheet_corner}X {distance(draft.sheet_corner[0])} · Y {distance(draft.sheet_corner[1])} {unitLabel('mm')}{:else}{t("moves with the job origin")}{/if}</span>
          {#if draft.sheet_corner}<button class="text-button" disabled={disabled} title={t("The sheet moves with the job origin")} onclick={() => setSheetOrigin('clear')}>{t("With the origin")}</button>{/if}
        </div>
        <HoldButton class="set-sheet-origin" kind="zero" disabled={disabled || !position || !doc.machine.session.homed} title={t("The sheet's front-left corner is where the head is")} onhold={() => setSheetOrigin()}>
          {t('Set sheet origin here')}
        </HoldButton>
      </div>
    {/if}
    <button class="measure-open" disabled={!access.canControl} onclick={() => (measuring.open = true)}><i class="ic ic-target"></i>{t("Measure the sheet…")}</button>
    {#if doc.sheet_cuts?.length}
      <div class="origin-line">
        <span>{t('{0} cut paths on this sheet', doc.sheet_cuts.length)}</span>
        <button class="btn btn-ghost" disabled={disabled} onclick={() => api.clearSheetCuts().then(() => ui.say(t('Cut paths cleared'))).catch((e) => ui.say(explain(e), true))}><i class="ic ic-trash"></i>{t("Clear cut parts")}</button>
      </div>
    {/if}
    {/if}
  </section>
{/if}

<style>
  .sheet-position { flex-shrink:0; display:grid; gap:6px; padding:8px 10px; border:1px solid var(--line); border-radius:12px; background:var(--panel-2); }
  .origin-line { display:flex; justify-content:space-between; gap:8px; align-items:center; font-size:var(--t-sm); }
  .origin-line span { min-width:0; color:var(--ink-2); font-variant-numeric:tabular-nums; }
  .origin-line strong { color:var(--accent); }
  .sheet-position :global(button:not(.btn)) { min-height:44px; border:1px solid var(--line); border-radius:9px; background:var(--panel); color:var(--ink); font:inherit; font-size:var(--t-sm); cursor:pointer; }
  .sheet-position :global(button[aria-pressed="true"]) { border-color:var(--accent); background:var(--accent-soft); color:var(--accent); }
  .sheet-position :global(button:disabled) { opacity:.4; cursor:default; }
  .sheet-position :global(.set-origin) { width:100%; min-height:48px; padding:0 12px; border-color:var(--accent); color:var(--accent); font-variant-numeric:tabular-nums; }
  .sheet-line { display:grid; gap:6px; padding-top:6px; border-top:1px solid var(--line); font-size:var(--t-sm); color:var(--ink-2); }
  .sheet-position :global(.set-sheet-origin) { width:100%; min-height:44px; padding:0 12px; }
  .modes { display:grid; grid-template-columns:1fr 1fr; gap:6px; }
  .modes button { display:flex; align-items:center; justify-content:center; gap:8px; font-weight:600; }
  .modes .ic { width:18px; height:18px; }
  .modes .field { flex-direction:row; align-items:center; min-height:44px; padding:0 12px; font-variant-numeric:tabular-nums; }
  .field span, .field small { color:var(--ink-3); }
  .field strong { flex:1; text-align:right; font-size:var(--t-base); }
  .says { margin:0; color:var(--ink-2); font-size:var(--t-sm); }
  .why { margin:0; color:var(--warn); font-size:var(--t-sm); }
  .origin-line .btn { flex:none; padding:0 10px; white-space:nowrap; font-size:var(--t-sm); }
  .measure-open { display:flex; align-items:center; justify-content:center; gap:8px; }
  .measure-open .ic { width:18px; height:18px; color:var(--ink-3); }
  .sheet-position .text-button { flex:none; min-width:44px; padding:0 8px; color:var(--accent); border:0; background:transparent; font-size:var(--t-sm); }
</style>
