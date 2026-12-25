<script lang="ts">
  import { t } from '../i18n/index';

  import { untrack } from 'svelte';
  import type { ExecutionView, PreflightReview } from '../api';
  import { api } from '../api/client';
  import { beginRun } from '../lib/run-actions';
  import MaterialSummary from '../components/MaterialSummary.svelte';
  import { access } from '../lib/access.svelte';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { explain, recipeLabel, seconds } from '../lib/format';
  import { jobLabel } from '../lib/coupon-labels';
  import { quantity } from '../lib/units.svelte';
  import Preview from './Preview.svelte';
  import FlightChecklist from '../components/FlightChecklist.svelte';
  import RunControls from '../components/RunControls.svelte';
  import RunChip from '../components/RunChip.svelte';
  import HoldButton from '../components/HoldButton.svelte';
  import { onlyPart } from '../lib/job-parts';
  import { sectionsOf, sectionStep } from '../lib/sections';
  import { simulation } from '../lib/simulation.svelte';
  import { withBusy } from '../lib/busy';

  let { controls, review }: { controls:() => void; review:(restart?: boolean) => void } = $props();
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);
  const part = $derived(onlyPart(draft, doc.library.parts));
  const execution = $derived(doc.execution);
  let original = $state<ExecutionView | null>(null);
  $effect(() => {
    const id = doc.recovery?.id;
    if (id && original?.id !== id) untrack(() => {
      if (execution?.id === id) original = execution;
      else api.recoveryProgram()
        .then(reply => { if (server.doc?.recovery?.id === reply.execution.id) original = reply.execution; })
        .catch(error => ui.say(explain(error), true));
    });
  });
  const retained = $derived(execution && !execution.frame && original?.id === doc.recovery?.id ? original : null);
  const compiled = $derived(retained?.compiled ?? execution?.compiled ?? draft?.compiled);
  const material = $derived(execution?.material ?? draft?.recipe);
  const name = $derived(jobLabel(execution?.name ?? (draft?.name || t('Current job'))));
  const program = $derived(doc.machine.program);
  const running = $derived(program?.state === 'running' || program?.state === 'finishing');
  const paused = $derived(program?.state === 'held');
  const completed = $derived(!!execution && !execution.frame && program?.state === 'completed');
  const recovering = $derived(!!doc.recovery && ['held','stopped','failed'].includes(doc.recovery.state));
  const total = $derived(compiled?.plan.length ?? 0);
  const done = $derived(retained ? doc.recovery?.steps.filter(step => step.status === 'completed').length ?? 0
    : execution ? doc.progress?.completed ?? 0 : 0);
  const percent = $derived(total ? Math.min(100,Math.round(done / total * 100)) : 0);
  const outline = $derived(execution ? (retained ?? execution).compiled.moves.filter(m => m.kind === 'cut').map(m => m.points)
    : draft?.preview?.contours.flatMap(c => c.paths.filter(p => p.kind === 'cut').map(p => p.points)) ?? part?.outline ?? []);
  /** A job longer than the table: which section is up. Its crosses are found under Controls. */
  const sections = $derived(sectionsOf(draft));
  const section = $derived(sectionStep(sections));
  /** The badge beside the title: what the loaded program is doing or will do. */
  const modeLabel = $derived.by(() => {
    if (!compiled) return '';
    if (completed) return t('Finished');
    if (running) return execution?.frame ? t('Frame') : compiled.dry_run ? t('Dry run') : t('Running');
    if (paused) return t('Paused');
    if (program?.state === 'stopped') return t('Stopped');
    if (program?.state === 'failed') return t('Interrupted');
    return compiled.dry_run ? t('Dry run') : 'Cut';
  });
  // Without a setup step, the chip says what the loaded program is doing or why Start waits.
  const chipMessage = $derived(!compiled ? (draft?.error ?? doc.readiness.run.reason ?? '')
    : running || paused || completed || ['stopped', 'failed'].includes(program?.state ?? '') ? modeLabel
    : doc.readiness.run.ok ? 'Ready. Hold Start to run.' : doc.readiness.run.reason ?? '');
  let valuesOpen = $state(false);
  let busy = $state(false);
  let preflight = $state<PreflightReview | null>(null);
  const blocked = $derived(!access.canControl || busy || !server.link);
  const compileBlocked = $derived(blocked || !doc.readiness.compile.ok || !!doc.machine.operation);
  async function perform(action:() => Promise<unknown>): Promise<void> {
    if (busy) return;
    await withBusy((b) => (busy = b), action);
  }
  function act(action:'run' | 'resume' | 'hold' | 'stop'): void {
    void perform(async () => {
      if (action === 'run' || action === 'resume') preflight = await beginRun(action, doc);
      else await api.machine(action);
    });
  }
</script>

