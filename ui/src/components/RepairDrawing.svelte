<script lang="ts">
  import { t } from '../i18n/index';

  // Repairs a drawing and shows what that does before anything changes: the
  // whole drawing with every repair marked, and under a magnifier the lines
  // before and after.
  import { onMount } from 'svelte';
  import Modal from './Modal.svelte';
  import type { RepairView } from '../api';
  import { explain } from '../lib/format';
  import { changes, done, isOpen, strengthOf, tellingSpot, widest, type Repairable, type RepairOptions, type Strength } from '../lib/repair';
  import { boxOf, curvesPath, startOf, tracedBy, viewBoxFor } from '../lib/svg';
  import { quantity } from '../lib/units.svelte';

  let { open, onclose }: { open: () => Promise<Repairable>; onclose: () => void } = $props();
  const STRENGTHS: [Strength, string][] = [['off', t('Off')], ['fine', t('Fine')], ['fit', t('Suitable')], ['strong', t('Strong')]];
  /** The magnifier's shape, and how much of the drawing it shows at most. */
  const SHAPE = 4 / 3, PART = 0.2;

  let drawing = $state.raw<Repairable | null>(null);
  /** The repair as suggested, and the one chosen. */
  let first = $state.raw<RepairView | null>(null);
  let view = $state.raw<RepairView | null>(null);
  let strength = $state<Strength>('fit');
  let wide = $state(false);
  let checking = $state(true);
  let working = $state<string | null>(null);
  let problem = $state('');
  let spot = $state.raw<{ x: number; y: number } | null>(null);
  let aimed = false;
  let asked = 0;
  const seen = new Map<string, RepairView>();

  const options = (): RepairOptions => ({ ...(strength === 'fit' ? {} : { smoothing: strengthOf(strength, first!.suggested) }), wide });
  async function look(): Promise<void> {
    if (!drawing) return;
    const ask = ++asked, key = `${strength} ${wide}`;
    checking = true; problem = '';
    try {
      const next = seen.get(key) ?? await drawing.ask(options());
      seen.set(key, next);
      if (ask !== asked) return;
      first ??= next;
      view = next;
      if (!aimed) spot = tellingSpot(drawing.contours, next, span / 2) ?? spot;
    } catch (error) {
      if (ask === asked) problem = explain(error);
    } finally { if (ask === asked) checking = false; }
  }
  onMount(() => {
    void open().then((found) => {
      drawing = found;
      const line = found.contours[0]?.curves[0];
      if (line) spot = startOf(line);
      return look();
    }).catch((error) => { problem = explain(error); checking = false; });
  });

  const box = $derived(drawing ? boxOf([tracedBy(drawing.contours.flatMap((c) => c.curves))]) : null);
  const size = $derived(box ? Math.max(box.maxX - box.minX, box.maxY - box.minY, 1e-3) : 1);
  const mark = $derived(size * 0.013);
  /** The magnifier's width in mm: a jag of the usual height stands out in it. */
  const span = $derived.by(() => {
    const marks = first ? [...first.gaps, ...first.wide, ...first.duplicates].map((m) => m.size) : [];
    const wanted = !first || first.smoothed ? 60 * (first?.suggested ?? 0.1) : 15 * Math.max(0, ...marks);
    return Math.min(PART * size, Math.max(0.6, wanted || PART * size));
  });
  const lens = $derived.by(() => {
    const at = spot ?? (box ? { x: (box.minX + box.maxX) / 2, y: (box.minY + box.maxY) / 2 } : { x: 0, y: 0 });
    return { x: at.x - span / 2, y: -at.y - span / SHAPE / 2, w: span, h: span / SHAPE };
  });

  const before = $derived(drawing && view ? view.removed.flatMap((i) => drawing!.contours[i]?.curves ?? []) : []);
  const lines = $derived.by(() => {
    if (!view) return drawing ? { all: curvesPath(drawing.contours.flatMap((c) => c.curves)), fresh: '', open: '', bad: '', joints: '' } : null;
    const bad = new Set(view.unresolved);
    const path = (which: (i: number) => boolean) => curvesPath(view!.contours.filter((_, i) => which(i)).flatMap((c) => c.curves));
    return {
      all: curvesPath(view.contours.flatMap((c) => c.curves)), fresh: curvesPath(view.added.flatMap((c) => c.curves)),
      open: path((i) => !bad.has(i) && isOpen(view!.contours[i]!)), bad: path((i) => bad.has(i)),
      joints: before.map((c) => { const p = startOf(c); return `M${p.x.toFixed(4)} ${(-p.y).toFixed(4)}h0`; }).join(''),
    };
  });
  const report = $derived(drawing && view ? done(drawing, view) : []);
  const openOnes = $derived(view ? view.contours.filter(isOpen).length : 0);

  function aim(event: PointerEvent): void {
    const matrix = (event.currentTarget as SVGSVGElement).getScreenCTM();
    if (!matrix) return;
    const at = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
    spot = { x: at.x, y: -at.y };
    aimed = true;
  }
  function choose(next: Strength): void { strength = next; void look(); }

  async function take(way: Repairable['ways'][number]): Promise<void> {
    if (working || !view) return;
    working = way.label; problem = '';
    try {
      await way.run(view, { smoothing: view.smoothing, wide });
      onclose();
    } catch (error) { problem = explain(error); } finally { working = null; }
  }
