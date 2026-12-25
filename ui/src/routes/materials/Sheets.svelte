<script lang="ts">
  import { gasLabel } from '../../lib/gas-names';
  import { materialLabel } from '../../lib/materials';
  import { t as tl } from '../../i18n/index';
  import { t } from '../../i18n/index';

  import { quantity } from '../../lib/units.svelte';
  // The sheets the recipe pages open: the piercing mode, a stage's
  // refinements, each process option, the review of staged changes and
  // the imported values. A sheet edits the same staged values as the
  // pages; closing it keeps them.
  import Modal from '../../components/Modal.svelte';
  import Field from './Field.svelte';
  import Inspector from './Inspector.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { GAS, bankOf, shown, curvePoints, energyCurve, energyFloor, cutStart, cutStartEdits, field, headMode, isOn, manuType, mode, modeEdits, stageCount, stageKey, stageOf, type Editor, type HeadMode, type Mode } from '../../lib/recipe';
  import type { RecipeView } from '../../api';

  let { ed, which, recipe, visible, recipes, film, onfilm, onclose }: {
    ed: Editor;
    which: string;
    recipe: RecipeView;
    /** The visible piercing stage, for its refinements. */
    visible: number;
    recipes: RecipeView[];
    /** The film process as staged. */
    film: RecipeView | null;
    onfilm: (id: string | null) => void;
    onclose: () => void;
  } = $props();

  const v = $derived(ed.values);
  const m = $derived(mode(v));
  const count = $derived(stageCount(v));
  const bank = $derived(bankOf(count, Math.min(visible, Math.max(0, count - 1))));
  const k = (base: string) => stageKey(base, bank);
  const caps = $derived(ed.a.caps);
  const head = $derived(headMode(v));
  const start = $derived(cutStart(v));
  const TITLES: Record<string, string> = {
    mode: t('Piercing mode'), review: t('Review changes'), inspector: t('Imported values'), start: t('Cut start'), end: t('Cut end'), timing: t('Timing'),
    head: t('Head movement'), curves: t('Speed compensation'), residue: t('Slag removal'), pre: t('Batch pre-piercing'), film: t('Film removal'), shift: t('Contour shift'),
  };
  const title = $derived(which === 'refine' ? t('Stage {0} refinements', Math.min(visible, Math.max(0, count - 1)) + 1) : TITLES[which] ?? which);
  const stages = $derived(Math.max(1, count));
  const setMode = (to: Mode, n = stages) => ed.setMany(modeEdits(v, to, n));
  const setHead = (to: HeadMode) => ed.set('ManuType', manuType(to, to === 'follow' ? count : 0));
  const curvePath = (nodes: string) => curvePoints(nodes).map(([x, p], i) => `${i ? 'L' : 'M'}${x} ${100 - p}`).join(' ');
  /** The film processes on offer: the other recipes for this laser. */
  const candidates = $derived(recipes.filter((r) => r.laser === recipe.laser && r.id !== recipe.id).sort((a, b) => a.name.localeCompare(b.name) || a.thickness_mm - b.thickness_mm));
  /** Where a change belongs, for the review. */
  const context = (key: string) => { const s = stageOf(key); return s === null ? '' : `${t('Stage {0}', count - s)} · `; };
  const changes = $derived(Object.keys(ed.edits).sort().map((key) => ({ key, label: `${context(key)}${field(key).label}`, from: shown(key, recipe.attributes[key] ?? ''), to: shown(key, ed.edits[key] ?? '') })));
  const filmName = (r: RecipeView | null | undefined) => (r ? materialLabel(r.name) : t('none'));
  const filmChanged = $derived((film?.id ?? null) !== (recipe.film ?? null));
  /** The two speed curves: the switch, the nodes and the smoothing of each. */
  const CURVES: Array<[string, string, string]> = [['PowerAdjustWithSpeed', 'PWMCurveNodes', 'PowerCurveSmoothType'], ['FreqAdjustWithSpeed', 'FreqCurveNodes', 'FreqCurveSmoothType']];
  /** The recipe's cutting duty: the curve's outputs are shares of it. */
  const cutDuty = $derived(Number(v[ed.laser === 'co2' ? 'CutDuty' : 'CutPower']) || 100);
  /** The duty floor of a constant-energy power curve, when the curve is one,
   *  as the duty the laser gets: the curve keeps it as a share of the
   *  cutting duty. */
  const energy = $derived.by(() => {
    const floor = isOn(v['PowerAdjustWithSpeed']) ? energyFloor(v['PWMCurveNodes'] ?? '') : null;
    return floor === null ? null : Math.round(floor * cutDuty / 100);
  });
  /** Sets the power curve to constant energy per millimetre, never under
   *  `minimum` % duty; rounded up, so the laser never gets less. */
  const chooseEnergy = () => osk.number(t('Minimum duty cycle'), energy ?? 50, '%', (minimum) => {
    if (Number.isFinite(minimum) && minimum >= 0 && minimum <= 100) {
      ed.setMany({ PowerAdjustWithSpeed: '1', PWMCurveNodes: energyCurve(Math.min(100, Math.ceil(minimum / cutDuty * 100 - 1e-9))) });
    }
  });