<div class="phone-run">
  <div class="phone-run-scroll">
    <div class="phone-page-title phone-run-title"><h1>{t("Run")}</h1>{#if draft}<RunChip message={chipMessage} gates={[['Start', doc.readiness.run], ['Frame', doc.readiness.frame]]} tone={doc.readiness.run.ok ? 'ready' : 'info'} />{/if}</div>
    {#if draft}
      {#if !running && !recovering}
        <div class="seg phone-run-choice" role="group" aria-label={t("Run type")}>
          <button class:on={!draft.dry_run} disabled={compileBlocked} onclick={() => perform(() => api.compile(false))}>{t("Cut")}</button>
          <button class:on={draft.dry_run} disabled={compileBlocked} onclick={() => perform(() => api.compile(true))}>{t("Dry run")}</button>
        </div>
      {/if}
      <section class="phone-job-card">
        <div class="phone-job-heading">
          <div>
            <h2>{name}</h2>
            <p class="phone-job-material">
              {material ? recipeLabel(material) : t("No material")}
              {#if material}<button class="values-toggle" aria-expanded={valuesOpen} onclick={() => (valuesOpen = !valuesOpen)}>{valuesOpen ? t('Hide values') : t('Values')}</button>{/if}
            </p>
            {#if material && valuesOpen}<p class="phone-job-summary"><MaterialSummary source={material} variant="line" /></p>{/if}
          </div>
        </div>
        <button class="phone-preview-button" aria-label={t("View toolpath")} onclick={() => review()}><Preview {outline} /></button>
        {#if section}<button class="phone-section" onclick={controls}>
          <span>{section.kind === 'finished' ? t('All {0} sections are cut', sections!.sections.length) : t('Section {0} of {1}', sections!.active + 1, sections!.sections.length)}{#if section.kind === 'find'}<small>{t('Find both crosses')}</small>{/if}</span><i class="ic ic-arrow-right"></i>
        </button>{/if}
        {#if compiled}
          <div class="phone-progress">
            <div>
              <strong>{percent}<small>%</small></strong>
              <span>{t('{0} / {1} passes', done, total)}</span>
              <span>{seconds(compiled.seconds * (1 - percent / 100))}<small>{running ? t('estimated left') : t('estimated time')}</small></span>
            </div>
            <progress aria-label={t("Job progress")} max="100" value={percent}></progress>
          </div>
        {/if}
      </section>
      {#if paused && doc.recovery?.pause_position}
        <p class="phone-pause-position" role="status">
          {t('Paused at X {0} · Y {1}.', quantity(doc.recovery.pause_position[0], 'mm'), quantity(doc.recovery.pause_position[1], 'mm'))}
          {t('Use Controls to move the head. Resume returns here.')}
        </p>
      {/if}
      {#if recovering}<button class="phone-review-restart" onclick={() => review(true)}>{t("Adjust restart…")}<i class="ic ic-arrow-right"></i></button>{/if}
    {:else}
      <div class="phone-empty">
        <i class="ic ic-folder"></i>
        <h2>{t("No part open")}</h2>
        <p>{t("Choose a part or saved job to begin.")}</p>
        <button class="phone-primary" onclick={() => ui.tab = 'parts'}>{t("Go to Parts")}</button>
      </div>
    {/if}
  </div>
  <div class="phone-run-footer">
    {#if draft}
      <RunControls onaction={act} {busy} showStop={false} explain={false} />
    {/if}
    <div class="phone-run-tools">
      <button onclick={controls}><i class="ic ic-target"></i>{t("Controls")}</button>
      <HoldButton class="" disabled={blocked || !doc.readiness.frame.ok} onhold={() => perform(() => api.machine('frame'))}>
        <i class="ic ic-frame"></i>{t("Frame")}
      </HoldButton>
      <button disabled={!simulation.possible} onclick={() => simulation.show()}><i class="ic ic-play"></i>{t("Simulation")}</button>
    </div>
  </div>
</div>
{#if preflight}<FlightChecklist initial={preflight} onclose={() => preflight = null} />{/if}

<style>
  .phone-run-title { display:flex; align-items:center; justify-content:space-between; gap:12px; }
  .phone-run-title :global(.run-chip) { flex:0 1 auto; min-width:0; }
  .values-toggle { min-height:44px; min-width:44px; padding:0 8px; border:0; background:transparent; color:var(--accent); font:inherit; font-size:var(--t-sm); cursor:pointer; }
  .phone-section { width:100%; display:flex; align-items:center; gap:12px; min-height:48px; margin-top:12px; padding:8px 12px; border:1px solid var(--accent); border-radius:12px; background:transparent; color:var(--ink); font:inherit; font-size:var(--t-base); font-weight:600; text-align:left; cursor:pointer; }
  .phone-section span { flex:1; min-width:0; }
  .phone-section small { display:block; color:var(--ink-3); font-size:var(--t-sm); font-weight:400; }
  .phone-run-choice { display:flex; margin-bottom:12px; }
  .phone-run-choice button { flex:1; min-height:44px; }
  .phone-pause-position { padding:12px; border:1px solid var(--hold); border-radius:9px; font-size:var(--t-sm); line-height:1.5; }
</style>
