<script lang="ts">
  import { t } from '../../i18n/index';

  // Everything about the contours tapped on the drawing, in one place: which
  // side is waste, and each setting they are cut with. A row opens the
  // setting for these contours; a tap beside the drawing brings the job back.
  import SameSwitch from './SameSwitch.svelte';
  import { CONTOUR_TOOLS, contourFacts, contourNumber, contourState, type ContourTool } from '../../lib/contour-view';
  import { explain } from '../../lib/format';
  import type { Twins } from '../../lib/same-contours';
  import { clearContours, freeSides, hasOwnAnything, selectionHasOwn, setInner } from '../../lib/selection-machining';
  import { quantity } from '../../lib/units.svelte';
  import { featureEdits } from '../../stores/feature-edits';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { Features, MachiningPart } from '../../api';

  let { contours, twins, ontool, onlimit, onclear, onwhole }: {
    contours: number[];
    /** The same contours on the other identical parts. */
    twins: Twins;
    /** Opens a setting for these contours. */
    ontool: (tool: ContourTool) => void;
    /** Cuts only these contours, or everything again. */
    onlimit: (only: boolean) => void;
    onclear: () => void;
    /** Takes the whole part these belong to, to move or turn it. */
    onwhole: () => void;
  } = $props();

  const NAMES: Record<ContourTool, string> = {
    leads: t('Entry lead'), leadout: t('Exit lead'), kerf: t('Kerf'), joints: t('Microjoints'), cooling: t('Cooling'), start: t('Start point'),
  };
  const PART: Record<ContourTool, MachiningPart> = { leads: 'leads', leadout: 'leads', kerf: 'kerf', joints: 'joints', cooling: 'cooling', start: 'start' };

  const draft = $derived(server.doc!.draft!);
  const features = $derived(featureEdits.value(draft));
  // The drawing shown is the one the contours were tapped on, also while the
  // server works out a change to it.
  const preview = $derived(server.canvasDraft?.preview ?? null);
  const prepared = $derived(!draft.error || draft.error === 'preparing geometry');
  const facts = $derived(contourFacts(preview, features, contours, prepared));
  /** What a change here reaches. */
  const reached = $derived(ui.same ? [...contours, ...twins.contours] : contours);
  const own = $derived(hasOwnAnything(features, reached));
  const limited = $derived(!!features.only_contours);

  const title = $derived(facts.cuts.length === 1 ? t('Contour {0}', contourNumber(facts.cuts[0]!)) : facts.count === 1 ? t('Contour {0}', contours[0]! + 1) : t('{0} contours', facts.count));
  const size = $derived(!facts.size ? '' : facts.size.diameter !== null ? `Ø ${quantity(facts.size.diameter, 'mm')}` : `${quantity(facts.size.width, 'mm')} × ${quantity(facts.size.height, 'mm')}`);
  const side = $derived(facts.inner === null ? t('The chosen contours lie on different sides.')
    : facts.against ? t('The leads or the kerf are set to the other side for good.')
    : facts.inner ? t('Entry, exit and kerf lie inside.') : t('Entry, exit and kerf lie outside.'));

  function change(edit: (f: Features) => void): void {
    featureEdits.change(edit).catch((error) => ui.say(explain(error), true));
  }
  const turn = (inner: boolean | null) => { const at = reached; change((f) => setInner(f, at, inner)); };
  function free(): void {
    const at = reached, layers = new Map((preview?.contours ?? []).flatMap((c) => c.sources.map((s) => [s, c.layer] as const)));
    change((f) => freeSides(f, at, (c) => layers.get(c) ?? null));
  }
  const clearOwn = () => { const at = reached; change((f) => clearContours(f, at)); };
</script>