</script>

<Modal {title} wide={which === 'inspector' || which === 'curves'} {onclose}>
  <div class="sheet-body">
    {#if which === 'mode'}
      {#each [['none', 'No piercing', 'Cut directly.'], ['staged', 'Staged piercing', 'One to five stages, highest first.'], ['smooth', 'Smooth piercing', 'Transition into cutting with the cutting gas.']] as [id, name, help] (id)}
        <button class="mode-choice" class:on={m === id} disabled={id === 'smooth' && isOn(v['PreDrill'])} onclick={() => setMode(id as Mode)}><strong>{t(name)}</strong><span>{t(help)}</span></button>
      {/each}
      {#if isOn(v['PreDrill'])}<div class="notice info">{tl("Turn off PreDrill to use Smooth pierce.")}</div>{/if}
      {#if m === 'staged'}
        <div class="field"><span class="lbl">{tl("Number of stages")}</span><div class="seg block">{#each [1, 2, 3, 4, 5] as n (n)}<button class:on={count === n} onclick={() => setMode('staged', n)}>{n}</button>{/each}</div></div>
        <p class="muted">{tl("Unused stages keep their values. New stages need all fields.")}</p>
      {:else if head !== 'follow'}
        <p class="muted">{tl("Staged piercing enables sheet following.")}</p>
      {/if}
    {:else if which === 'refine'}
      <Field {ed} key={k('EnableGradualDrill')} row note="Move toward the next stage or cutting height." />
      <Field {ed} key={k('BoltDrill_Enable')} row note="Change from the stage's duty and frequency to the endpoints below." />
      <div class="fields"><Field {ed} key={k('BoltDrill_Power')} /><Field {ed} key={k('BoltDrill_Freq')} /><Field {ed} key={k('BeforeLaserOffDelay')} /><Field {ed} key={k('AfterLaserOffDelay')} /></div>
      <p class="muted">{tl("Duration controls the transition. Optical focus is manual.")}</p>
    {:else if which === 'review'}
      <div class="review">
        {#each changes as c (c.key)}<div class="change"><span>{c.label} <span class="mono muted">{c.key}</span></span><b>{c.from} → {c.to}</b></div>{/each}
        {#if filmChanged}<div class="change"><span>{tl("Film process")}</span><b>{filmName(recipes.find((r) => r.id === recipe.film))} → {filmName(film)}</b></div>{/if}
        {#if !changes.length && !filmChanged}<p class="muted">{tl("There are no staged changes.")}</p>{/if}
      </div>
    {:else if which === 'inspector'}
      <Inspector {ed} {recipe} />
    {:else if which === 'start'}
      <div class="toggle-row"><div><strong>{tl("Cut start")}</strong><small>{t("A slower region at the start of every contour.")}</small></div><button
        class="switch" class:on={start.enabled} onclick={() => ed.setMany(cutStartEdits(v, { enabled: !start.enabled }))} aria-label={tl("Cut start")}></button></div>
      {#if start.legacy}<div class="notice info">{tl("Editing replaces the legacy slow-start settings.")}</div>{/if}
      <div class="fields">
        <Field {ed} key="UD_UpLen" value={start.length} oncommit={(t) => ed.setMany(cutStartEdits(v, { length: t }))} />
        <Field {ed} key="UD_UpSpeed" value={start.speed} oncommit={(t) => ed.setMany(cutStartEdits(v, { speed: t }))} />
      </div>
      <Field {ed} key="UD_UpAdvEnable" row />
      <div class="fields"><Field {ed} key="UD_UpDuty" /><Field {ed} key="UD_UpFreq" /></div>
    {:else if which === 'end'}
      <Field {ed} key="UD_DownEnable" row note="A slower region at the end of every contour." />
      <div class="fields"><Field {ed} key="UD_DownLen" /><Field {ed} key="UD_DownSpeed" /></div>
      <Field {ed} key="UD_DownAdvEnable" row />
      <div class="fields"><Field {ed} key="UD_DownDuty" /><Field {ed} key="UD_DownFreq" /></div>
    {:else if which === 'timing'}
      <p class="muted">{tl("Delays before cutting, before laser off, and after laser off.")}</p>
      <div class="fields"><Field {ed} key="LaserOnDelay" /><Field {ed} key="LaserOffBeforeDelay" /><Field {ed} key="LaserOffAfterDelay" /></div>
    {:else if which === 'head'}
      {#if ed.a.height}
        <div class="field"><span class="lbl">{tl("Head mode")}</span><div class="seg block"><button
            class:on={head === 'follow'} onclick={() => setHead('follow')}>{tl("Follow the sheet")}</button><button
            class:on={head === 'fixed'} onclick={() => setHead('fixed')}>{tl("Fixed height")}</button><button
            class:on={head === 'absolute'} onclick={() => setHead('absolute')}>{t("Absolute height")}</button></div></div>
        {#if head !== 'follow'}<p class="muted">{t("A fixed or absolute head does not pierce in stages.")}</p>{/if}
        <div class="fields"><Field {ed} key="UpHeight" />{#if head === 'absolute'}<Field {ed} key="AdvFixHeightCutPos" />{/if}</div>
        <Field {ed} key="NoFollow" row />
        <Field {ed} key="ShortDistNoUp" row note={caps?.short_transfer_mm != null ? t("Under the machine's short-transfer distance of {0}.", quantity(caps.short_transfer_mm, 'mm')) : t("Under the machine's short-transfer distance.")} />
      {:else}
        <div class="notice info">{tl("This laser runs without height control: the head is set by hand.")}</div>
      {/if}
      {#if ed.a.gas}
        <Field {ed} key="ShortDistGasKeepOn" row note="Independent of whether the head lifts." />
        <Field {ed} key="NoCloseGasInManu" row note="Gas closes at job end; selection changes still switch valves." />
      {/if}
      {#if ed.a.height}
        <h3>{tl("Following response · expert")}</h3>
        <div class="fields"><Field {ed} key="ZFVibAbatType" /><Field {ed} key="ZFVibAbat_Level" /><Field {ed} key="ZFVibAbat_Level_Thick" /></div>
      {/if}
    {:else if which === 'curves'}
      <div class="curves">
        {#each CURVES as [flagKey, nodesKey, smoothKey] (flagKey)}
          <div class="curve">
            <Field {ed} key={flagKey} row />
            {#if flagKey === 'PowerAdjustWithSpeed'}
              <div class="energy">
                <div><strong>{tl("Constant energy per mm")}</strong>
                  <span class="muted">{energy === null ? tl("The duty falls with the speed, down to a minimum: every millimetre gets the same energy.") : tl("On: the duty falls with the speed, never below {0} %.", energy)}</span></div>
                <button onclick={chooseEnergy}>{energy === null ? tl("Set up") : tl("Minimum {0} %", energy)}</button>
              </div>
            {/if}
            {#if v[nodesKey]}
              <svg class="chart" viewBox="-14 -6 124 118" aria-hidden="true">
                <rect x="0" y="0" width="100" height="100"/>
                {#each [20, 40, 60, 80] as g (g)}<line x1={g} y1="0" x2={g} y2="100"/><line x1="0" y1={g} x2="100" y2={g}/>{/each}
                <path d={curvePath(v[nodesKey] ?? '')}/>
                {#each curvePoints(v[nodesKey] ?? '') as [x, p] (x)}<circle cx={x} cy={100 - p} r="2.2"/>{/each}
                <text x="-4" y="104" text-anchor="end">0</text><text x="100" y="110" text-anchor="middle">V %</text><text x="-4" y="4" text-anchor="end">100</text>
              </svg>
            {/if}
            <div class="fields"><Field {ed} key={nodesKey} note="Speed and output pairs in percent, from 0 to 100." /><Field {ed} key={smoothKey} note="Display smoothing only; cutting uses the curve points." /></div>
          </div>
        {/each}
      </div>
    {:else if which === 'residue'}
      <Field {ed} key="CleanResidue_Enable" row note="A spiral over the pierce before the cut." />
      {#if m !== 'staged'}<div class="notice warn">{tl("Slag removal runs only after staged piercing; the settings are kept.")}</div>{/if}
      <div class="fields">
        <Field {ed} key="CleanResidue_WorkH" /><Field {ed} key="CleanResidue_WorkV" /><Field {ed} key="CleanResidue_Power" />
        {#if ed.a.gas}<Field {ed} key="CleanResidue_GasP" />{/if}
        <Field {ed} key="CleanResidue_Freq" />{#if ed.a.peak}<Field {ed} key="CleanResidue_PeakCurrent" />{/if}
        <Field {ed} key="CleanResidue_WorkR" /><Field {ed} key="CleanResidue_SpiralTimes" />
        {#if ed.a.gas}<div class="wide"><Field {ed} key="CleanResidue_GasType" /></div>{/if}
      </div>
    {:else if which === 'pre'}
      {#if m === 'smooth'}<div class="notice warn">{t("Batch pre-piercing is unavailable with smooth piercing.")}</div>{/if}
      {#if m === 'none'}<div class="notice info">{tl("Needs staged piercing; the switch is kept as data until then.")}</div>{/if}
      <Field {ed} key="PreDrill" row note="Pierce a batch of contours before cutting them." />
      <p><strong>{caps?.pre_pierce_batch != null ? t('{0} contours per batch', caps.pre_pierce_batch) : t('Not set')}</strong> <span class="muted">{tl("· from the machine's operating settings (PreDrillMaxNum)")}</span></p>
      <Field {ed} key="AfterPreDrillMustDrillBeforeCut" row />
      <Field {ed} key="PreDrillIsNotUp" row note="Lifts at the batch boundary and after the final point." />
    {:else if which === 'film'}
      <Field {ed} key="WithFilm" row note="A separate pass over each contour's bare geometry before its cut." />
      {#if isOn(v['WithFilm']) && !film}<div class="notice warn">{tl("Select a film process; compiling refuses without one.")}</div>{/if}
      <div class="field"><span class="lbl">{tl("Film process")}</span>
        <div class="pick-list">
          <button class="from" class:on={!film} onclick={() => onfilm(null)}><span>{tl("None")}</span></button>
          {#each candidates as r (r.id)}<button class="from" class:on={film?.id === r.id} onclick={() => onfilm(r.id)}><span>{materialLabel(r.name)}</span><small>{quantity(r.thickness_mm, 'mm')} · {t(r.gas)}</small></button>{/each}
        </div>
      </div>
      <p class="muted">{tl("Film removal uses its selected recipe.")}</p>
      <p><strong>{caps?.film_batch ? t("{0} contours per batch", caps.film_batch) : t("Batch: whole job")}</strong> <span class="muted">{tl("· from the machine's operating settings (ClearUpFilmNum_Pre)")}</span></p>
    {:else if which === 'shift'}
      <Field {ed} key="EnableContourShift" row note="Shifts cutting and film paths; keeps the sheet origin." />
      <div class="fields"><Field {ed} key="ContourShiftXDist" /><Field {ed} key="ContourShiftYDist" /></div>
    {/if}
    {#if which !== 'review' && which !== 'inspector'}
      <p class="muted">{t('Gas selections: {0}. Save to keep edits.', GAS.filter((_, i) => ed.a.gases.includes(i)).map((g) => gasLabel(g)).join(', ') || t('none wired'))}</p>
    {/if}
  </div>
</Modal>
