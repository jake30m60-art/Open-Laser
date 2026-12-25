<script lang="ts">
  // The calibration assistant: choose the tests for a recipe, then each in
  // turn: place the pattern, cut it, judge it here. Every result taken over
  // is saved at once in a calibrated copy; the recipe itself stays as it is.
  import Modal from './Modal.svelte';
  import CutEvaluation, { forgetRatings, ratingsKey } from '../routes/materials/CutEvaluation.svelte';
  import { t } from '../i18n/index';
  import { api } from '../api/client';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { explain } from '../lib/format';
  import { materialLabel } from '../lib/materials';
  import type { CutCouponKind, CutRunView } from '../api';

  const NAMES: Record<CutCouponKind, string> = {
    focus: t('Focus test'), base: t('Base test'), pierce: t('Pierce test'),
    cleaning: t('Cleaning: height and power'), cleaning_spiral: t('Cleaning: radius and spirals'), rings: t('Ring test'),
  };
  const HELP: Record<CutCouponKind, string> = {
    focus: t("Strips at the recipe's speed and power: focus across in five steps, set by hand before each column, cut height up in five steps. Run it first: every other test builds on the focus."),
    base: t("Strips at the recipe's speed: duty and peak power from ×1.2 to ×0.8. Gives the burr-free setting for straight cuts."),
    pierce: t('A pierce and a short cut each. Thin plate: pierce time against duty. Thick plate, judged by laser power and material: strategies from preheating to one short stage. Smooth piercing: height against duty.'),
    cleaning: t('Residue cleaning after the pierce: height against power. Run it after the pierce test.'),
    cleaning_spiral: t('Radius against spiral turns, the last column without cleaning for comparison. Run it after the height test.'),
    rings: t("Five sets of rings: speed from 15 to 100 %, energy per mm from ×1.3 to ×0.5, never under the recipe's minimum duty. Gives the duty curve for corners and small contours. Ring sizes follow the machine's acceleration; a recipe too fast for rings on a remnant gets straight strips instead."),
  };

  const run = $derived(server.doc?.calibration_run ?? null);
  const recipeId = $derived(run?.source ?? ui.calibrationRecipe);
  const recipe = $derived(server.doc?.library.recipes.find((r) => r.id === recipeId) ?? null);
  let choices = $state<CutCouponKind[]>([]);
  let chosen = $state<CutCouponKind[]>([]);
  let busy = $state(false);
  let evaluating = $state(false);
  let finished = $state(false);
  let coupon = $state<CutRunView | null>(null);

  // The tests the recipe allows, all ticked, before a run starts.
  $effect(() => {
    const id = ui.calibrationRecipe;
    if (run || !id) return;
    let live = true;
    api.calibrationChoices(id)
      .then((c) => { if (live) { choices = c; chosen = [...c]; } })
      .catch((e) => ui.say(explain(e), true));
    return () => { live = false; };
  });
  // The pattern of the current step, fetched again whenever the job changes.
  $effect(() => {
    const current = run;
    void server.doc?.draft_revision;
    if (!current) { coupon = null; evaluating = false; return; }
    let live = true;
    api.cutRun()
      .then((r) => { if (live) coupon = r && r.recipe === current.working && r.kind === current.steps[current.step] ? r : null; })
      .catch(() => { if (live) coupon = null; });
    return () => { live = false; };
  });

  /** "Column 2 of 5: set the focus to -1 mm", while a focus test is under way. */
  const focusStep = $derived.by((): string | null => {
    const f = coupon?.focus;
    if (!f) return null;
    const mm = (v: number) => String(Math.round(v * 100) / 100);
    return f.column < f.values.length
      ? t('Focus test: column {0} of {1} next. Leave the sheet, park the head, set the focus to {2} mm, then Start.', f.column + 1, f.values.length, mm(f.values[f.column]!))
      : t('Focus test: all columns cut. Judge the strips.');
  });

  function close(): void {
    ui.calibrationOpen = false;
    if (finished) { finished = false; ui.calibrationRecipe = null; }
  }
  function toggle(kind: CutCouponKind): void {
    chosen = chosen.includes(kind) ? chosen.filter((k) => k !== kind) : [...chosen, kind];
  }
  async function act(work: () => Promise<void>): Promise<void> {
    busy = true;
    try { await work(); } catch (e) { ui.say(explain(e), true); } finally { busy = false; }
  }
  const start = () => act(async () => {
    if (!recipeId) return;
    finished = false;
    forgetRatings();
    await api.startCalibration(recipeId, chosen);
  });
  function place(): void {
    ui.setupPanel = null;
    ui.tab = 'setup';
    ui.calibrationOpen = false;
  }
  const skip = () => act(async () => {
    const reply = await api.nextCalibration({});
    if (!reply.more) finished = true;
  });
  const end = () => act(async () => {
    const kept = run?.copy != null;
    await api.cancelCalibration();
    ui.say(kept
      ? t('Calibration ended. The calibrated copy keeps the results so far; it is in the Calibrated tab.')
      : t('Calibration ended.'));
    ui.calibrationRecipe = null;
    ui.calibrationOpen = false;
  });
  function judged(more: boolean): void {
    evaluating = false;
    if (!more) finished = true;
  }
