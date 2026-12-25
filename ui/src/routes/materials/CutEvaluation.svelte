<script lang="ts" module>
  import type { Rating } from '../../lib/cut-evaluation';
  import type { CutRunView } from '../../api';
  /** Ratings by run, kept while the app runs so closing the sheet loses nothing. */
  const saved = new Map<string, Array<Rating | null>>();
  /** Which coupon ratings belong to. */
  export const ratingsKey = (run: CutRunView): string => `${run.recipe}:${run.kind}:${run.cells.map((c) => c.label).join('|')}`;
  /** A coupon cut anew is judged anew, also when it tests the same values. */
  export const forgetRatings = (): void => saved.clear();
</script>

<script lang="ts">
  // Judging a calibration coupon: each test cut gets a pattern and a
  // quality, and the recipe gets the curve or the values they point to.
  import { t } from '../../i18n/index';
  import { GRID, baseChoice, bestCell, hints, initialRatings, patternsFor, rate, ringCurve, type Pattern } from '../../lib/cut-evaluation';
  import { cellValues } from '../../lib/coupon-labels';
  import { changeSummary } from '../../lib/change-summary';
  import { layerLabel } from '../../lib/drawing-layers';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { api } from '../../api/client';

  /** The result goes into the calibration run's copy, made with the first
   *  result taken over; `onnext` hears whether another test was loaded. */
  let { run, last = false, onnext }: { run: CutRunView; last?: boolean; onnext: (more: boolean) => void } = $props();

  // The coupon these ratings are for: the next one gets a sheet of its own.
  // svelte-ignore state_referenced_locally
  const key = ratingsKey(run);
  // svelte-ignore state_referenced_locally
  let ratings = $state<Array<Rating | null>>(saved.get(key) ?? initialRatings(run));
  // Cuts skipped on the pendant since the sheet last opened are not through.
  // svelte-ignore state_referenced_locally
  for (const i of run.skipped) if (!ratings[i]) ratings[i] = rate('fail');
  let selected = $state(0);
  $effect(() => { saved.set(key, $state.snapshot(ratings)); });

  /** The ring test as rings; a recipe too fast for rings gets it as strips. */
  const rings = $derived(run.kind === 'rings');
  const ringShapes = $derived(rings && !run.strips);
  /** Pierce and cleaning tests: a pierce and a short cut per cell, grid by label. */
  const pierce = $derived(run.kind === 'pierce' || run.kind === 'cleaning' || run.kind === 'cleaning_spiral');
  /** Focus test: strips like the base test, focus across, cut height up. */
  const focusTest = $derived(run.kind === 'focus');
  const patterns = $derived(patternsFor(run.kind));
  const energyOf = (label: string) => label.match(/×([\d.]+)/)?.[1] ?? '';
  /** "A1: row · column" as the pierce coupon names its cells. */
  const part = (label: string, which: 0 | 1) => cellValues(label)[which] ?? '';
  /** With a minimum duty each ring size spreads its own duties, so a set
   *  has no one energy factor to name it by. */
  const setsVary = $derived(rings && run.cells.some((c, i) => energyOf(c.label) !== energyOf(run.cells[i % GRID]!.label)));
  const columns = $derived(run.cells.slice(0, GRID).map((c, i) => (rings ? (setsVary ? t('Set {0}', i + 1) : `×${energyOf(c.label)}`) : pierce || focusTest ? part(c.label, 1) : `${t('Duty cycle')} ${c.duty} %`)));
  const rowNames = $derived(Array.from({ length: run.cells.length / GRID }, (_, r) => part(run.cells[r * GRID]!.label, 0)));
  const curve = $derived(rings ? ringCurve(run, ratings) : null);
  const choice = $derived(rings || pierce ? null : baseChoice(run, ratings));
  const best = $derived(pierce ? bestCell(ratings, run.cells) : null);
  /** The recipe the coupon was made from: the open job's. */
  const tested = $derived(server.doc?.draft?.recipe?.attributes ?? {});
  const notes = $derived(hints(ratings, run.kind));
  const cell = $derived(run.cells[selected]!);
  const current = $derived(ratings[selected]);
  const rated = $derived(ratings.filter((r) => r !== null).length);

  const tone = (r: Rating | null) => (!r ? 'none' : r.pattern === 'fail' ? 'fail' : r.quality >= 8 ? 'good' : r.quality >= 5 ? 'fair' : 'poor');

  function choose(pattern: Pattern): void {
    ratings[selected] = rate(pattern, run.kind);
  }
  function score(quality: number): void {
    const r = ratings[selected];
    ratings[selected] = { pattern: r?.pattern ?? 'clean', quality };
  }
  /** On to the next cut not yet judged, so the cuts can be judged in a row. */
  function next(): void {
    const after = ratings.findIndex((r, i) => i > selected && r === null);
    selected = after >= 0 ? after : Math.min(run.cells.length - 1, selected + 1);
  }
  /** The recipe values the judged test points to, or null before it does. */
  const result = $derived.by((): Record<string, string> | null => {
    if (rings) return curve ? { PowerAdjustWithSpeed: '1', PWMCurveNodes: curve.nodes } : null;
    if (pierce) return best !== null ? { ...run.cells[best]!.changes } : null;
    if (focusTest) return choice ? { ...run.cells[choice.index]!.changes } : null;
    return choice ? { CutPower: String(choice.duty), CutPeakCurrent: String(choice.peak) } : null;
  });
  /**
   * The focus test's best strip at the edge of the grid: the right focus or
   * cut height may lie beyond it, so another test around it is suggested,
   * unless the head cannot be set further.
   */
  const FOCUS_RANGE = [-5, 10];
  const edge = $derived.by((): { text: string; repeat: boolean } | null => {
    if (!focusTest || !choice || !run.focus) return null;
    const row = Math.floor(choice.index / GRID), column = choice.index % GRID;
    const focus = run.focus.values[column]!;
    const atFocusEdge = column === 0 || column === GRID - 1;
    const atStop = (column === 0 && focus <= FOCUS_RANGE[0]! + 1e-9) || (column === GRID - 1 && focus >= FOCUS_RANGE[1]! - 1e-9);
    const atHeightEdge = row === 0 || row === GRID - 1;
    if (!atFocusEdge && !atHeightEdge) return null;
    const shown = String(Math.round(focus * 100) / 100);
    if (atFocusEdge && atStop && !atHeightEdge) {
      return { text: t('The best strip is at the head\'s focus stop of {0} mm: the focus cannot go further. Take it, or check nozzle and gas.', shown), repeat: false };
    }
    return {
      text: atFocusEdge
        ? t('The best strip is at the edge, focus {0} mm: the right focus may lie beyond it. Take it over and run another focus test around it.', shown)
        : t('The best strip is at the edge of the cut heights: the right height may lie beyond it. Take it over and run another focus test around it.'),
      repeat: true,
    };
  });
  async function repeat(): Promise<void> {
    if (!result) return;
    sending = true;
    forgetRatings();
    try {
      await api.repeatCalibration(result);
      ui.say(t('Another focus test is loaded around the chosen strip: place it on a remnant and cut it column by column.'));
      onnext(true);
    } catch (e) {
      saved.set(key, $state.snapshot(ratings));
      ui.say(e instanceof Error ? e.message : String(e), true);
    } finally {
      sending = false;
    }
  }
  let sending = $state(false);
  async function apply(): Promise<void> {
    if (!result) return;
    sending = true;
    forgetRatings();
    try {
      const reply = await api.nextCalibration(result);
      ui.say(reply.more
        ? t('Saved in the calibrated copy. The next test is loaded.')
        : t('Calibration finished: the recipe is in the Calibrated tab.'));
      onnext(reply.more);
    } catch (e) {
      saved.set(key, $state.snapshot(ratings));
      ui.say(e instanceof Error ? e.message : String(e), true);
    } finally {
      sending = false;
    }
  }