<section class="contours" aria-label={title}>
  <header>
    <div>
      <h2>{title}</h2>
      <p class="muted">{size}{size && facts.length ? ' · ' : ''}{facts.length ? t('{0} long', quantity(facts.length, 'mm', 0)) : ''}</p>
    </div>
    <button class="btn btn-ghost icon-only" title={t('Deselect')} aria-label={t('Deselect')} onclick={onclear}><i class="ic ic-x"></i></button>
  </header>

  {#if featureEdits.error}
    <p class="warn-text note">{explain(featureEdits.error)} <button class="link" onclick={() => featureEdits.discard()}>{t('Discard refused edits')}</button></p>
  {/if}

  {#if twins.contours.length}<div class="card2 slim"><SameSwitch parts={twins.parts} /></div>{/if}

  {#if facts.sided}
    <div class="card2 slim">
      <div class="sides" role="group" aria-label={t('Waste side')}>
        <button class:on={facts.inner === true} aria-pressed={facts.inner === true} onclick={() => turn(true)}>
          <svg viewBox="0 0 48 48" aria-hidden="true"><rect class="good" x="5" y="5" width="38" height="38" rx="5" /><circle class="waste" cx="24" cy="24" r="12.5" /><path class="lead" d="M24 24L32.8 32.8" /></svg>
          {t('Inner contour')}
        </button>
        <button class:on={facts.inner === false} aria-pressed={facts.inner === false} onclick={() => turn(false)}>
          <svg viewBox="0 0 48 48" aria-hidden="true"><rect class="waste" x="3" y="3" width="42" height="42" rx="5" /><circle class="good" cx="24" cy="24" r="12.5" /><path class="lead" d="M41.7 41.7L32.8 32.8" /></svg>
          {t('Outer contour')}
        </button>
      </div>
      <p class="note" class:warn-text={facts.against}>{side}{#if facts.against} <button class="link" onclick={free}>{t('Set to automatic')}</button>{/if}</p>
      {#if facts.chosen}<p class="note">{t('Changed by you.')} <button class="link" onclick={() => turn(null)}>{t('Automatic again')}</button></p>
      {:else if facts.nested && facts.inner}<p class="note muted">{t('It lies in a cut-out. If it is a part of its own, choose Outer contour.')}</p>{/if}
    </div>
  {/if}

  {#if facts.cuts.length}
    <div class="card2 slim settings">
      {#each CONTOUR_TOOLS as tool}
        <button class="setting" onclick={() => ontool(tool)}>
          <span>{NAMES[tool]}</span>
          <b class:own={selectionHasOwn(features, contours, PART[tool])}>{contourState(features, facts.cuts, tool)}</b>
          <i class="ic ic-chev-right"></i>
        </button>
      {/each}
    </div>
  {:else}
    <p class="note">{t('Not cut at the moment.')}</p>
  {/if}

  <div class="actions">
    <button class="btn btn-ghost" class:active={ui.pickMore} aria-pressed={ui.pickMore} onclick={() => (ui.pickMore = !ui.pickMore)}>{t('Tap more')}</button>
    <button class="btn btn-ghost" onclick={onwhole}>{t('Whole part')}</button>
    {#if facts.cuts.length && !limited}<button class="btn btn-ghost wide" disabled={featureEdits.busy} onclick={() => onlimit(true)}>{facts.count === 1 ? t('Cut only this contour') : t('Cut only these contours')}</button>{/if}
    {#if own}<button class="btn btn-ghost wide" onclick={clearOwn}>{t('Remove own settings')}</button>{/if}
  </div>
</section>

<style>
  .contours { display: flex; flex-direction: column; gap: 8px; }
  header { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
  header h2 { font-size: var(--t-lg); }
  header p, .note { margin: 0; font-size: var(--t-sm); }
  .slim { padding: 10px 12px; gap: 8px; }
  .note .link { min-height: 32px; padding: 0 4px; font-size: inherit; }
  .sides { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .sides button {
    display: flex; flex-direction: column; align-items: center; gap: 6px; min-width: 0; padding: 10px 6px; border: 1px solid var(--line); border-radius: 12px;
    background: var(--panel-2); color: var(--ink-2); font: inherit; font-size: var(--t-sm); font-weight: 600; cursor: pointer; overflow-wrap: anywhere;
  }
  .sides button.on { border-color: var(--ink); background: var(--panel); color: var(--ink); box-shadow: inset 0 0 0 1px var(--ink); }
  .sides svg { width: 44px; height: 44px; }
  .good { fill: color-mix(in srgb, var(--ink-3) 45%, var(--panel)); stroke: var(--ink-2); stroke-width: 1.6; }
  .waste { fill: var(--panel); stroke: var(--ink-3); stroke-width: 1.2; stroke-dasharray: 3 2.4; }
  circle.waste, circle.good { stroke: var(--cut); stroke-width: 2.4; stroke-dasharray: none; }
  .lead { fill: none; stroke: var(--accent); stroke-width: 2.6; stroke-linecap: round; }
  .settings { gap: 0; padding-top: 2px; padding-bottom: 2px; }
  .setting {
    display: flex; align-items: center; gap: 10px; min-height: 46px; padding: 0; border: 0; border-top: 1px solid var(--line); background: transparent;
    color: var(--ink); font: inherit; text-align: left; cursor: pointer;
  }
  .setting:first-child { border-top: 0; }
  .setting span { flex: 1; min-width: 0; }
  .setting b { min-width: 0; font-weight: 600; font-size: var(--t-sm); color: var(--ink-2); text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The violet of the outline that marks contours with settings of their own. */
  .setting b.own::before { content: ''; display: inline-block; width: 8px; height: 8px; margin-right: 6px; border-radius: 50%; background: #a78bfa; vertical-align: 1px; }
  .setting .ic { flex: none; width: 16px; height: 16px; color: var(--ink-3); }
  .actions { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .actions .btn { min-width: 0; min-height: 44px; }
  .actions .wide { grid-column: 1 / -1; }
  .actions .active { border-color: var(--ink); box-shadow: inset 0 0 0 1px var(--ink); }
</style>
