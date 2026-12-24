<script lang="ts">
  import { t } from '../i18n/index';

  import { quantity } from '../lib/units.svelte';
  // The run page: the compiled program on the bed with its layers, the head,
  // progress from the controller's item tag, and the three controls.
  import { untrack } from 'svelte';
  import SheetStrip from '../components/SheetStrip.svelte';
  import RemnantInspector from '../components/RemnantInspector.svelte';
  import Recovery from '../components/Recovery.svelte';
  import RunSide from './RunSide.svelte';
  import RunControls from '../components/RunControls.svelte';
  import RunChip from '../components/RunChip.svelte';
  import type { NamedGate } from '../lib/plain';
  import { access } from '../lib/access.svelte';
  import MaterialSummary from '../components/MaterialSummary.svelte';
  import FlightChecklist from '../components/FlightChecklist.svelte';
  import type { ExecutionView, Move, PreflightReview } from '../api';
  import Stage from '../components/Stage.svelte';
  import { runView } from '../lib/run-views.svelte';
  import { api, ApiError } from '../api/client';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { frameOf } from '../lib/frame';
  import { sheetOnBed } from '../lib/sheet';
  import { LAYERS } from '../lib/layers';
  import { explain, laserLabel, recipeLabel, seconds } from '../lib/format';
  import { boxOf, boxOfBounds, pathOf } from '../lib/svg';
  import { restartAt } from '../lib/recovery';
  import { beginRun } from '../lib/run-actions';
  import { cutHistory } from '../lib/cut-history';
  import { contourPath } from '../lib/viewer-geometry';
  import { screenHatch } from '../lib/engraving';

  let { compact = false, recoveryEditor = false }: { compact?: boolean; recoveryEditor?: boolean } = $props();
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);
  const machine = $derived(doc.machine);
  const program = $derived(machine.program);
  const execution = $derived(doc.execution);
  // Its own value, so what is built from it (the cut history, the path
  // classes) is rebuilt when the recovery changes, not on every update of
  // the document, which comes many times a second while a job runs.
  const recovery = $derived(doc.recovery);
  const paused = $derived(program?.state === 'held');
  const canRecover = $derived(!!recovery && ['held', 'stopped', 'failed'].includes(recovery.state));
  let showRecovery = $state(false);
  const recovering = $derived(canRecover && (showRecovery || recoveryEditor));
  $effect(() => { if (!canRecover) showRecovery = false; });
  const restartPosition = $derived(recovering ? recovery?.position : paused ? recovery?.pause_position : null);
  let original = $state<ExecutionView | null>(null);
  $effect(() => {
    const id = recovery?.id;
    if (id && original?.id !== id) { untrack(() => {
      if (execution?.id === id) original = execution;
      else api.recoveryProgram()
        .then(reply => { if (server.doc?.recovery?.id === reply.execution.id) original = reply.execution; })
        .catch(error => ui.say(explain(error), true));
    }); }
  });
  const retained = $derived(execution && !execution.frame && original?.id === recovery?.id ? original : null);
  const displayed = $derived(retained ?? execution);
  // After a finished job with a floating origin: the cut job stays grey
  // where it was cut, the next run shows green at the head.
  const ghost = $derived(!!displayed && !displayed.frame && !recovering
    && !['running', 'finishing', 'held'].includes(program?.state ?? '')
    && draft?.placement.mode === 'head' && !!draft.dock && !!doc.machine.feedback);
  /** The job drawn in colour: the running or retained one, or the next run. */
  const shown = $derived(ghost ? null : displayed);
  const compiled = $derived(shown?.compiled ?? (recovering ? null : draft?.compiled) ?? null);
  // The pushed draft leaves its moves out: they are fetched once for the
  // revision shown. A run's own program carries them.
  let fetched = $state.raw<{ revision: number; moves: Move[] } | null>(null);
  $effect(() => {
    const revision = !shown && !recovering && draft?.compiled ? draft.revision : null;
    if (revision === null || fetched?.revision === revision) return;
    api.draftMoves(revision)
      .then(reply => { if (server.doc?.draft?.revision === revision) fetched = { revision, moves: reply.moves }; })
      // A newer draft has arrived and fetches its own.
      .catch(error => { if (!(error instanceof ApiError && error.status === 409)) ui.say(explain(error), true); });
  });
  const moves = $derived(shown?.compiled.moves ?? (compiled && fetched && fetched.revision === draft?.revision ? fetched.moves : []));
  const history = $derived(retained && recovery ? cutHistory(retained.compiled.moves, recovery.steps) : []);
  const resumed = $derived(!!retained && !!execution && retained.id !== execution.id && !recovering);
  const material = $derived(displayed ? displayed.material : draft?.recipe);
  const preview = $derived(draft?.preview ?? null);
  const engravingRegions = $derived(compiled?.engraving_regions ?? (!shown ? preview?.engraving_regions : []) ?? []);
  const engravingPasses = $derived(new Set(compiled?.engraving_passes ?? []));
  const engravingPaths = $derived(compiled?.engraving_paths ?? (preview?.contours ?? []).filter(c => !c.closed && engravingRegions.some(r => r.layer === c.layer)).flatMap(c => c.paths.filter(p => p.kind === 'cut')));
  const engravingLayers = $derived([...new Set(engravingRegions.map(c => c.layer))]);
  const jobName = $derived(displayed?.name ?? (draft?.name || t('Current job')));
  // A job running, paused or being recovered stays where it was cut; a
  // finished one gives way to the next run: floating, it follows the head.
  // A finished job keeps its recovery record for a restart; only an open
  // recovery, not the record alone, holds the view where it was cut.
  /** A rectangular sheet where it lies on the bed, apart from the job origin. */
  const sheetBed = $derived(sheetOnBed(draft, frameOf(doc).bed, true));
  const live = $derived(['running', 'finishing', 'held'].includes(program?.state ?? '') || recovering);
  const frame = $derived.by(() => {
    const frame = frameOf(doc);
    const floating = draft?.placement.mode === 'head' && !!frame.head && !!draft.dock;
    if (displayed && (live || !floating)) return { ...frame, zero: displayed.zero, origin: displayed.origin };
    return frame;
  });

  const camera = $derived(runView(`${draft?.job ?? draft?.key ?? 'empty'}/${draft?.sheets?.active ?? 0}`));
  const view = $derived(camera.view);
  const box = $derived(
    moves.length ? boxOf(moves.filter(m => m.kind !== 'travel').map((m) => m.points))
    : preview?.bounds ? boxOfBounds(preview.bounds)
    : null,
  );
  const fit = () => {
    view.setLimit(frame.bed);
    if (box) view.fit({ minX: box.minX + frame.zero[0], maxX: box.maxX + frame.zero[0], minY: box.minY + frame.zero[1], maxY: box.maxY + frame.zero[1] });
    else if (frame.bed) view.home();
    camera.fitted = true;
  };
  $effect(() => {
    view.setLimit(frame.bed);
    if (!camera.fitted && (frame.bed || box)) {
      untrack(() => { if (frame.bed) { view.home(); camera.fitted = true; } else fit(); });
    }
  });

  const running = $derived(program?.state === 'running' || program?.state === 'finishing');
  /** Item tags name the remainder; map them back to the full retained job. */
  const contours = $derived(compiled?.plan.length ?? 0);
  const done = $derived(ghost ? 0 : retained ? recovery?.steps.filter(s => s.status === 'completed').length ?? 0 : execution ? doc.progress?.completed ?? 0 : 0);
  const current = $derived.by(() => {
    if (recovering) return recovery?.selected?.pass ?? null;
    const index = doc.progress?.pass;
    if (!execution || index == null) return null;
    if (!retained) return index;
    const ordinal = execution.compiled.plan[index]?.ordinal;
    const root = compiled?.plan.findIndex(pass => pass.ordinal === ordinal) ?? -1;
    return root < 0 ? null : root;
  });
  const pass = $derived(current === null ? null : compiled?.plan[current] ?? null);
  const cutting = $derived(running && !doc.progress?.approaching && pass?.kind !== 'pre_pierce' ? current : null);
  const pct = $derived(contours > 0 ? (done / contours) * 100 : 0);
  const eta = $derived.by(() => {
    if (recovering) return t('Original program');
    if (execution) {
      // After the job the next run is the one shown, with all of it to go.
      const left = 1 - (ghost ? 0 : doc.progress?.completed ?? 0) / Math.max(1, execution.compiled.plan.length);
      return seconds(execution.compiled.seconds * left);
    }
    return compiled ? seconds(compiled.seconds) : '—';
  });
  /** The next travel move, when only that one is shown. */
  const nextTravel = $derived(moves.findIndex((m) => m.kind === 'travel' && (m.pass ?? 0) >= done));
  const resumeTravels = $derived(
    resumed
      ? execution!.compiled.moves.filter(move => move.kind === 'travel' && (move.pass ?? 0) >= (doc.progress?.completed ?? 0))
      : [],
  );
  /** The resumed program's travel moves the travel mode shows. */
  const shownResumeTravels = $derived(ui.travelMode === 'all' ? resumeTravels : resumeTravels.slice(0, 1));

  const message = $derived.by(() => {
    if (recovering) return doc.can_resume ? t('Resume starts at the selected recovery point.') : t('Choose and prepare the restart point.');
    if (paused) {
      if (machine.operation?.kind === 'program') return t('Pausing · waiting for the head to stop.');
      return doc.can_resume ? t('Paused · Resume returns to the saved position.') : recovery?.problem ?? t('Paused · saving the position.');
    }
    if (execution && running) {
      if (execution.frame) return t('Framing · laser off.');
      if (compiled?.dry_run) return t('Dry run · laser off.');
      if (!program?.started) return t('Preparing to run · keep clear of the bed.');
      const phase = doc.progress?.approaching ? t('Travel')
        : pass?.kind === 'pre_pierce' ? t('Pre-piercing')
        : pass?.kind === 'film' ? t('Film removal')
        : t('Cutting process');
      return t('{0} · keep clear of the bed.', `${t(phase)}${pass ? ` · ${t('pass {0}', pass.ordinal + 1)}` : ''}`);
    }
    if (execution && program?.state === 'completed') {
      if (execution.frame) return t('Frame finished.');
      return compiled?.dry_run ? t('Dry run finished.') : t('Program finished. Check the cut.');
    }
    if (execution && program?.state === 'stopped') return t('Job stopped.');
    return doc.readiness.run.ok ? 'Ready. Hold Start to run.' : doc.readiness.run.reason ?? '';
  });
  const statusTone = $derived(doc.readiness.run.ok || running ? 'ready' : 'info');
  // The controls the status line explains when they are unavailable.
  const statusGates = $derived.by((): NamedGate[] => {
    const readiness = doc.readiness;
    if (!access.canControl) return [['Machine controls', { ok: false, reason: 'Take control to move the machine' }]];
    const gates: NamedGate[] = [['Start', readiness.run], ['Home', readiness.home], ['Frame', readiness.frame], ['Jog', readiness.jog]];
    if (doc.bindings?.head_enabled) gates.push(['Calibrate', readiness.calibrate]);
    gates.push(['Go origin', readiness.position.ok && !draft?.origin ? { ok: false, reason: 'set a job origin first' } : readiness.position]);
    return gates;
  });

  let remnant = $state<string | null>(null);
  let showLayers = $state(false);
  let layersOpen = $state(false);
  let valuesOpen = $state(false);
  let preflight = $state<PreflightReview | null>(null);
  let reviewing = $state(false);
  let choosingRun = $state(false);
  async function chooseRun(dryRun: boolean): Promise<void> {
    if (choosingRun || draft?.dry_run === dryRun) return;
    choosingRun = true;
    try { await api.compile(dryRun); }
    catch (error) { ui.say(explain(error), true); }
    finally { choosingRun = false; }
  }
  async function act(action: 'run' | 'resume' | 'hold' | 'stop'): Promise<void> {
    try {
      if (action === 'run' || action === 'resume') {
        if (reviewing) return;
        reviewing = true;
        preflight = await beginRun(action, doc);
      } else await api.machine(action);
    } catch (error) { ui.say(explain(error), true); }
    finally { reviewing = false; }
  }
  // A Start pressed on the pendant: the same checklist and countdown.
  $effect(() => {
    if (!ui.pendantStart) return;
    ui.pendantStart = false;
    void act(doc.can_resume || doc.machine.program?.state === 'held' || doc.recovery?.state === 'held' ? 'resume' : 'run');
  });
  const mark = $derived(Math.min(view.shown.w, view.shown.h) / 120);
  let pickingRestart = false;
  async function pickRestart(point: [number, number]): Promise<void> {
    if (!recovering || !compiled || !recovery || machine.operation || pickingRestart) return;
    const choice = restartAt({ moves }, recovery.steps, [point[0] - frame.zero[0], point[1] - frame.zero[1]], 24 * view.mmPerPixel);
    if (!choice) return;
    pickingRestart = true;
    try { await api.recoveryChange({ kind: 'select', ...choice }, recovery.revision); }
    catch (error) { ui.say(explain(error), true); }
    finally { pickingRestart = false; }
  }
