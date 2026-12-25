<script lang="ts">
  import { t as tl } from '../i18n/index';
  import { t } from '../i18n/index';

  import { api } from '../api/client';
  import { access } from '../lib/access.svelte';
  import { server } from '../stores/server.svelte';
  import { ui, type FeatureId } from '../stores/ui.svelte';
  import { preflightLabel, saveJob, saveLabel } from '../lib/save-job';
  import { laserLabel, recipeLabel, size } from '../lib/format';
  import { jobLabel } from '../lib/coupon-labels';
  import { calibratedLabel } from '../lib/recipe-choice';
  import SetupHint from '../components/SetupHint.svelte';
  import LayerSheet from '../routes/setup/LayerSheet.svelte';
  import { LEADOUT, TOOLS, isOn, stateOf } from '../lib/features';
  import Preview from './Preview.svelte';
  import Modal from '../components/Modal.svelte';
  import PreflightEditor from '../components/PreflightEditor.svelte';
  import { onlyPart } from '../lib/job-parts';
  import AddParts from '../components/AddParts.svelte';
  import CreateText from '../components/CreateText.svelte';
  import MaterialSummary from '../components/MaterialSummary.svelte';
  import { withBusy } from '../lib/busy';
  import { frameOf } from '../lib/frame';
  import { cutLines, outsizeOf } from '../lib/sections';

  let { edit }: { edit: (tool:FeatureId | 'leadout' | 'nest' | 'sections' | 'layout') => void } = $props();
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);
  const part = $derived(onlyPart(draft, doc.library.parts));
  const job = $derived(doc.library.jobs.find(j => j.id === draft?.job));
  const outline = $derived(cutLines(draft) ?? part?.outline ?? []);
  const active = $derived(draft ? TOOLS.filter(t => t.optional && isOn(draft.features,t.id)).length : 0);
  const outsize = $derived(outsizeOf(server.canvasDraft?.preview, frameOf(doc).bed));
  let busy = $state(false);
  let material = $state(false);
  let search = $state('');
  let tools = $state(false);
  let preflight = $state(false);
  let adding = $state(false);
  let texting = $state(false);
  const blocked = $derived(!access.canControl || busy || !!doc.machine.operation || !server.link);
  const recipes = $derived(doc.library.recipes
    .filter(r => recipeLabel(r).toLocaleLowerCase().includes(search.toLocaleLowerCase()))
    .sort((a,b) => Number(b.laser === doc.mode) - Number(a.laser === doc.mode)
      || Number(b.favourite) - Number(a.favourite)
      || a.name.localeCompare(b.name)));
  const materialName = $derived(draft?.recipe ? recipeLabel(draft.recipe) : t('Choose a material'));
  const partsHint = $derived(
    draft?.parts.length === 1 ? t('1 part · Add more to cut them together') : t('{0} parts side by side · Add more', draft?.parts.length),
  );
  async function perform(action: () => Promise<unknown>): Promise<void> {
    if (blocked) return;
    await withBusy((b) => (busy = b), action);
  }
  /** On to the machine, ready to cut; a dry run is chosen there. */
  function toMachine(): void {
    void perform(async () => {
      if (draft?.dry_run) await api.compile(false);
      ui.tab = 'run';
    });
  }
  const save = () => { if (draft) saveJob(draft, job, (action) => void perform(action)); };
  function pickRecipe(id: string): void {
    void perform(async () => {
      await api.setRecipe(id);
      const used = server.doc?.library.recipes.find((r) => r.id === id);
      if (used) ui.recipeUsed(used.key);
      material = false;
    });
  }
  function openTool(tool: FeatureId | 'leadout' | 'nest' | 'sections'): void {
    tools = false;
    edit(tool);
  }
</script>

