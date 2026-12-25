<script lang="ts">
  import { t } from './i18n/index';

  import Brand from './components/Brand.svelte';
  import WorkspaceOverlays from './components/WorkspaceOverlays.svelte';
  import { recipeEdits } from './lib/recipe-edits.svelte';
  import { settingsEdits } from './lib/settings-edits.svelte';
  import Parts from './routes/Parts.svelte';
  import Materials from './routes/Materials.svelte';
  import Setup from './routes/Setup.svelte';
  import Run from './routes/Run.svelte';
  import Machine from './routes/Machine.svelte';
  import Sketch from './routes/Sketch.svelte';
  import { api } from './api/client';
  import { server } from './stores/server.svelte';
  import { ui, type Tab } from './stores/ui.svelte';
  import { explain } from './lib/format';
  import { jobLabel } from './lib/coupon-labels';
  import { WORKFLOW, SETTINGS } from './lib/navigation';
  import { confirmDisconnect, connectionLabel } from './lib/connection';
  import { setupAlarms } from './lib/setup-alarms';
  import { holdScrollPositions } from './lib/scroll-hold';
  import { logUi, startUiLog } from './lib/ui-log';
  import PendantChip from './components/PendantChip.svelte';
  import LaserSwitch from './components/LaserSwitch.svelte';
  import CadSketch from './components/CadSketch.svelte';
  import { cad } from './sketch/cad-session.svelte';
  import { sketchStore } from './sketch/store.svelte';
  import { toSetup } from './lib/sketch-workflow';

  // Start on the pendant: the Run page answers it as its own Start button.
  let pendantStarts: number | undefined;
  $effect(() => {
    const count = doc?.pendant?.start;
    if (count === undefined) return;
    if (pendantStarts !== undefined && count !== pendantStarts) {
      ui.tab = 'run';
      ui.pendantStart = true;
    }
    pendantStarts = count;
  });

  // The operator log: views, presses, messages, for following a problem later.
  $effect(() => startUiLog());
  $effect(() => { logUi('view', [ui.tab, ui.setupPanel].filter(Boolean).join(' / ')); });
  // Messages from the server, such as what the machine did or refused.
  $effect(() => { const m = doc?.message; if (m) logUi(m.error ? 'error' : 'message', m.text); });

  // A panel whose content shrinks for a moment keeps its place.
  $effect(() => holdScrollPositions());

  const doc = $derived(server.doc);
  const connected = $derived(doc?.machine.connection.state === 'connected');
  // The connect workflow's step, on the button; a click while it runs cancels.
  const link = $derived(doc?.link);
  const busy = $derived(!!link && link.phase !== 'idle' && link.phase !== 'failed');
  const label = $derived(connectionLabel(doc));
  const alarms = $derived((doc?.machine.alarms.length ?? 0) + setupAlarms(doc).length);
  /** The open job, by its saved name or its parts'. */
  const brandSub = $derived(jobLabel(doc?.draft?.name ?? ''));

  /** Another page. What was drawn goes along into the job, so the machine
   *  never cuts the drawing as it was before. */
  async function setTab(tab: Tab): Promise<void> {
    try {
      if (ui.tab === 'sketch' && (tab === 'setup' || tab === 'run')) await toSetup(tab === 'run');
      else if (ui.tab === 'sketch') await sketchStore.flush();
      ui.tab = tab;
    } catch (error) { ui.say(explain(error), true); }
  }

  /** The step a page beside the job was opened from; closing it goes back there. */
  let before: Tab = 'setup';
  function togglePage(page: Tab): void {
    if (ui.tab === page) { ui.tab = before; return; }
    if (ui.tab !== 'materials' && ui.tab !== 'machine') before = ui.tab;
    ui.tab = page;
  }

  async function connect(): Promise<void> {
    if (connected && !await confirmDisconnect(doc ?? null, (request) => ui.confirm(request))) return;
    try {
      await api.machine(connected ? 'disconnect' : busy ? 'cancel' : 'connect');
    } catch (error) {
      ui.say(explain(error), true);
    }
  }

  // The parametric sketcher, once used, stays loaded behind the other pages.
  const drawing = $derived(ui.tab === 'sketch' && cad.active);
  let drawn = $state(false);
  $effect(() => { if (drawing) drawn = true; });
  $effect(() => { void cad.look(); });

  const done = $derived({
    parts: !!doc?.draft,
    setup: !!doc?.draft?.compiled,
  });
</script>

