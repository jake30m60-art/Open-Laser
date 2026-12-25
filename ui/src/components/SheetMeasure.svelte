<script lang="ts" module>
  import type { Measured as Kept } from '../api/client';
  /** The last measurement until taken or discarded: it outlives the panel. */
  let kept = $state<{ result: Kept | null }>({ result: null });
  /** Whether it is open beside the axes, also after a run came in between. */
  export const measuring = $state({ open: false });
</script>

<script lang="ts">
  // Measuring the sheet by its edges, as the vendor's capacitive edge
  // search: from where the head stands, the head goes down and finds each
  // edge; the result shows before it is taken. Taking it lays the sheet's
  // corner and angle (or a disc's centre) and puts the job origin where
  // chosen.
  import { t } from '../i18n/index';
  import Stepper from './params/Stepper.svelte';
  import { api, type Measured, type SheetShape } from '../api/client';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { explain } from '../lib/format';
  import { axisPosition, displayNumber, distance, unitLabel } from '../lib/units.svelte';
  import { circleThrough, type Point } from '../lib/circle';

  const doc = $derived(server.doc!);
  const connected = $derived(doc.machine.connection.state === 'connected' && doc.machine.session.homed);
  const remember = (key: string, fallback: number): number => {
    try { const v = Number(localStorage.getItem('ol-measure-' + key)); return v > 0 ? v : fallback; } catch { return fallback; }
  };
  const keep = (key: string, v: number): void => { try { localStorage.setItem('ol-measure-' + key, String(v)); } catch { /* not kept */ } };

  /** What can be measured: where the head has to stand, and what is touched. */
  const SHAPES = $derived<{ id: SheetShape; name: string; hint: string }[]>([
    { id: 'rectangle', name: t('Sheet, 4 points'), hint: t('Bring the head over the sheet near its front-left corner.') },
    { id: 'two_edges', name: t('Sheet, 2 edges'), hint: t('Bring the head over the sheet near its front-left corner.') },
    { id: 'disc', name: t('Disc'), hint: t('Bring the head roughly over the middle of the disc.') },
    { id: 'bore', name: t('Bore'), hint: '' },
  ]);
  let shape = $state<SheetShape>('rectangle');
  let spacing = $state(remember('spacing', 100));
  let search = $state(remember('search', 200));
  let offsetX = $state(remember('offset-x', 5));
  let offsetY = $state(remember('offset-y', 5));
  let correction = $state(remember('correction', 2));
  let bore = $state(remember('bore', 30));
  let margin = $state(remember('bore-margin', 10));
  /** Where the job origin goes once taken. */
  let origin = $state<'corner' | 'offset' | 'keep'>('corner');
  let busy = $state(false);
  let result = $derived(kept.result);
  /** A bore found by hand: the edge points the operator took with the pointer. */
  let byHand = $state(true);
  let handPoints = $state<Point[]>([]);
  /** A disc or bore by three points, or four for a check that they lie on one circle. */
  let count = $state(remember('circle-points', 3) === 4 ? 4 : 3);
  const round = $derived(shape === 'disc' || shape === 'bore');
  const hand = $derived(shape === 'bore' && byHand);
  const short = (v: number): string => displayNumber(v, 'mm', 1).replace(/\.0$/, '');
  /** The values seldom changed, shortly, while they are folded away. */
  const values = $derived([
    shape === 'rectangle' || shape === 'two_edges' ? t('spacing {0}', short(spacing)) : '',
    shape === 'bore' ? t('beside {0}', short(margin)) : '',
    t('correction {0}', short(correction)),
    shape !== 'bore' ? t('travel {0}', short(search)) : '',
  ].filter(Boolean).join(' · '));
  const head = $derived(doc.machine.feedback?.position_mm);

  function takePoint(): void {
    if (!head) return;
    const points = [...handPoints, [head[0], head[1]] as Point];
    if (points.length < count) { handPoints = points; return; }
    handPoints = [];
    const circle = circleThrough(points);
    if (!circle) { ui.say(t('The points lie on a line: take them spread around the bore.'), true); return; }
    if (circle.off > 1) {
      ui.say(t('The points lie up to {0} mm off one circle; take them again', circle.off.toFixed(1)), true);
      return;
    }
    if (Math.abs(circle.diameter - bore) > bore * 0.1 + 2) {
      ui.say(t('The bore measured Ø {0} mm, not Ø {1} mm; check the diameter and the points', circle.diameter.toFixed(1), bore.toFixed(1)), true);
      return;
    }
    kept.result = { shape: 'bore', points, corner: null, angle_deg: null, squareness_deg: null, center: circle.center, diameter_mm: circle.diameter };
  }

  function choose(next: SheetShape): void { shape = next; handPoints = []; }
  function choosePoints(n: number): void { count = n; keep('circle-points', n); handPoints = []; }

  async function measure(): Promise<void> {
    const confirmed = await ui.confirm({
      title: t('Measure the sheet'),
      body: t('The head goes down over the sheet where it stands and searches the edges at 50 mm/s. Keep a hand on Stop.'),
      confirm: t('Start measuring'),
    });
    if (!confirmed) return;
    busy = true; kept.result = null;
    try { kept.result = (await api.measureSheet({ shape, spacing_mm: spacing, search_mm: search, correction_mm: [correction, correction], bore_mm: shape === 'bore' ? bore : null, bore_margin_mm: shape === 'bore' ? margin : null, four_points: count === 4 })).measured; }
    catch (e) { ui.say(explain(e), true); }
    finally { busy = false; }
  }

  /** The corner plus the offset, turned with the sheet. */
  function offsetCorner(m: Measured): [number, number] {
    const [x, y] = m.corner!;
    const a = (m.angle_deg ?? 0) * Math.PI / 180;
    return [x + Math.cos(a) * offsetX - Math.sin(a) * offsetY, y + Math.sin(a) * offsetX + Math.cos(a) * offsetY];
  }

  async function take(): Promise<void> {
    const m = result;
    if (!m) return;
    busy = true;
    try {
      if (m.corner) await api.setSheetOrigin(m.corner, m.angle_deg ?? 0);
      const at = m.center ?? (origin === 'offset' ? offsetCorner(m) : m.corner);
      if (at && (m.center || origin !== 'keep')) await api.placement({ kind: 'fixed', origin: at });
      ui.say(t('Measurement taken'));
      kept.result = null;
    } catch (e) { ui.say(explain(e), true); }
    finally { busy = false; }
  }