{#if ui.layerSheet && draft}{#key ui.layerSheet}<LayerSheet name={ui.layerSheet} onclose={() => (ui.layerSheet = null)} />{/key}{/if}

<div class="phone-run phone-setup-home">
  <div class="phone-run-scroll">
    <div class="phone-page-title"><h1>{t("Setup")}</h1></div>
    {#if draft}
      <section class="phone-job-card">
        <div class="phone-job-heading"><div><h2>{jobLabel(job?.name ?? draft.name) || t('Current job')}</h2></div></div>
        <Preview {outline} />
        <div class="phone-job-spec">
          <span>{size(draft.preview?.bounds ?? part?.bounds ?? null)}</span>
          <button class="phone-text-action" disabled={blocked} onclick={() => edit('layout')}>{tl("Edit layout")}</button>
        </div>
      </section>
      <button class="phone-material" disabled={blocked} onclick={() => material = true}>
        <i class="ic ic-layers"></i>
        <span>
          <small>{tl("Material")}</small><strong>{materialName}</strong>
        </span>
        <i class="ic ic-arrow-right"></i>
      </button>
      <div class="phone-action-list phone-setup-options">
        {#if outsize || draft.sections}<button disabled={blocked} onclick={() => edit('sections')}>
          <span>{t("Large format")}<small>{draft.sections ? t('{0} sections', draft.sections.sections.length) : t('Larger than the table')}</small></span><i class="ic ic-arrow-right"></i>
        </button>{/if}
        <button disabled={blocked} onclick={() => adding = true}>
          <span>{t("Parts")}<small>{partsHint}</small></span><i class="ic ic-plus"></i>
        </button>
        <button disabled={blocked} onclick={() => texting = true}>
          <span>{t("Add text")}<small>{tl("Letters welded into cutting outlines")}</small></span><i class="ic ic-plus"></i>
        </button>
        <button disabled={blocked} onclick={() => tools = true}>
          <span>{tl("Machining")}<small>{active ? t("{0} tools on", active) : t('Default settings')}</small></span><i class="ic ic-arrow-right"></i>
        </button>
        <button disabled={blocked} onclick={() => preflight = true}>
          <span>{tl("Preflight")}<small>{draft ? preflightLabel(draft) : ''}</small></span><i class="ic ic-arrow-right"></i>
        </button>
      </div>
    {:else}
      <div class="phone-empty">
        <i class="ic ic-folder"></i>
        <h2>{tl("No part open")}</h2>
        <p>{t("Choose a part or saved job to set up, or start from text.")}</p>
        <button class="phone-primary" onclick={() => ui.tab = 'parts'}>{tl("Go to Parts")}</button>
        <button class="phone-text-action" onclick={() => texting = true}>{t("Add text")}</button>
      </div>
    {/if}
  </div>
  {#if draft}<div class="phone-run-footer">
    <SetupHint disabled={blocked} onstep={(step) => { if (step.kind === 'part') adding = true; else if (step.kind === 'layer') ui.layerSheet = step.layer!; else if (step.kind === 'save') save(); else if (step.kind === 'large') edit('sections'); else material = true; }} />
    <div class="phone-secondary-actions">
      <button class="btn btn-ghost" disabled={blocked || !draft.recipe} onclick={save}>{saveLabel(draft)}</button>
    </div>
    <button class="phone-primary" disabled={blocked || !doc.readiness.compile.ok} onclick={toMachine}>
      {busy ? t('Preparing…') : t('Go to Run')}<i class="ic ic-arrow-right"></i>
    </button>
  </div>{/if}
</div>

{#if material}<Modal title={tl("Material")} onclose={() => material = false}>
  <div class="phone-material-picker">
    <input type="search" aria-label={tl("Search materials")} placeholder={tl("Search materials")} bind:value={search} />
    {#each recipes as recipe}
      <button disabled={busy} onclick={() => pickRecipe(recipe.id)}>
        <strong>{recipeLabel(recipe)}</strong>
        {#if calibratedLabel(recipe)}<small>{calibratedLabel(recipe)}</small>{/if}
        <small>{laserLabel(recipe.laser)}</small>
        <MaterialSummary source={recipe} variant="line" />
      </button>
    {:else}
      <p>{tl("No matching materials.")}</p>
    {/each}
  </div>
</Modal>{/if}
{#if tools}<Modal title={tl("Machining")} onclose={() => tools = false}>
  <div class="phone-action-list">
    {#each [TOOLS[0]!, LEADOUT, ...TOOLS.slice(1)] as tool}
      <button onclick={() => openTool(tool.id as FeatureId | 'leadout')}>
        <span>{t(tool.name)}<small>{draft ? stateOf(draft.features,tool.id) : ''}</small></span><i class="ic ic-arrow-right"></i>
      </button>
    {/each}
    <button onclick={() => openTool('nest')}>{t("Nest parts")}<i class="ic ic-arrow-right"></i></button>
    <button onclick={() => openTool('sections')}>
      <span>{t("Large format")}<small>{draft?.sections ? t('{0} sections', draft.sections.sections.length) : t('For work longer than the table')}</small></span><i class="ic ic-arrow-right"></i>
    </button>
  </div>
</Modal>{/if}
{#if preflight}<PreflightEditor scope="job" onclose={() => preflight = false} />{/if}
{#if adding}<AddParts onclose={() => adding = false} />{/if}
{#if texting}<CreateText onclose={() => texting = false} />{/if}