</script>

<div class="cut-eval">
  <div class="eval-plate">
    {#if ringShapes}
      <!-- The coupon as it lies on the sheet: the cut corner top left, sets
           left to right, each ring size from the inside out. -->
      <svg viewBox="0 0 540 150" role="img" aria-label={t('Ring test coupon')}>
        <path class="plate" d="M14 4 H534 V128 H4 V14 Z" />
        {#each Array.from({ length: GRID }, (_, s) => s) as set (set)}
          {@const cx = 59 + set * 106}
          <text class="set-label" x={cx} y="144">{columns[set]}</text>
          {#each Array.from({ length: run.cells.length / GRID }, (_, k) => k) as k (k)}
            {@const index = k * GRID + set}
            {@const r = 9 + k * 10.5}
            <circle class="ring {tone(ratings[index] ?? null)}" class:on={index === selected} cx={cx} cy="66" r={r} />
            <circle class="hit" cx={cx} cy="66" r={r} role="button" tabindex="0"
              aria-label={layerLabel(run.cells[index]!.label)} onclick={() => (selected = index)}
              onkeydown={(e) => { if (e.key === 'Enter') selected = index; }} />
          {/each}
        {/each}
      </svg>
    {:else if pierce}
      <!-- Pierces: row A at the bottom as on the sheet; each a dot and the
           short cut after it. -->
      <svg viewBox="0 0 540 200" role="img" aria-label={t(run.title)}>
        <path class="plate" d="M14 4 H534 V176 H4 V14 Z" />
        {#each Array.from({ length: GRID }, (_, c) => c) as c (c)}
          <text class="set-label" x={150 + c * 86} y="192">{columns[c]}</text>
        {/each}
        {#each rowNames as rowName, row (row)}
          <text class="row-label" x="12" y={154 - row * 32} textLength={rowName.length > 17 ? 102 : undefined} lengthAdjust="spacingAndGlyphs">{String.fromCharCode(65 + row)} {rowName}</text>
          {#each Array.from({ length: GRID }, (_, c) => c) as c (c)}
            {@const index = row * GRID + c}
            <g class="pierce {tone(ratings[index] ?? null)}" class:on={index === selected} class:pick={best === index}
              role="button" tabindex="0" aria-label={layerLabel(run.cells[index]!.label)}
              onclick={() => (selected = index)} onkeydown={(e) => { if (e.key === 'Enter') selected = index; }}>
              <rect class="pierce-hit" x={118 + c * 86} y={138 - row * 32} width="64" height="24" rx="5" />
              <circle cx={128 + c * 86} cy={150 - row * 32} r="5" />
              <line x1={128 + c * 86} y1={150 - row * 32} x2={172 + c * 86} y2={150 - row * 32} />
            </g>
          {/each}
        {/each}
      </svg>
    {:else}
      <!-- Strips: row A at the bottom as on the sheet, duty falling to the right. -->
      <svg viewBox="0 0 540 190" role="img" aria-label={t('Base test coupon')}>
        <path class="plate" d="M14 4 H534 V170 H4 V14 Z" />
        {#each Array.from({ length: GRID }, (_, c) => c) as c (c)}
          <text class="set-label" x={84 + c * 96} y="184">{columns[c]}</text>
        {/each}
        {#each Array.from({ length: run.cells.length / GRID }, (_, row) => row) as row (row)}
          <text class="set-label" x="20" y={150 - row * 31}>{String.fromCharCode(65 + row)}</text>
          {#each Array.from({ length: GRID }, (_, c) => c) as c (c)}
            {@const index = row * GRID + c}
            <rect class="strip {tone(ratings[index] ?? null)}" class:on={index === selected} class:pick={choice?.index === index}
              x={42 + c * 96} y={136 - row * 31} width="84" height="20" rx="3" role="button" tabindex="0"
              aria-label={layerLabel(run.cells[index]!.label)} onclick={() => (selected = index)}
              onkeydown={(e) => { if (e.key === 'Enter') selected = index; }} />
          {/each}
        {/each}
      </svg>
    {/if}
    <p class="muted plate-note">{rings && run.strips ? t('Tap a strip. Row A is the slowest, at the bottom; energy falls to the right. Judge only the long straight edges.') : rings ? t('Tap a ring. Inside the slowest, outside the fastest; the cut corner is top left.') : pierce ? t('Tap a pierce. Row A is at the bottom, the most energy bottom left; the cut corner is top left.') : t('Tap a strip. Row A is at the bottom; the cut corner is top left. Judge only the long straight edges: the corners at the ends are slower.')}</p>
  </div>

  <div class="eval-detail">
    <div class="eval-head"><strong>{ringShapes ? t('Set {0}, ring {1} from inside', selected % GRID + 1, Math.floor(selected / GRID) + 1) : `${String.fromCharCode(65 + Math.floor(selected / GRID))}${selected % GRID + 1}`}</strong><span class="muted">{rated} / {run.cells.length} {t('judged')}</span></div>
    {#if pierce || focusTest}
      <p class="muted">{layerLabel(cell.label)}{run.skipped.includes(selected) ? ` · ${t('skipped')}` : ''}</p>
    {:else}
    <p class="muted">{t('Speed')} {Math.round(cell.speed)} mm/s ({Math.round(cell.speed_percent)} %) · {t('Duty cycle')} {cell.duty} %{cell.peak !== null ? ` · ${t('Peak')} ${cell.peak} %` : ''}{run.skipped.includes(selected) ? ` · ${t('skipped')}` : ''}</p>
    {/if}
    <div class="patterns">
      {#each patterns.order as p (p)}
        <button class="mode-choice" class:on={current?.pattern === p} onclick={() => choose(p)}><strong>{t(patterns.info[p]!.name)}</strong><span>{t(patterns.info[p]!.looks)}</span></button>
      {/each}
    </div>
    {#if current && current.pattern !== 'fail'}
      <div class="field"><span class="lbl">{t('Quality')}</span>
        <div class="seg block">{#each [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as n (n)}<button class:on={current.quality === n} onclick={() => score(n)}>{n}</button>{/each}</div>
      </div>
      {#if patterns.info[current.pattern]?.hint}<p class="muted">{t(patterns.info[current.pattern]!.hint)}</p>{/if}
    {/if}
    <button class="btn btn-ghost" onclick={next}>{t('Next cut')}</button>
  </div>

  <div class="eval-result">
    {#if rings}
      {#if curve}
        <p><strong>{t('Suggested duty curve')}</strong> <span class="mono">{curve.nodes}</span></p>
        <p class="muted">{curve.rows.map((r) => `${Math.round(r.speed)} %: ${r.duty === null ? '—' : `${Math.round(r.duty)} %`}`).join(' · ')}</p>
      {:else}
        <p class="muted">{t('Judge the rings: the curve follows where the quality is best on each ring size.')}</p>
      {/if}
    {:else if pierce}
      {#if best !== null}
        <p><strong>{t('Suggested')}</strong> {layerLabel(run.cells[best]!.label)}</p>
        {#each changeSummary(tested, run.cells[best]!.changes) as line (line)}<p class="muted">{line}</p>{/each}
      {:else}
        <p class="muted">{t('Judge the pierces: the best one is suggested, on a tie the shorter one.')}</p>
      {/if}
    {:else if choice && focusTest}
      <p><strong>{t('Suggested')}</strong> {layerLabel(run.cells[choice.index]!.label)}</p>
    {:else if choice}
      <p><strong>{t('Suggested')}</strong> {t('Duty cycle')} {choice.duty} % · {t('Peak')} {choice.peak} % <span class="muted">({String.fromCharCode(65 + Math.floor(choice.index / GRID))}{choice.index % GRID + 1})</span></p>
    {:else}
      <p class="muted">{t('Judge the strips: the suggestion is the strip whose neighbours cut best too.')}</p>
    {/if}
    {#each notes as note (note)}<div class="notice info">{t(note)}</div>{/each}
    {#if edge}<div class="notice info">{edge.text}</div>{/if}
    {#if edge?.repeat}<button class="btn btn-ghost" disabled={!result || sending} onclick={repeat}>{t('Take over and load another focus test')}</button>{/if}
    <button class="btn btn-primary" disabled={!result || sending} onclick={apply}>{last ? t('Take over and finish') : t('Take over and go to the next test')}</button>
  </div>
</div>