</script>

<Modal title={t('Repair drawing')} full dismissable={!working} {onclose}>
  <div class="repair">
    <figure class="whole">
      <svg viewBox={box ? viewBoxFor(box, 4, 3, 0.05) : '0 0 4 3'} role="img" aria-label={t('The repaired drawing')} onpointermove={aim} onpointerdown={aim}>
        {#if lines}
          <path class="all" d={lines.all} /><path class="fresh" d={lines.fresh} /><path class="open" d={lines.open} /><path class="bad" d={lines.bad} />
          {#each view?.gaps ?? [] as gap, i (i)}<circle class="gap" cx={gap.at.x} cy={-gap.at.y} r={mark} />{/each}
          {#each view?.wide ?? [] as gap, i (i)}<circle class="gap left" cx={gap.at.x} cy={-gap.at.y} r={mark * 1.3} />{/each}
          {#each view?.duplicates ?? [] as twice, i (i)}<rect class="twice" x={twice.at.x - mark * 0.7} y={-twice.at.y - mark * 0.7} width={mark * 1.4} height={mark * 1.4} />{/each}
          {#each view?.specks ?? [] as speck, i (i)}<path class="speck" d={`M${speck.at.x - mark * 0.6} ${-speck.at.y - mark * 0.6}l${mark * 1.2} ${mark * 1.2}m0 ${-mark * 1.2}l${-mark * 1.2} ${mark * 1.2}`} />{/each}
          <rect class="lens" x={lens.x} y={lens.y} width={lens.w} height={lens.h} />
        {/if}
      </svg>
      <figcaption>
        {#if lines?.fresh}<span class="key fresh">{t('Drawn anew')}</span>{/if}
        {#if view?.gaps.length}<span class="key gap">{t('Gap closed')}</span>{/if}
        {#if view?.wide.length}<span class="key gap left">{t('Wider gap')}</span>{/if}
        {#if view?.duplicates.length}<span class="key twice">{t('Repeat removed')}</span>{/if}
        {#if view?.specks.length}<span class="key speck">{t('Tiny loop removed')}</span>{/if}
        {#if lines?.open}<span class="key open">{t('Stays open')}</span>{/if}
        {#if lines?.bad}<span class="key bad">{t('Touches or crosses')}</span>{/if}
      </figcaption>
    </figure>
    <div class="side">
      <figure>
        <svg viewBox="{lens.x} {lens.y} {lens.w} {lens.h}" style:aspect-ratio={SHAPE} role="img" aria-label={t('Magnifier: the lines before and after')}>
          {#if lines}<path class="all" d={lines.all} /><path class="fresh" d={lines.fresh} /><path class="was" d={curvesPath(before)} /><path class="joints" d={lines.joints} />{/if}
        </svg>
        <figcaption>{#if view && changes(view)}<span class="key was">{t('Before')}</span><span class="key fresh">{t('Repaired')}</span>{/if}<span class="scale">{quantity(span, 'mm', 1)}</span></figcaption>
      </figure>
      <div class="report" aria-live="polite" class:checking>
        {#if problem}<p class="bad" role="alert">{problem}</p>{/if}
        {#if view}
          <ul>
            {#each report as line (line)}<li><i class="ic ic-check"></i>{line}</li>{/each}
            {#if !changes(view)}<li><i class="ic ic-check"></i>{view.unresolved.length || view.wide.length ? t('Nothing else to repair') : t('The drawing is in order')}</li>{/if}
            {#if openOnes}<li class="note">{openOnes === 1 ? t('1 line stays open (right for a bend line)') : t('{0} lines stay open (right for bend lines)', openOnes)}</li>{/if}
            {#if view.unresolved.length}<li class="bad">{view.unresolved.length === 1 ? t('1 contour still touches or crosses: change it by hand') : t('{0} contours still touch or cross: change them by hand', view.unresolved.length)}</li>{/if}
          </ul>
        {:else if !problem}<p class="muted">{t('Checking…')}</p>{/if}
      </div>
    </div>
  </div>

  <div class="choices">
    <div class="strengths" role="group" aria-label={t('Smooth jagged lines')}>
      <span><b>{t('Smooth jagged lines')}</b><small>{t('No line moves further than this')}</small></span>
      {#each STRENGTHS as [key, label] (key)}
        <button aria-pressed={strength === key} disabled={!first || !!working} onclick={() => choose(key)}><strong>{label}</strong><small>{first ? key === 'off' ? '–' : quantity(strengthOf(key, first.suggested), 'mm', 2) : ' '}</small></button>
      {/each}
    </div>
    {#if first?.wide.length}
      <div class="wide"><span><b>{first.wide.length === 1 ? t('Also close the wider gap') : t('Also close {0} wider gaps', first.wide.length)}</b><small>{t('up to {0}', widest(first.wide))}</small></span>
        <button class="switch small" class:on={wide} role="switch" aria-checked={wide} aria-label={t('Also close wider gaps')} disabled={!!working} onclick={() => { wide = !wide; void look(); }}></button></div>
    {/if}
  </div>

  <div class="actions">
    {#if drawing?.related && view && changes(view)}<p class="muted">{t('Dimensions and constraints on the lines drawn anew are lost.')}</p>{/if}
    <button class="btn btn-ghost lg" disabled={!!working} onclick={onclose}>{view && !changes(view) ? t('Close') : t('Cancel')}</button>
    {#each view && !changes(view) ? [] : drawing?.ways ?? [] as way, i (way.label)}
      {@const usual = i === drawing!.ways.length - 1}
      <button class="btn lg" class:btn-primary={usual} class:btn-ghost={!usual} disabled={!!working || checking || !view} onclick={() => take(way)}>{working === way.label ? t('Working…') : way.label}</button>
    {/each}
  </div>
</Modal>

<style>
  .repair { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr); gap: 16px; }
  figure { margin: 0; display: grid; gap: 6px; align-content: start; }
  svg { display: block; width: 100%; background: var(--panel-2); border: 1px solid var(--line); border-radius: 12px; }
  .whole svg { height: min(56vh, 640px); cursor: crosshair; touch-action: none; }
  svg * { fill: none; vector-effect: non-scaling-stroke; stroke-linecap: round; stroke-linejoin: round; }
  .all { stroke: var(--ink-3); stroke-width: 1.3; }
  .fresh { stroke: var(--sketch); stroke-width: 1.8; }
  .open { stroke: var(--hold); stroke-width: 1.8; stroke-dasharray: 6 4; }
  path.bad { stroke: var(--stop); stroke-width: 2.4; }
  .gap { stroke: var(--ok); stroke-width: 2; }
  .gap.left { stroke: var(--hold); stroke-dasharray: 3 3; }
  .twice, .speck { stroke: var(--move); stroke-width: 2; }
  .lens { stroke: var(--ink); stroke-width: 1.4; }
  .side { display: flex; flex-direction: column; gap: 14px; min-width: 0; }
  .side .all { stroke: var(--ink-2); stroke-width: 2; }
  .side .fresh { stroke-width: 3.2; }
  .was { stroke: var(--stop); stroke-width: 1.2; }
  .joints { stroke: var(--stop); stroke-width: 4; }
  figcaption { display: flex; flex-wrap: wrap; gap: 4px 14px; min-height: 20px; font-size: var(--t-sm); color: var(--ink-2); }
  .key { stroke-width: initial; }
  .key::before { content: ''; display: inline-block; width: 14px; margin-right: 6px; vertical-align: middle; border-top: 3px solid var(--sketch); }
  .key.was::before { border-color: var(--stop); border-top-width: 2px; }
  .key.bad::before { border-color: var(--stop); }
  .key.open::before { border-top: 2px dashed var(--hold); }
  .key.gap::before, .key.twice::before { width: 10px; height: 10px; border: 2px solid var(--ok); border-radius: 50%; }
  .key.twice::before { border-color: var(--move); border-radius: 0; }
  .key.speck::before { content: '×'; border: 0; font-weight: 700; color: var(--move); vertical-align: baseline; }
  .key.left::before { border: 2px dashed var(--hold); }
  .scale { margin-left: auto; color: var(--ink-3); }
  .report { min-height: 96px; }
  .report.checking { opacity: .55; }
  .report p { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 7px; }
  li { display: flex; gap: 8px; line-height: 1.35; }
  li .ic { flex: none; width: 17px; height: 17px; margin-top: 1px; color: var(--ok); }
  li.note { color: var(--ink-3); }
  li.bad, p.bad { color: var(--stop); }
  .choices { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px 28px; padding-top: 14px; border-top: 1px solid var(--line); }
  .choices span { display: grid; gap: 1px; margin-right: 8px; }
  .choices small { color: var(--ink-3); font-size: var(--t-sm); }
  .strengths, .wide { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .strengths button { min-width: 92px; min-height: 52px; display: grid; gap: 1px; place-content: center; border: 1px solid var(--line); border-radius: 10px; background: var(--panel-2); color: var(--ink); cursor: pointer; }
  .strengths button[aria-pressed="true"] { border-color: var(--sketch); background: var(--sketch-soft); }
  .strengths button:disabled { cursor: default; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; }
  .actions p { flex: 1; margin: 0; font-size: var(--t-sm); }
  @media (max-width: 800px) { .repair { grid-template-columns: minmax(0, 1fr); gap: 10px; } .whole svg { height: 34vh; } .side svg { height: 22vh; } .report { min-height: 0; } }
</style>