</script>

<Modal title={t('Calibration assistant')} wide onclose={close}>
  <div class="wizard">
    {#if evaluating && coupon}
      <button class="btn btn-ghost back" onclick={() => (evaluating = false)}><i class="ic ic-arrow-left"></i>{t('Back')}</button>
      <!-- Every coupon has judgements of its own. -->
      {#key ratingsKey(coupon)}<CutEvaluation run={coupon} last={!!run && run.step + 1 >= run.steps.length} onnext={judged} />{/key}
    {:else if finished}
      <div class="notice info">{t('Calibration finished: the recipe is in the Calibrated tab.')}</div>
      <button class="btn btn-primary" onclick={close}>{t('Close')}</button>
    {:else if run}
      <p><strong>{recipe ? materialLabel(recipe.name) : ''}</strong>{recipe ? ` · ${recipe.thickness_mm} mm` : ''}</p>
      <p class="muted">{run.copy ? t('Results so far are saved in a calibrated copy.') : t('No result taken over yet: the calibrated copy is made with the first.')}</p>
      <ol class="steps">
        {#each run.steps as kind, i (kind)}
          <li class:done={i < run.step} class:now={i === run.step}>{NAMES[kind]}</li>
        {/each}
      </ol>
      <div class="current">
        <strong>{t('Step {0} of {1}: {2}', run.step + 1, run.steps.length, NAMES[run.steps[run.step]!])}</strong>
        <span class="muted">{HELP[run.steps[run.step]!]}</span>
      </div>
      {#if focusStep}<div class="notice info">{focusStep}</div>{/if}
      <p class="muted">{t('Lay a remnant on the table, place the pattern on it in Setup and cut it on the machine; then judge it here.')}</p>
      <div class="actions">
        <button class="btn btn-primary" disabled={busy} onclick={place}>{t('Place the test pattern')}</button>
        <button class="btn btn-primary" disabled={busy || !coupon} onclick={() => (evaluating = true)}>{t('Judge')}</button>
        <button class="btn btn-ghost" disabled={busy} onclick={skip}>{t('Skip this test')}</button>
        <button class="btn btn-ghost" disabled={busy} onclick={end}>{t('End calibration')}</button>
      </div>
    {:else if recipe}
      <p><strong>{materialLabel(recipe.name)}</strong> · {recipe.thickness_mm} mm</p>
      <p class="muted">{t('Choose the tests. Every result judged and taken over is saved at once in a calibrated copy of this recipe; the recipe itself stays as it is.')}</p>
      <div class="choices">
        {#each choices as kind (kind)}
          <label class="choice" class:on={chosen.includes(kind)}>
            <input type="checkbox" checked={chosen.includes(kind)} onchange={() => toggle(kind)} />
            <span><strong>{NAMES[kind]}</strong><span class="muted">{HELP[kind]}</span></span>
          </label>
        {/each}
      </div>
      <p class="muted">{t('Each test cut stops just short of its start and stays in the coupon; the outline is cut last and frees the whole coupon. Gas and nozzle stay as in the recipe; only the focus test changes the focus.')}</p>
      <button class="btn btn-primary" disabled={busy || chosen.length === 0} onclick={start}>{t('Start calibration')}</button>
    {:else}
      <p class="muted">{t('Choose a recipe in the material library and press Calibrate cutting.')}</p>
    {/if}
  </div>
</Modal>

<style>
  .wizard { display: flex; flex-direction: column; gap: 12px; }
  .back { align-self: flex-start; }
  .steps { margin: 0; padding-left: 20px; display: flex; flex-direction: column; gap: 4px; }
  .steps li { color: var(--ink-3); }
  .steps li.done { text-decoration: line-through; }
  .steps li.now { color: var(--ink); font-weight: 600; }
  .current { display: flex; flex-direction: column; gap: 4px; padding: 12px; border: 1px solid var(--line); border-radius: 10px; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .choices { display: flex; flex-direction: column; gap: 8px; }
  .choice { display: flex; gap: 12px; align-items: flex-start; padding: 10px 12px; border: 1px solid var(--line); border-radius: 10px; cursor: pointer; }
  .choice.on { border-color: var(--accent); }
  .choice input { width: 22px; height: 22px; margin-top: 2px; flex: none; }
  .choice > span { display: flex; flex-direction: column; gap: 4px; }
</style>