</script>

{#snippet picture(id: SheetShape)}
  <svg viewBox="0 0 48 34" aria-hidden="true">
    {#if id === 'disc'}<circle class="body" cx="24" cy="17" r="13" />
    {:else}<rect class="body" x="7" y="4" width="34" height="26" rx="1" />{/if}
    {#if id === 'bore'}<circle class="hole" cx="24" cy="17" r="8" />{/if}
    {#if id === 'two_edges'}<path class="edge" d="M7 4V30H41" />{/if}
    {#each id === 'rectangle' ? [[7, 10], [7, 22], [16, 30], [32, 30]] : id === 'two_edges' ? [[7, 17], [18, 30], [32, 30]] : id === 'disc' ? [[24, 4], [12.7, 23.5], [35.3, 23.5]] : [[24, 9], [17.1, 21], [30.9, 21]] as [x, y]}<circle class="touch" cx={x} cy={y} r="2.6" />{/each}
  </svg>
{/snippet}

<section class="measure" aria-label={t('Measure the sheet')}>
  <div class="head">
    <strong>{t('Measure the sheet')}</strong>
    <button class="close" aria-label={t('Close')} title={t('Close')} onclick={() => (measuring.open = false)}><i class="ic ic-x"></i></button>
  </div>
  {#if result}
    <dl>
      {#if result.corner}
        <dt>{t('Corner')}</dt><dd>X {distance(result.corner[0])} · Y {distance(result.corner[1])} {unitLabel('mm')}</dd>
        <dt>{t('Angle')}</dt><dd>{(result.angle_deg ?? 0).toFixed(3)}°</dd>
        {#if result.squareness_deg !== null}<dt>{t('Right angle')}</dt><dd>{t('off by {0}°', Math.abs(result.squareness_deg).toFixed(2))}</dd>{/if}
      {:else if result.center}
        <dt>{t('Centre')}</dt><dd>X {distance(result.center[0])} · Y {distance(result.center[1])} {unitLabel('mm')}</dd>
        <dt>{t('Diameter')}</dt><dd>{distance(result.diameter_mm ?? 0)} {unitLabel('mm')}</dd>
      {/if}
    </dl>
    {#if result.corner}
      <div class="group" role="group" aria-label={t('Job origin')}>
        <span class="lbl">{t('Job origin')}</span>
        <div class="list">
          <button aria-pressed={origin === 'corner'} onclick={() => (origin = 'corner')}>{t('Origin at the corner')}</button>
          <button aria-pressed={origin === 'offset'} onclick={() => (origin = 'offset')}>{t('Corner + offset')}</button>
          <button aria-pressed={origin === 'keep'} onclick={() => (origin = 'keep')}>{t('Keep the origin')}</button>
        </div>
      </div>
      {#if origin === 'offset'}
        <Stepper label={t('Offset X')} min={-1000} max={1000} value={offsetX} unit="mm" step={1} apply={(v) => { offsetX = v; keep('offset-x', v); }} />
        <Stepper label={t('Offset Y')} min={-1000} max={1000} value={offsetY} unit="mm" step={1} apply={(v) => { offsetY = v; keep('offset-y', v); }} />
      {/if}
    {:else}<p>{t('The job origin goes to the centre.')}</p>{/if}
    <div class="pair">
      <button class="btn btn-ghost" disabled={busy} onclick={() => (kept.result = null)}>{t('Discard')}</button>
      <button class="btn btn-primary" disabled={busy} onclick={take}>{t('Take measurement')}</button>
    </div>
  {:else}
    <div class="tiles" role="group" aria-label={t('What to measure')}>
      {#each SHAPES as each (each.id)}
        <button aria-pressed={shape === each.id} disabled={busy} onclick={() => choose(each.id)}>{@render picture(each.id)}<span>{each.name}</span></button>
      {/each}
    </div>
    {#if shape === 'bore'}
      <Stepper label={t('Bore diameter')} min={5} max={1000} value={bore} unit="mm" step={1} disabled={busy} apply={(v) => { bore = Math.min(1000, Math.max(5, v)); keep('bore', bore); }} />
      <div class="group" role="group" aria-label={t('How to find the bore')}>
        <span class="lbl">{t('Touch')}</span>
        <div class="pair">
          <button aria-pressed={byHand} disabled={busy} onclick={() => (byHand = true)}>{t('By hand')}</button>
          <button aria-pressed={!byHand} disabled={busy} onclick={() => { byHand = false; handPoints = []; }}>{t('Sensor')}</button>
        </div>
      </div>
    {/if}
    {#if round}
      <div class="group" role="group" aria-label={t('Points on the circle')}>
        <span class="lbl">{t('Points')}</span>
        <div class="pair">
          <button aria-pressed={count === 3} disabled={busy} onclick={() => choosePoints(3)}>3</button>
          <button aria-pressed={count === 4} disabled={busy} onclick={() => choosePoints(4)}>4</button>
        </div>
      </div>
    {/if}
    {#if !hand}
      <details>
        <summary><span>{t('Fine settings')}</span><small>{values} {unitLabel('mm')}</small></summary>
        {#if !round}<Stepper label={t('Point spacing')} min={5} max={3000} value={spacing} unit="mm" step={10} disabled={busy} apply={(v) => { spacing = Math.max(5, v); keep('spacing', spacing); }} />{/if}
        {#if shape === 'bore'}<Stepper label={t('Start beside the bore')} min={1} max={100} value={margin} unit="mm" step={1} disabled={busy} apply={(v) => { margin = Math.min(100, Math.max(1, v)); keep('bore-margin', margin); }} />{/if}
        <Stepper label={t('Edge correction')} min={-20} max={20} value={correction} unit="mm" step={0.5} disabled={busy} apply={(v) => { correction = Math.min(20, Math.max(-20, v)); keep('correction', correction); }} />
        {#if shape !== 'bore'}<Stepper label={t('Search travel')} min={5} max={3000} value={search} unit="mm" step={10} disabled={busy} apply={(v) => { search = Math.max(5, v); keep('search', search); }} />{/if}
      </details>
    {/if}
    {#if hand}
      <p>{t('Lower the head with Z down (not Follow), then move the pointer onto the bore edge and take the point; the points spread around the edge.')}</p>
      <div class="taken" role="status" aria-label={t('{0} of {1} points taken', handPoints.length, count)}>
        {#each Array.from({ length: count }) as _, i}<span class:done={i < handPoints.length} class:next={i === handPoints.length}>{i + 1}</span>{/each}
        {#if handPoints.length}<button class="again" onclick={() => (handPoints = [])}>{t('Start the points again')}</button>{/if}
      </div>
      <button class="btn btn-primary" disabled={busy || !head} onclick={takePoint}>{t('Take edge point {0} of {1}', handPoints.length + 1, count)}</button>
      {#if head}<p class="at">X {axisPosition(head[0])} · Y {axisPosition(head[1])} {unitLabel('mm')}</p>{:else}<p class="missing">{t('Connect the machine to measure.')}</p>{/if}
    {:else}
      <p>{shape === 'bore' ? t('Put the head roughly over the middle of the bore: the touches start on the material beside it and search toward its middle.') : SHAPES.find((each) => each.id === shape)!.hint}</p>
      <button class="btn btn-primary" disabled={busy || !connected} onclick={measure}>{busy ? t('Measuring…') : t('Start measuring')}</button>
      {#if !connected}<p class="missing">{t('Connect and home the machine to measure.')}</p>{/if}
    {/if}
  {/if}
</section>

<style>
  .measure { display:grid; gap:12px; }
  .measure :global(.param) { margin:0; }
  .head { display:flex; align-items:center; justify-content:space-between; gap:8px; }
  .head strong { font-size:var(--t-lg); }
  .measure .close { display:grid; place-items:center; width:44px; border:0; background:none; color:var(--ink-3); }
  p { margin:0; font-size:var(--t-sm); line-height:1.4; color:var(--ink-2); }
  .missing { color:var(--warn); }
  .at { text-align:center; font-variant-numeric:tabular-nums; }
  .tiles, .pair { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .list { display:grid; gap:6px; }
  .measure button[aria-pressed="false"] { color:var(--ink-2); }
  /* Stronger than the panel around it, which colours what is chosen. */
  section.measure button[aria-pressed="true"][aria-pressed] { font-weight:600; color:var(--ink); border-color:var(--accent); background:var(--accent-soft); box-shadow:inset 0 0 0 1px var(--accent); }
  .tiles button { display:grid; justify-items:center; gap:6px; padding:10px 6px 8px; }
  .list button { padding:0 12px; text-align:left; }
  svg { width:60px; height:42px; }
  .body { fill:var(--panel-2); stroke:var(--ink-3); stroke-width:1.4; }
  .hole { fill:var(--panel); stroke:var(--ink-3); stroke-width:1.4; }
  .edge { fill:none; stroke:var(--ink-3); stroke-width:3; }
  button[aria-pressed="true"] .edge { stroke:var(--ink); }
  .touch { fill:var(--ink-3); }
  button[aria-pressed="true"] .touch { fill:var(--accent); }
  .group { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1.4fr); align-items:center; gap:8px; }
  .group:has(.list) { grid-template-columns:1fr; }
  .group .lbl { font-weight:600; font-size:var(--t-sm); }
  details { border-block:1px solid var(--line); }
  summary { display:flex; flex-wrap:wrap; align-items:center; align-content:center; gap:2px 8px; min-height:48px; padding:6px 0; font-size:var(--t-sm); cursor:pointer; list-style:none; }
  summary span { font-weight:600; }
  summary span::before { content:'›'; display:inline-block; width:14px; color:var(--ink-3); transition:transform .15s; }
  details[open] summary span::before { transform:rotate(90deg) translate(-1px, 3px); }
  summary small { color:var(--ink-3); font-variant-numeric:tabular-nums; }
  details[open] summary small { display:none; }
  .taken { display:flex; align-items:center; gap:8px; }
  .taken span { display:grid; place-items:center; width:32px; height:32px; border:1px solid var(--line); border-radius:50%; font-size:var(--t-sm); font-weight:600; color:var(--ink-3); }
  .taken .next { border-color:var(--ink); color:var(--ink); }
  .taken .done { border-color:var(--ok); background:var(--ok); color:var(--panel); }
  .measure .again { margin-left:auto; padding:0 8px; border:0; background:none; color:var(--ink-2); }
  dl { display:grid; grid-template-columns:auto 1fr; gap:6px 12px; margin:0; font-variant-numeric:tabular-nums; }
  dt { color:var(--ink-2); font-size:var(--t-sm); }
  dd { margin:0; text-align:right; font-weight:600; }
</style>