<div class="app">
  <header class="topbar" class:crowded={!!doc?.calibration_run}>
    <div class="brand">
      <Brand />
      <span class="brand-sub" title={brandSub}>{brandSub}</span>
    </div>

    <nav class="tabs">
      {#each WORKFLOW as { id: tab, number: num, label }}
        <button class="tab" class:active={ui.tab === tab || (tab === 'setup' && ui.tab === 'sketch')} class:done={done[tab as 'parts' | 'setup'] ?? false} title={t(label)} aria-label={t(label)} onclick={() => void setTab(tab as Tab)}>
          <span class="tab-num">{#if done[tab as 'parts' | 'setup']}<i class="ic ic-check"></i>{:else}{num}{/if}</span><span>{t(label)}</span>
        </button>
      {/each}
    </nav>

    <div class="topbar-actions">
      {#if doc?.calibration_run}<button class="btn btn-primary page-btn" title={t('Calibration · step {0} of {1}', doc.calibration_run.step + 1, doc.calibration_run.steps.length)} onclick={() => (ui.calibrationOpen = true)}>{t('Calibration {0}/{1}', doc.calibration_run.step + 1, doc.calibration_run.steps.length)}</button>{/if}
      <button class="btn btn-ghost icon-btn page-btn" class:active={ui.tab === 'materials'} onclick={() => togglePage('materials')} title={recipeEdits.pending.length ? t("Material library · unsaved values") : t("Material library")}><i class="ic ic-layers"></i><span>{t("Materials")}</span>{#if recipeEdits.pending.length}<i class="staged" aria-hidden="true"></i>{/if}</button>
      <button class="btn btn-ghost icon-btn page-btn" class:active={ui.tab === SETTINGS.id} onclick={() => togglePage(SETTINGS.id)} title={settingsEdits.pending.length ? t("Settings · unsaved values") : t(SETTINGS.label)}><i class="ic ic-gear"></i><span>{t(SETTINGS.label)}</span>{#if settingsEdits.pending.length}<i class="staged" aria-hidden="true"></i>{/if}</button>
      <button class="btn btn-ghost icon-btn" class:alarm={alarms > 0} onclick={() => (ui.modal = 'alarms')} title={t("Alarms")}><i class="ic ic-bell"></i><span>{t("Alarms")}</span>{#if alarms > 0}<span class="badge">{alarms}</span>{/if}</button>
      {#if doc}<LaserSwitch />{/if}
      {#if doc?.pendant}<PendantChip pendant={doc.pendant} />{/if}
      <button class="btn btn-primary connect" class:connected class:busy onclick={connect} disabled={!server.link} title={link?.detail ?? ''}><span class="dot"></span><span>{t(label)}</span>{#if busy}<span class="cancel">{t("Cancel")}</span>{/if}</button>
    </div>
  </header>

  {#if doc?.persistence_error || recipeEdits.storageError || settingsEdits.error}<div class="persistence-error" role="alert">{doc?.persistence_error ?? recipeEdits.storageError ?? settingsEdits.error}</div>{/if}

  <main class="workspace" class:materials={ui.tab === 'materials'} class:sketch={ui.tab === 'sketch' && !cad.active} class:cad={drawing}>
    {#if !doc}
      <section class="panel main"><div class="empty"><h2>{t("Waiting for the server")}</h2>{t("Start OpenLaser on the computer at the machine; this page connects on its own.")}</div></section>
    {:else if ui.tab === 'parts'}
      <Parts />
    {:else if ui.tab === 'materials'}
      <Materials />
    {:else if ui.tab === 'sketch'}
      {#if cad.installed === false || !cad.chosen}<Sketch />{/if}
    {:else if ui.tab === 'setup'}
      <Setup />
    {:else if ui.tab === 'run'}
      <Run />
    {:else}
      <Machine />
    {/if}
    {#if doc && cad.active && drawn}<CadSketch shown={drawing} />{/if}
  </main>

  <WorkspaceOverlays />
</div>

<style>
  /* Values not saved yet wait on that page: a dot on its button, no counter. */
  .page-btn { position: relative; }
  .staged { position: absolute; top: 8px; right: 8px; width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  .app:has(.persistence-error) { grid-template-rows:68px auto minmax(0,1fr); }
  .persistence-error { padding: 8px 20px; background: var(--warn-soft); color: var(--warn); }
  .workspace { position: relative; }
  .workspace.cad { grid-template-columns: minmax(0, 1fr); }
  .workspace.sketch { grid-template-columns: minmax(0, 1fr) clamp(260px, 20vw, 320px); }
</style>