</script>

<section class="panel main run-panel">
  <div class="panel-head compact">
    <div class="crumb">
      <strong>{jobName}</strong>
      {#if !displayed && !recovering && draft?.features.only_contours}<span class="run-msg" role="status">{t("Output limited to {0} selected contours",draft.features.only_contours.length)}</span>{/if}
      <span class="run-msg run-material">{material ? `${recipeLabel(material)} · ${laserLabel(material.laser)}` : t("No material")}</span>
      {#if material}<button class="values-toggle" aria-expanded={valuesOpen} onclick={() => (valuesOpen = !valuesOpen)}>{valuesOpen ? t('Hide values') : t('Values')}</button>{/if}
      {#if draft?.calibration}
        <span class="run-msg run-correction">{t("Correction off")}</span>
      {:else if !displayed && draft?.placement.correction_pending}
        <span class="run-msg run-correction">{t("Correction pending position")}</span>
      {/if}
    </div>
    {#if material && valuesOpen}<div class="run-summary"><MaterialSummary source={material} variant="line" /></div>{/if}
  </div>

  {#if compiled?.plan.some((pass) => pass.omitted_cooling > 0)}
    <p class="muted">{t('{0} cooling points skipped within {1} of endpoints.', compiled.plan.reduce((n, pass) => n + pass.omitted_cooling, 0), quantity(0.2, 'mm'))}</p>
  {/if}

  {#if !recovering && !running && !paused}<SheetStrip />{/if}
  <Stage {view} variant="run-canvas" bed={frame.bed} head={frame.head} origin={frame.origin} ontap={pickRestart}>
    {#if sheetBed}
      <path class="stock-reference" d={pathOf(sheetBed, false) + 'Z'} vector-effect="non-scaling-stroke" />
    {:else if draft?.stock_outline.length && (!displayed || !live)}
      <g transform="translate({frame.zero[0]} {frame.zero[1]})">
        <path class="stock-reference" d={pathOf(draft.stock_outline, false) + 'Z'} vector-effect="non-scaling-stroke" />
        {#each draft.stock_cutouts as cutout}<path class="stock-cutout" d={pathOf(cutout, false) + 'Z'} vector-effect="non-scaling-stroke" />{/each}
      </g>
    {/if}
    {#if !live}
      <!-- Everything cut on this sheet so far, grey where it was cut. -->
      {#each doc.sheet_cuts ?? [] as points}<path class="path done" d={pathOf(points, false)} vector-effect="non-scaling-stroke"/>{/each}
    {/if}
    <g transform="translate({frame.zero[0]} {frame.zero[1]})">
    {#each engravingLayers as layer}
      <path class="engrave-area" d={engravingRegions.filter(c => c.layer === layer).map(c => contourPath(c) + 'Z').join(' ')} />
    {/each}
    {#each screenHatch(engravingPaths, view.shownMmPerPixel) as path}
      <path class="engraving-hatch" d={pathOf(path.points, false)} vector-effect="non-scaling-stroke" />
    {/each}
    {#if compiled}
      {#each moves as move, i}
        {@const finished = !ghost && move.pass !== null && (retained ? recovery?.steps[move.pass]?.status === 'completed' : move.pass < done)}
        {#if !(move.pass !== null && engravingPasses.has(move.pass)) && ui.layerShown(finished ? 'done' : move.kind) && (move.kind !== 'travel' || !resumed && (ui.travelMode === 'all' || i === nextTravel))}
          <path
            class="path {move.kind}"
            class:done={finished}
            class:restart-selected={recovering && move.pass !== null && move.pass === current && move.kind !== 'travel'}
            class:skipped={recovering && move.pass !== null && recovery?.steps[move.pass]?.status === 'skipped'}
            class:active={move.pass !== null && move.pass === cutting}
            d={pathOf(move.points, false)}
            vector-effect="non-scaling-stroke"/>
        {/if}
      {/each}
      {#if ui.layerShown('travel')}
        {#each shownResumeTravels as move}
          <path class="path travel" d={pathOf(move.points, false)} vector-effect="non-scaling-stroke" />
        {/each}
      {/if}
      {#if ui.layerShown('done') && !ghost}
        {#each history as points}<path class="path done" d={pathOf(points, false)} vector-effect="non-scaling-stroke" />{/each}
      {/if}
      {#if ui.layerShown('pierce')}
        {#each compiled.pierces as [x, y]}<circle class="mark pierce" cx={x} cy={y} r={mark * 0.6}/>{/each}
      {/if}
    {:else if preview}
      {#each preview.contours as contour}
        {#if !engravingLayers.includes(contour.layer)}
        {#each contour.paths as path}
          <path class="path {path.kind}" d={pathOf(path.points, false)} vector-effect="non-scaling-stroke"/>
        {/each}
        {/if}
      {/each}
    {/if}
    </g>
    {#if restartPosition}
      <g aria-label={recovering ? t('Selected restart') : t('Paused position')}>
        <circle
          cx={restartPosition[0]}
          cy={restartPosition[1]}
          r={mark * 2}
          fill="var(--hold)"
          stroke="var(--ink)"
          vector-effect="non-scaling-stroke" />
        <path
          d="M{restartPosition[0] - mark * 4} {restartPosition[1]}h{mark * 8} M{restartPosition[0]} {restartPosition[1] - mark * 4}v{mark * 8}"
          stroke="var(--ink)"
          vector-effect="non-scaling-stroke" />
      </g>
    {/if}
    {#snippet overlay()}
      <div class="run-float">
        {#if draft && !recovering && !running && !paused}
          <div class="seg">
            <button class:on={!draft.dry_run} disabled={choosingRun || !doc.readiness.compile.ok || !!machine.operation} onclick={() => chooseRun(false)}>{t("Cut")}</button>
            <button class:on={draft.dry_run} disabled={choosingRun || !doc.readiness.compile.ok || !!machine.operation} onclick={() => chooseRun(true)}>{t("Dry run")}</button>
          </div>
        {/if}
        <div class="run-meta">
          <strong>{execution?.frame ? t('Frame') : `${Math.round(pct)}%`}</strong>
          <span>{execution?.frame ? t("Laser off") : t("{0} / {1} passes", done, contours)}</span>
          {#if !execution?.frame}<span>{execution && !recovering && !ghost && program?.state === 'completed' ? t("Done") : eta}</span>{/if}
        </div>
        <span class="float-spacer"></span>
        <RunChip message={choosingRun ? t('Preparing…') : message} gates={statusGates} tone={statusTone} />
      </div>
      <div class="run-layers">
        {#if canRecover && !recoveryEditor}
          <button class="legend-chip recovery-toggle" onclick={() => showRecovery = !showRecovery}>
            {recovering ? t("Back to controls") : t("Adjust restart…")}
          </button>
        {/if}
        {#if recovering && !showLayers}
          <span class="recovery-key"><i></i>{t("Selected restart")}</span>
          <span class="recovery-key finished-key"><i></i>{t("Completed")}</span>
          <button class="legend-chip" onclick={() => showLayers = true}>{t("Display layers…")}</button>
        {:else if layersOpen || recovering}
          {#each LAYERS as [layer, label]}
            <button class="legend-chip" class:off={!ui.layerShown(layer)} onclick={() => ui.toggleLayer(layer)}>
              <svg class="sample" viewBox="0 0 36 12" aria-hidden="true">
                {#if layer === 'pierce'}<circle class="mark pierce" cx="18" cy="6" r="3"/>{:else}<path class="path {layer}" d="M2 6H34"/>{/if}
              </svg>
              {t(label)}
            </button>
          {/each}
          {#if recovering}<button class="legend-chip" onclick={() => showLayers = false}>{t("Done")}</button>
          {:else}<button class="legend-chip" onclick={() => (layersOpen = false)}>{t("Hide layers")}</button>{/if}
        {:else}
          <button class="legend-chip" onclick={() => (layersOpen = true)}>{t("Layers…")}</button>
        {/if}
        <span class="spacer"></span>
        {#if !recovering || showLayers}
          <div class="seg small">
            <button class:on={ui.travelMode === 'next'} onclick={() => ui.setTravelMode('next')}>{t("Next move")}</button>
            <button class:on={ui.travelMode === 'all'} onclick={() => ui.setTravelMode('all')}>{t("All moves")}</button>
          </div>
        {/if}
      </div>
      <div class="canvas-zoom">
        <button onclick={fit} title={t("Fit job")}><i class="ic ic-fit"></i></button>
        <button onclick={() => view.zoom(1.25)} title={t("Zoom in")}><i class="ic ic-plus"></i></button>
        <button onclick={() => view.zoom(0.8)} title={t("Zoom out")}><i class="ic ic-minus"></i></button>
        <span class="zoom-percent">{view.percent}%</span>
      </div>
    {/snippet}
  </Stage>

  {#if doc.completed_sheet && !running && !recovering}
    <div class="sheet-complete">
      <span><strong>{t("Sheet complete")}</strong><small>{t("Inspect the parts and remaining material.")}</small></span>
      <button class="btn btn-ghost" onclick={() => remnant = doc.completed_sheet}>{t("Save remaining sheet")}</button>
    </div>
  {/if}
  {#if !recovering}
  <RunControls onaction={act} busy={reviewing} showStop={!compact} explain={false} />
  {/if}
</section>

{#if !compact || recovering}
  {#if recovering}<Recovery onresume={() => act('resume')} {reviewing} />{:else}<RunSide />{/if}
{/if}
{#if remnant}<RemnantInspector id={remnant} onclose={() => remnant = null} />{/if}
{#if preflight}<FlightChecklist initial={preflight} onclose={() => (preflight = null)} />{/if}

<style>
.recovery-toggle { min-height:44px; }
.panel-head.compact { display:grid; grid-template-columns:auto minmax(0,1fr); gap:5px 14px; min-height:66px; padding:9px 12px; }
.crumb { grid-column:1 / -1; min-width:0; }
.crumb > strong { flex:none; max-width:40%; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.run-material { flex:1; }
.run-summary { grid-column:1 / -1; min-width:0; }
.run-correction { flex:none; }
.run-meta { white-space:nowrap; gap:10px; align-items:center; }
.stock-reference { fill:var(--accent); fill-opacity:.035; stroke:var(--accent); stroke-width:1; }
.stock-cutout { fill:var(--ink-3); fill-opacity:.2; stroke:var(--ink-3); stroke-width:1; }
.path.skipped { opacity:0.25; stroke-dasharray:5 5; } .path.restart-selected { stroke:var(--hold); stroke-width:3; opacity:1; }
.sheet-complete { display:flex; align-items:center; justify-content:space-between; gap:20px; padding:14px 22px; border-top:1px solid var(--line); }
.sheet-complete strong { font-size:var(--t-base); }
.sheet-complete small { display:block; margin-top:5px; color:var(--ink-3); font-size:var(--t-sm); }
.sheet-complete button { min-height:48px; }
.recovery-key { display:flex; align-items:center; gap:8px; font-size:var(--t-sm); color:var(--ink-3); }
.recovery-key i { width:22px; height:3px; background:var(--hold); }
.finished-key i { background:var(--ink-3); opacity:.45; }
.run-layers { position:absolute; left:14px; bottom:14px; display:flex; flex-wrap:wrap; gap:6px; align-items:center; max-width:calc(100% - 260px); }
.run-layers .seg, .run-layers .legend-chip { background:var(--panel); }
.run-layers .spacer { display:none; }
.run-float .run-meta { min-height:52px; padding:0 12px; border:1px solid var(--line); border-radius:12px; background:var(--panel); }
.float-spacer { flex:1; }
.run-float { position:absolute; left:14px; right:14px; top:14px; display:flex; flex-wrap:wrap; gap:8px; align-items:center; }
.run-float .seg { background:var(--panel); }
.zoom-percent { display:inline-flex; align-items:center; padding:0 8px; font-size:var(--t-sm); color:var(--ink-3); font-variant-numeric:tabular-nums; }
.values-toggle { flex:none; min-height:44px; min-width:44px; padding:0 10px; border:0; background:transparent; color:var(--accent); font:inherit; font-size:var(--t-sm); cursor:pointer; }
</style>
