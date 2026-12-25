<script lang="ts">
  import { materialLabel } from '../../lib/materials';
  import { t as tl } from '../../i18n/index';
  import { t } from '../../i18n/index';

  import { beginProject, editPart } from '../../lib/sketch-workflow';
  import { displayNumber, quantity, unitLabel } from '../../lib/units.svelte';
  import MaterialSheet from './MaterialSheet.svelte';
  import MaterialSummary from '../../components/MaterialSummary.svelte';
  import PreflightEditor from '../../components/PreflightEditor.svelte';
  import { pictureOf } from '../../lib/materials';
  import { api } from '../../api/client';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { explain, laserLabel, plural, recipeLabel, seconds } from '../../lib/format';
  import { jobLabel } from '../../lib/coupon-labels';
  import { preflightLabel, saveJob, saveLabel } from '../../lib/save-job';
  import { numbered } from '../../lib/job-parts';
  import ContourPanel from './ContourPanel.svelte';
  import LayerOrder from './LayerOrder.svelte';
  import AddParts from '../../components/AddParts.svelte';
  import Menu from '../../components/Menu.svelte';
  import SketchSwitch from '../../components/SketchSwitch.svelte';
  import { featureEdits } from '../../stores/feature-edits';
  import { gasLabel } from '../../lib/gas-names';
  import type { ContourTool } from '../../lib/contour-view';
  import { orderRows } from '../../lib/order-tree';
  import { checklistOn } from '../../lib/checklist-toggle';
  import type { Twins } from '../../lib/same-contours';
  import CreateText from '../../components/CreateText.svelte';
  import SetupHint from '../../components/SetupHint.svelte';
  import type { SetupStep } from '../../lib/setup-step';
  import CostCard from '../../components/CostCard.svelte';
  import { frameOf } from '../../lib/frame';
  import { outsizeOf } from '../../lib/sections';
  import { cutLength } from '../../lib/cut-length';

  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft!);
  const recipe = $derived(draft.recipe);
  let { selected, picked, twins, onselectpart, onmanualcut, ontool, onlimit, onclear, onwhole }: {
    /** The contours chosen on the drawing, as whole parts or one by one. */
    selected: number[];
    /** Those taken one by one: the panel is about them until they are left. */
    picked: number[];
    twins: Twins;
    /** Selects a part's shapes on the drawing. */
    onselectpart: (first: number, count: number) => void;
    onmanualcut: () => void;
    ontool: (tool: ContourTool) => void;
    onlimit: (only: boolean) => void;
    onclear: () => void;
    onwhole: () => void;
  } = $props();
  const nameOf = (id: string) => jobLabel(doc.library.parts.find((p) => p.id === id)?.name ?? t('Missing part'));
  let adding = $state(false);
  let texting = $state(false);
  const job = $derived(doc.library.jobs.find((j) => j.id === draft.job) ?? null);

  /** The note beside a part in the list: whether it is on this sheet, and how many copies or paths. */
  function partNote(here: number, copies: number): string {
    if (!here) return t('Not on this sheet');
    return copies > 1 ? `${copies}×` : plural(here, 'path');
  }

  /** The job's one layer. With more, the material here is the whole job's
   *  and the list below says which layer runs with something else. */
  const only = $derived(draft.layers.length === 1 ? draft.layers[0]! : null);
  const shown = $derived(only?.recipe ?? recipe);
  let sheet = $state(false);
  let checklist = $state(false);
  /** Whether jobs are checked before the start; without that, the card is only in the way. */
  let checks = $state(false);
  $effect(() => {
    void doc.preflight_revision;
    api.preflightPreferences().then((defaults) => (checks = checklistOn(defaults, 'preflight'))).catch(() => {});
  });

  async function run(action: () => Promise<unknown>, then?: () => void): Promise<void> {
    try { await action(); then?.(); } catch (error) { ui.say(explain(error), true); }
  }

  function follow(step: SetupStep): void {
    if (step.kind === 'part') adding = true;
    else if (step.kind === 'layer') ui.layerSheet = step.layer!;
    else if (step.kind === 'save') save();
    else if (step.kind === 'large') ui.setupPanel = 'sections';
    else sheet = true;
  }

  /** Longer than the table and not divided: the tool for it is offered. */
  const outsize = $derived(draft.sections ? null : outsizeOf(server.canvasDraft?.preview, frameOf(doc).bed));

  /** A job cut in sections takes the time of all of them, whichever is up. */
  const whole = $derived(draft.compiled?.whole ?? null);
  /** Until that is worked out the preview has only the section that is up. */
  const planned = $derived((draft.sections?.sections.length ?? 0) > 1 ? null : cutLength(draft));

  const save = () => saveJob(draft, job, (action) => void run(action));

  /** On to the machine, ready to cut; a dry run is chosen there. */
  const toMachine = () => run(async () => { if (draft.dry_run) await api.compile(false); }, () => { ui.tab = 'run'; });
  /** How many times every contour is cut, for this job only. */
  const passes = $derived(featureEdits.value(draft).passes ?? 1);
  function setPasses(n: number): void {
    const next = Math.max(1, Math.min(10, n));
    featureEdits.change((f) => { f.passes = next > 1 ? next : undefined; }).catch((error) => ui.say(explain(error), true));
  }
