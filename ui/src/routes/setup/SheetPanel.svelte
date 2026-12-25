<script lang="ts">
  // The sheet the job is cut from: its size, turned a quarter, moved under
  // the parts by dragging it on the drawing. Its front-left corner is what
  // the origin stands for unless a point was picked in the drawing. Where it
  // lies on the bed is set beside the axes, on the Run page.
  import { t } from '../../i18n/index';
  import SheetSizePicker from '../../components/SheetSizePicker.svelte';
  import { api } from '../../api/client';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { explain } from '../../lib/format';
  import { frameOf } from '../../lib/frame';
  import { distance, unitLabel } from '../../lib/units.svelte';
  import { sketchStore } from '../../sketch/store.svelte';
  import { emptySketch } from '../../sketch/model';

  const draft = $derived(server.doc!.draft!);
  const stock = $derived(draft.nesting?.stock);
  const rect = $derived(stock?.kind === 'rectangle' ? stock.bounds : null);
  const bed = frameOf(server.doc!).bed;
  let width = $state(bed ? bed.maxX - bed.minX : 3000);
  let height = $state(bed ? bed.maxY - bed.minY : 1500);
  $effect(() => { if (rect) { width = rect.max.x - rect.min.x; height = rect.max.y - rect.min.y; } });
  let busy = $state(false);

  async function apply(w: number, h: number, min?: [number, number]): Promise<void> {
    busy = true;
    try { await api.setStock({ kind: 'rectangle', width: w, height: h, min }); }
    catch (e) { ui.say(explain(e), true); }
    finally { busy = false; }
  }
  /** The size typed in, keeping the sheet where it lies. */
  const place = () => apply(width, height, rect ? [rect.min.x, rect.min.y] : undefined);
  /** A quarter turn about its front-left corner. */
  const turn = () => { if (rect) void apply(rect.max.y - rect.min.y, rect.max.x - rect.min.x, [rect.min.x, rect.min.y]); };
  const corner = $derived(draft.sheet_corner);
  /** A blank sketch for a sheet of any shape; the sketch takes it back as this job's sheet. */
  function sketchSheet(): void {
    sketchStore.begin(emptySketch(), t('Special sheet'), 'new');
    ui.sheetSketch = true;
    ui.tab = 'sketch';
  }
  async function remove(): Promise<void> {
    busy = true;
    try { await api.setStock({ kind: 'clear' }); ui.say(t('Sheet removed · Undo brings it back')); }
    catch (e) { ui.say(explain(e), true); }
    finally { busy = false; }
  }
</script>

<div class="feat-head">
  <h2 class="feat-title">{t("Sheet")}</h2>
  <button class="btn btn-ghost" onclick={() => (ui.setupPanel = null)}>{t("Close")}</button>
</div>
<p class="feat-desc">{t("The sheet the job is cut from. Where it lies on the bed is set in Run, beside the axes.")}</p>

{#if rect}
  <p class="sheet-now"><strong>{distance(rect.max.x - rect.min.x)} × {distance(rect.max.y - rect.min.y)} {unitLabel('mm')}</strong><small>{t("Sheet origin")}: {#if corner}X {distance(corner[0])} · Y {distance(corner[1])} {unitLabel('mm')}{:else}{t("moves with the job origin")}{/if}</small></p>
{:else if stock}
  <div class="special">
    <p><strong>{t("Special sheet in use")}</strong> · {t("The dashed outline on the drawing is the sheet; nothing more to confirm.")}</p>
    <p class="muted">{t("Parts must keep the edge margin inside it: nest them onto the sheet, or move them in.")}</p>
    <button class="btn btn-primary block" onclick={() => (ui.setupPanel = 'nest')}>{t("Nest parts onto this sheet")}</button>
    <div class="row">
      <button class="btn btn-ghost" disabled={busy} onclick={sketchSheet}><i class="ic ic-plus"></i>{t("Sketch another special sheet")}</button>
      <button class="btn btn-ghost" disabled={busy} onclick={remove}><i class="ic ic-trash"></i>{t("Remove sheet")}</button>
    </div>
  </div>
{/if}

<div class="stack">
  {#if stock && !rect}<h3 class="other">{t("Use a rectangular sheet instead")}</h3>{:else}
  <button class="btn btn-ghost block" disabled={busy} onclick={sketchSheet}><i class="ic ic-plus"></i>{t("Sketch a special sheet")}</button>{/if}
  <SheetSizePicker bind:width bind:height disabled={busy} />
  <button class="btn btn-primary lg block" disabled={busy || width <= 0 || height <= 0} onclick={place}>
    {rect ? t("Change sheet size") : t("Add sheet")}
  </button>
  {#if rect}
    <div class="row">
      <button class="btn btn-ghost" disabled={busy} onclick={turn}><i class="ic ic-rotate"></i>{t("Turn 90°")}</button>
      <button class="btn btn-ghost" disabled={busy} onclick={remove}><i class="ic ic-trash"></i>{t("Remove sheet")}</button>
    </div>
  {/if}
</div>

<style>
  .stack { display:grid; gap:10px; }
  .row { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .special { display:grid; gap:8px; padding:10px 12px; margin-bottom:12px; border:1px solid var(--accent); border-radius:12px; background:var(--panel-2); }
  .special p { margin:0; }
  .other { margin:6px 0 0; font-size:var(--t-sm); color:var(--ink-3); }
  .sheet-now { display:grid; gap:2px; margin:4px 0 10px; font-size:var(--t-lg); font-variant-numeric:tabular-nums; }
  .sheet-now small { font-size:var(--t-sm); color:var(--ink-3); }
</style>