</script>

<SketchSwitch {selected} />
<div class="job-scroll">
{#if draft.features.only_contours}
  <div class="card2 compact needs">
    <div class="info-row">
      <span><strong>{tl('Only {0} cut', plural(orderRows(draft.preview).length || draft.features.only_contours.length, 'contour'))}</strong><small>{tl("In its place on the sheet. The rest is not cut.")}</small></span>
      <button class="btn btn-soft" disabled={featureEdits.busy} onclick={() => onlimit(false)}>{tl("Cut everything")}</button>
    </div>
  </div>
{/if}
{#if outsize}
  <div class="card2 compact needs">
    <div class="info-row">
      <span><strong>{tl("Larger than the table")}</strong><small>{outsize === 'too-wide' ? tl("In both directions: it cannot be divided either.") : outsize === 'turned' ? tl("Turned by 90° it fits.") : numbered(draft) ? tl("Save the sheets, then Large format divides each.") : tl("Large format cuts it in sections.")}</small></span>
      {#if !numbered(draft) || outsize === 'too-wide' || outsize === 'turned'}<button class="btn btn-soft" onclick={() => (ui.setupPanel = 'sections')}>{tl("Large format")}</button>{/if}
    </div>
  </div>
{/if}
{#if picked.length}
  <ContourPanel contours={picked} {twins} {ontool} {onlimit} {onclear} {onwhole} />
{:else}
{#if selected.length && selected.length < draft.placed.length && !draft.features.only_contours}
  <div class="card2 compact rows">
    <div class="info-row">
      <span><strong>{tl('Selection ({0})', selected.length)}</strong></span>
      <button class="btn btn-ghost" disabled={featureEdits.busy} onclick={() => onlimit(true)}>{tl("Cut only the selection")}</button>
    </div>
  </div>
{/if}
<div class="card2 compact">
  <div class="card2-head">
    <div><h3>{t("Parts")}</h3>{#if draft.parts.length > 1}<span class="muted">{plural(draft.parts.length, 'part')}</span>{/if}</div>
    <Menu label={t("Add")} icon="ic-plus" items={[
      { label: t("Add parts"), icon: 'ic-layers', run: () => (adding = true) },
      { label: t("Add sketch"), icon: 'ic-plus', run: () => beginProject('add') },
      { label: t("Add text"), icon: 'ic-tool-engrave', run: () => (texting = true) },
      { label: t("Manual separation cut"), icon: 'ic-frame', line: true, run: onmanualcut },
    ]} />
  </div>
  <ul class="job-parts">
    {#each draft.parts as part (part.id)}
      {@const here = draft.placed.filter((p) => p.source >= part.first && p.source < part.first + part.contours).length}
      {@const copies = Math.max(1, Math.round(here / Math.max(1, part.contours)))}
      <li>
        <button class="job-part" title={t("Select on the drawing")} disabled={!here} onclick={() => onselectpart(part.first, part.contours)}>
          <span>{nameOf(part.id)}</span>
          <small>{partNote(here, copies)}</small>
        </button>
        {#if draft.parts.length > 1}<button class="btn btn-ghost icon-only" title={t("Edit in sketch")} aria-label={t("Edit {0} in the sketch", nameOf(part.id))} onclick={() => editPart(part.id)}><i class="ic ic-edit"></i></button>{/if}
      </li>
    {/each}
  </ul>
  {#if draft.parts.length > 1}<p class="muted">{tl("Delete a part's shapes on the drawing to take it out of the job.")}</p>{/if}
</div>

<div class="card2 compact" class:needs={!shown}>
  <button class="mat-row" onclick={() => (sheet = true)}>
    {#if shown}
      {@const art = pictureOf(shown.name, shown.photo)}
      {#if art}<img class="swatch" src={art} alt="">{:else}<span class="swatch" style="background:var(--panel-2)"></span>{/if}
      <span class="mat-text">
        <strong>{materialLabel(shown.name)}</strong>
        <small>{quantity(shown.thickness_mm, 'mm')} · {gasLabel(shown.gas)} · {laserLabel(shown.laser)}</small>
      </span>
    {:else}
      <span class="swatch" style="background:var(--warn-soft)"></span>
      <span class="mat-text"><strong class="warn-text">{t("Choose a material")}</strong><small>{tl("Required before running")}</small></span>
    {/if}
    <span class="link">{t("Change")}</span>
  </button>
  {#if shown}<MaterialSummary source={shown} variant="compact" />{/if}
  {#if only?.joined.length}
    <!-- Its own layers again: the list with the cutting order comes back with them. -->
    <div class="info-row">
      <span><small title={only.joined.join(', ')}>{tl("Layers put together: {0}", only.joined.join(', '))}</small></span>
      <button class="link" onclick={() => run(() => api.changeLayers({ kind: 'split' }))}>{tl("Take apart")}</button>
    </div>
  {/if}
  <!-- Passes: every contour cut this many times, the later ones in the kerf without piercing. -->
  <div class="passes" role="group" aria-label={tl("Cutting passes")}>
    <span><strong>{tl("Cutting passes")}</strong><small>{passes > 1 ? tl("Each contour {0}×, pierced once", passes) : tl("Each contour once")}</small></span>
    <button class="btn btn-ghost" aria-label={tl("Fewer passes")} disabled={passes <= 1} onclick={() => setPasses(passes - 1)}>−</button>
    <b>{passes}</b>
    <button class="btn btn-ghost" aria-label={tl("More passes")} disabled={passes >= 10} onclick={() => setPasses(passes + 1)}>+</button>
  </div>
</div>

{#if draft.layers.length > 1}<LayerOrder />{/if}

{#if draft.calibration}<p class="correction-status">{tl("Correction off")}</p>{:else if draft.correction}<p class="correction-status">{tl("Matrix correction")}</p>{/if}

{#if checks || draft.preflight.kind === 'custom'}
  <div class="card2 compact rows">
    <div class="info-row">
      <span><strong>{tl("Preflight")}</strong><small>{preflightLabel(draft)}</small></span>
      <button class="btn btn-ghost" onclick={() => (checklist = true)}>{t("Edit")}</button>
    </div>
  </div>
{/if}

<div class="stats">
  <div><b>{displayNumber(whole?.usage.cut ?? planned, 'mm', 0)}</b><span>{tl('{0} cut', unitLabel('mm'))}</span></div>
  <div><b>{draft.compiled ? whole?.usage.pierces ?? draft.compiled.pierces.length : '—'}</b><span>{tl("pierces")}</span></div>
  <div><b>{draft.compiled ? seconds(whole?.seconds ?? draft.compiled.seconds) : '—'}</b><span>{tl("est. time")}</span></div>
</div>
{#if draft.compiled?.plan.some((pass) => pass.omitted_cooling > 0)}
  <p class="muted">{tl('{0} cooling points skipped within {1} of endpoints.', draft.compiled.plan.reduce((n, pass) => n + pass.omitted_cooling, 0), quantity(0.2, 'mm'))}</p>
{/if}
{#if draft.compiled}<CostCard />{/if}
{/if}
</div>

<div class="job-foot">
  <div class="next"><SetupHint onstep={follow} /></div>
  <button class="btn btn-ghost xl" onclick={save} disabled={!recipe}>{saveLabel(draft)}</button>
  <button class="btn xl {draft.error && draft.error !== 'preparing geometry' ? 'btn-ghost' : 'btn-primary'}" onclick={toMachine} disabled={!doc.readiness.compile.ok} title={doc.readiness.compile.reason ?? ''}>{tl("Go to Run →")}</button>
</div>

{#if sheet}<MaterialSheet layer={only?.name ?? null} onclose={() => (sheet = false)} />{/if}
{#if adding}<AddParts onclose={() => (adding = false)} />{/if}
{#if texting}<CreateText onclose={() => (texting = false)} />{/if}
{#if checklist}<PreflightEditor scope="job" onclose={() => (checklist = false)} />{/if}

<style>
  .passes { display:flex; align-items:center; gap:8px; }
  .passes > span { flex:1; display:flex; flex-direction:column; }
  .passes small { color:var(--ink-3); }
  .passes b { min-width:2ch; text-align:center; font-size:var(--t-lg); }
  .passes .btn { min-width:44px; min-height:44px; font-size:var(--t-lg); }
  /* The cards scroll on a short screen; saving and Go to Run stay in reach. */
  .job-parts li { display:flex; gap:6px; }
  .job-scroll { flex:1; min-height:0; overflow-y:auto; overflow-x:hidden; overscroll-behavior:contain; display:flex; flex-direction:column; gap:8px; margin:-2px; padding:2px; }
  .job-foot { flex-shrink:0; display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1.35fr); gap:8px; }
  .next { grid-column:1 / -1; min-width:0; }
  .job-foot .btn { min-width:0; padding:0 10px; white-space:normal; line-height:1.15; }
  .correction-status { padding:10px 12px; font-size:var(--t-sm); color:var(--ink-3); border-left:2px solid var(--accent); }
  .job-parts { list-style:none; margin:0; padding:0; display:grid; grid-template-columns:minmax(0,1fr); gap:6px; max-height:220px; overflow-y:auto; }
  .job-part {
    flex:1; min-width:0; min-height:48px; display:flex; align-items:center; justify-content:space-between; gap:12px; padding:8px 12px;
    border:1px solid var(--line); border-radius:10px; background:var(--panel-2); color:var(--ink); text-align:left; cursor:pointer;
  }
  .job-part span { font-weight:600; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .job-part small { flex:none; color:var(--ink-3); font-size:var(--t-sm); }
  .compact { min-width:0; padding:10px 12px; gap:8px; }
  .mat-row { display:flex; align-items:center; gap:12px; min-height:52px; padding:0; border:0; background:transparent; color:var(--ink); font:inherit; text-align:left; cursor:pointer; }
  .mat-row .swatch { flex:none; width:40px; height:40px; border-radius:8px; object-fit:cover; }
  .mat-text { flex:1; min-width:0; display:grid; gap:2px; }
  .mat-text strong { font-size:var(--t-base); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .mat-text small { font-size:var(--t-sm); color:var(--ink-3); }
  .rows { gap:0; padding-top:4px; padding-bottom:4px; }
  .info-row { display:flex; align-items:center; justify-content:space-between; gap:10px; min-height:44px; }
  .info-row > span { flex:1; display:grid; gap:2px; min-width:0; }
  .info-row strong { font-size:var(--t-base); }
  .info-row small { font-size:var(--t-sm); color:var(--ink-3); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .info-row .btn { min-height:44px; }
  .needs .info-row small { white-space:normal; }
  .compact.needs { border-color:var(--warn); }
</style>
