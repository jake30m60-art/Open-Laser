<script lang="ts">
  import { t } from '../../i18n/index';

  import { quantity as measure } from '../../lib/units.svelte';
  import { onDestroy, untrack } from 'svelte';
  import StockChooser from '../../components/StockChooser.svelte';
  import { api } from '../../api/client';
  import type { NestLive, NestSettings, NestView, NestSheetPreview, StockSource } from '../../api';
  import { sheetLabel, boundsLabel } from '../../lib/sheet-sizes';
  import { current, oneMore } from '../../lib/stock-plan';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { explain, plural } from '../../lib/format';
  import { frameOf } from '../../lib/frame';
  import { crossRoom, tableFit } from '../../lib/sections';
  let { selectedContours, onselectall }: { selectedContours: number[]; onselectall: () => void } = $props();
  const draft = $derived(server.doc!.draft!);
  const effectiveSelection = $derived(selectedContours.length ? selectedContours : draft.groups.length === 1 ? draft.groups[0]! : []);
  const selected = $derived(draft.groups.filter(g => g.some(i => effectiveSelection.includes(i))).length);
  let settings = $state<NestSettings>({ spacing: 3, margin: 3, remnant_clearance: 10, rotation: 'any' });
  let seconds = $state(10), page = $state(0);
  /** Most copies one request may ask for: the server's own limit. */
  const MAX_COPIES = 100000;
  /** At zero spacing, cut the edges touching parts share once. */
  let commonEdges = $state(true);
  const flush = $derived(settings.spacing === 0);
  /** Copies wanted of each part, by its first contour; a part not listed is nested once. */
  let quantities = $state<Record<number, number>>({});
  /** The one part selected, whose quantity the keypad edits. */
  const part = $derived(selected === 1 ? draft.groups.find(g => g.some(i => effectiveSelection.includes(i))) ?? null : null);
  const quantity = $derived(part ? quantities[part[0]!] ?? 1 : 1);
  /** Parts given more than one copy, for the request and the summary. */
  const extra = $derived(draft.groups
    .map(g => ({ contours: [...g], quantity: quantities[g[0]!] ?? 1 }))
    .filter(q => q.quantity > 1));
  const total = $derived(draft.groups.length + extra.reduce((sum, q) => sum + q.quantity - 1, 0));
  let result = $state<NestView | null>(null), previewPage = $state<NestSheetPreview | null>(null);
  /** The running search's arrangement, updated as it improves. */
  let live = $state<NestLive | null>(null);
  let busy = $state(false), stockOpen = $state(false), cancelling = $state(false), error = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let active = true, initial = '';
  const stale = $derived(result !== null && result.revision !== draft.revision);
  /** Sheets found replace the open sheet of an unsaved set, so they are
   *  numbered from it. */
  const first = $derived(draft.sheets?.pages.every((p) => !p.job) ? draft.sheets.active : 0);
  const ready = $derived(!!result?.preview && !result.running && !stale);
  const stock = $derived(draft.nesting?.stock);
  const library = $derived(server.doc!.library);
  /** The sheet chosen for the drawing starts the list, once; nothing else
   *  is added unasked. A drawing outline is sent as no list at all. */
  const own = $derived<StockSource[]>(stock?.kind === 'rectangle'
    ? [{ kind: 'sheet', width: stock.bounds.max.x - stock.bounds.min.x, height: stock.bounds.max.y - stock.bounds.min.y, count: 0 }]
    : stock?.kind === 'remnant' ? [{ kind: 'remnant', id: stock.reference }] : []);
  /** The operator's own list once they change it. */
  let chosen = $state<StockSource[] | null>(null);
  const plan = $derived(current(chosen ?? own, library.stock, library.remnants));
  /** A sheet longer than the table is cut in sections, and their crosses need
   *  a free strip at its sides. */
  const outsize = $derived.by(() => {
    const { bed } = frameOf(server.doc!);
    return !!bed && plan.some((source) => {
      const size = source.kind === 'sheet' ? source : source.kind === 'stock' ? library.stock.find((i) => i.id === source.id) : null;
      const [x, y] = !size ? [0, 0] : 'width_mm' in size ? [size.width_mm, size.height_mm] : [size.width, size.height];
      return ['divide', 'turn-divide'].includes(tableFit([x, y], [bed.maxX - bed.minX, bed.maxY - bed.minY]));
    });
  });
  const crossMargin = crossRoom();
  /** The chosen sheets filled up: the operator picks the next. */
  const full = $derived(!!result && !result.running && result.needs_sheets && !stale);
  const more = $derived(oneMore(plan.at(-1), library.stock));
  /** Nesting starts again once the next sheet is chosen. */
  let resume = false;
  /** The plan a shown result was searched with, for its sheet labels. */
  let searched = $state<StockSource[]>([]);
  /** What a source is, in words: a title and a line under it. */
  function describe(source: StockSource | undefined): { title: string; detail: string } {
    if (!source) return stock?.kind === 'outline'
      ? { title: t("Drawing outline"), detail: t('One sheet · not cut') }
      : { title: t("No sheets yet"), detail: t('Add the sheets to nest on') };
    if (source.kind === 'remnant') {
      const sheet = library.remnants.find((r) => r.id === source.id);
      return { title: sheet?.name ?? t('Remnant'), detail: sheet
        ? `${t('Remnant')} · ${boundsLabel(sheet.bounds)}`
        : t('No longer available') };
    }
    if (source.kind === 'stock') {
      const item = library.stock.find((i) => i.id === source.id);
      return item
        ? { title: sheetLabel(item.width_mm, item.height_mm), detail: t('Rack · {0} of {1}', source.count, item.quantity) }
        : { title: t("Rack sheets"), detail: t('No longer on the rack') };
    }
    return { title: sheetLabel(source.width, source.height), detail: source.count ? t('New · {0}', plural(source.count, 'sheet')) : t('New · as many as needed') };
  }
  /** Sheets added to the list; they replace a drawing outline, which Undo brings back. */
  async function add(source: StockSource): Promise<void> {
    if (stock?.kind === 'outline') {
      try {
        await api.setStock({ kind: 'clear' });
        ui.say(t("Outline replaced · Undo restores it"));
      } catch (e) { error = explain(e); return; }
    }
    edit([...plan, source]);
    if (resume) { resume = false; void start(); }
  }
  /** One more of the last sheet, then nest again. */
  function addOne(): void {
    if (!more) return;
    edit([...plan.slice(0, -1), more]);
    void start();
  }
  function chooseNext(): void {
    resume = true;
    stockOpen = true;
  }
  const origin = (source: StockSource | undefined) =>
    source?.kind === 'stock' ? ` · ${t('from the rack')}` : source?.kind === 'sheet' ? ` · ${t('new')}` : '';
  function edit(next: StockSource[]): void {
    chosen = current(next, library.stock, library.remnants);
    invalidate();
  }
  /** Several parts taken together, such as the letters of a lettering:
   *  grouped into one part, which then gets the quantity. */
  async function asOne(count: number): Promise<void> {
    const contours = draft.groups.filter(g => g.some(i => effectiveSelection.includes(i))).flat();
    try {
      await api.group(contours, true);
      // Keyed by every contour: whichever the merged part lists first counts,
      // once the drawing shows it grouped.
      for (const c of contours) quantities[c] = count;
      ui.say(t('Grouped as one part · Undo ungroups it'));
    } catch (e) { error = explain(e); }
  }
  function setCount(index: number, count: number): void {
    const source = plan[index];
    if (source?.kind === 'sheet') {
      // 0 lets the search take as many as the parts need.
      edit(plan.map((s, i) => i === index ? { ...source, count: Math.min(500, Math.max(0, Math.round(count))) } : s));
      return;
    }
    if (source?.kind !== 'stock') return;
    const onHand = library.stock.find((i) => i.id === source.id)?.quantity ?? 0;
    edit(plan.map((s, i) => i === index ? { ...source, count: Math.min(onHand, Math.max(1, Math.round(count))) } : s));
  }
  const quantityTitle = $derived(selected === 1 ? t('Selected part quantity') : selected > 1 ? t('{0} selected parts as one part', selected) : t('{0} parts on this sheet', draft.groups.length));
  const quantityHint = $derived(selected === 1
    ? t('Including this one')
    : selected > 1 ? t('Tap the number: they are grouped and nest as one')
    : extra.length ? t('{0} in all · tap a part to change its quantity', plural(total, 'part')) : t('Tap a part to set its quantity'));
  const liveNote = $derived(live
    ? t('Showing sheet {0}', first + live.sheet)
    : '');
  const rotations: [NestSettings['rotation'], string, string][] = [
    ['any', t('Dense'), t('Any angle')],
    ['half_turn', t('Keep grain'), '0° / 180°'],
    ['across', t('Across grain'), '90° / 270°'],
    ['fixed', t('Fixed'), t('No rotation')],
  ];
  $effect(() => {
    const key = `${draft.generation}/${draft.job ?? ''}/${draft.sheets?.active ?? 0}`;
    if (key === initial) return;
    initial = key;
    chosen = null;
    quantities = {};
    untrack(() => {
      settings = structuredClone(
        $state.snapshot(draft.nesting?.settings) ?? { spacing: 3, margin: 3, remnant_clearance: 10, rotation: 'any' });
    });
  });
  $effect(() => {
    const display = previewPage ?? (result
      ? { preview: result.preview, stock_outline: result.stock_outline, stock_cutouts: result.stock_cutouts }
      : null);
    ui.nestPreview = ready ? display?.preview ?? null : null;
    ui.nestStock = ready && display ? { outline: display.stock_outline, cutouts: display.stock_cutouts } : null;
    ui.nestLive = result?.running && !stale ? live : null;
  });
  function invalidate(): void {
    result = null; previewPage = null; live = null; error = ''; page = 0;
  }
  function number(label: string, value: number, unit: string, change: (value: number) => void): void {
    osk.number(label, value, unit, v => { change(v); invalidate(); });
  }
  function setRotation(rotation: NestSettings['rotation']): void {
    settings.rotation = rotation;
    invalidate();
  }
  function setSeconds(duration: number): void {
    seconds = duration;
    invalidate();
  }
  async function poll(id: number): Promise<void> {
    if (!active) return;
    try {
      // Only a newer arrangement comes back; the search shows at most five a second.
      const next = await api.nestStatus(id, live ? result?.live_serial : undefined);
      if (!active || result?.id !== id) return;
      result = next;
      if (next.live) live = next.live;
      if (next.running) timer = setTimeout(() => { void poll(id); }, 250);
      else { live = null; cancelling = false; error = next.needs_sheets ? '' : explain(next.error ?? ''); }
    }
    catch (e) { error = explain(e); cancelling = false; }
  }
  async function start(): Promise<void> {
    if (busy || result?.running) return;
    if (!plan.length && stock?.kind !== 'outline') { chooseNext(); return; }
    if (extra.some(q => !Number.isInteger(q.quantity) || q.quantity > MAX_COPIES)) {
      error = t('Enter a whole quantity from 1 to {0}.', MAX_COPIES);
      return;
    }
    busy = true; error = ''; ui.nestPicking = false; previewPage = null; page = 0;
    live = null;
    try {
      searched = $state.snapshot(plan);
      result = await api.nest(
        { contours: effectiveSelection, quantity: 1, quantities: extra, settings: $state.snapshot(settings), seconds, stock: searched,
          common_edges: flush && commonEdges },
        draft.revision);
      timer = setTimeout(() => { if (result) void poll(result.id); }, 200);
    }
    catch (e) { error = explain(e); } finally { busy = false; }
  }
  async function show(index: number): Promise<void> {
    if (!result || busy || index === page) return;
    busy = true;
    try { previewPage = await api.nestSheet(result.id, index); page = index; }
    catch (e) { error = explain(e); } finally { busy = false; }
  }
  async function cancel(): Promise<void> {
    if (!result) return;
    cancelling = true;
    try {
      await api.cancelNest(result.id);
      live = null; ui.nestPreview = null; ui.nestStock = null; ui.nestLive = null;
    }
    catch (e) { error = explain(e); cancelling = false; }
  }
  async function apply(): Promise<void> {
    if (!result || stale || busy) return;
    busy = true;
    try {
      const count = result.total, sheets = result.sheets.length;
      await api.applyNest(result.id);
      invalidate();
      ui.selectionEpoch++;
      ui.setupPanel = null;
      ui.say(t("{0} on {1} · Undo restores the previous layout", plural(count, 'part'), plural(sheets, 'sheet')));
    }
    catch (e) { error = explain(e); } finally { busy = false; }
  }
  onDestroy(() => {
    active = false;
    clearTimeout(timer);
    ui.nestPreview = null; ui.nestStock = null; ui.nestLive = null; ui.nestPicking = false;
    if (result) void api.cancelNest(result.id).catch(() => undefined);
  });
</script>

<div class="nest-panel">
<div class="feat-head">
  <h2>{ready ? t("Review sheets") : t("Nest parts")}</h2>
  <button class="btn btn-ghost" onclick={() => ui.setupPanel = null}>{t("Close")}</button>
</div>
<div class="nest-scroll">
{#if ready && result}
  <div class="result-summary">
    <strong>{plural(result.total, 'part')}</strong>
    <span>{t('All placed on {0}', plural(result.sheets.length, 'sheet'))}</span>
  </div>
  <div class="preview-pages" role="group" aria-label={t("Nesting preview sheets")}>
    {#each result.sheets as sheet, i}
      <button class:on={page === i} aria-pressed={page === i} disabled={busy} onclick={() => show(i)}>
        <strong>{t("Sheet")} {first + sheet.number}</strong>
        <span>{plural(sheet.parts, 'part')} · {Math.round(sheet.coverage * 100)}%</span>
        <small>{describe(searched[sheet.source]).title}{origin(searched[sheet.source])}</small>
      </button>
    {/each}
  </div>
  {#if result.notice}<p class="nest-note warn" role="status">{explain(result.notice)}</p>{/if}
  <p class="nest-note">{t("After applying, switch sheets above the drawing.")}</p>
{:else if result?.running}
  <div class="searching" role="status">
    <strong>{cancelling ? t("Cancelling…") : t("Arranging your sheets")}</strong>
    <p>{result.placed < result.total ? t("{0} of {1} parts placed", result.placed, result.total) : t("All placed · packing tighter")}</p>
    <div class="bar" class:working={!cancelling} role="progressbar" aria-label={t("Parts placed")}
      aria-valuenow={result.placed} aria-valuemin={0} aria-valuemax={result.total}>
      <span style:width="{result.total ? Math.max(4, result.placed / result.total * 100) : 4}%"></span>
    </div>
    <p>{liveNote}</p>
    <button class="btn lg block" disabled={cancelling} onclick={cancel}>{t("Cancel nesting")}</button>
  </div>
{:else}
  <fieldset disabled={busy}>
    <div class="stock-plan">
      <h3>{t("Sheets, filled in order")}</h3>
      {#each plan.length ? plan : [undefined] as source, i}
        {@const said = describe(source)}
        <div class="plan-row">
          <span class="plan-name"><strong>{said.title}</strong>{#if said.detail}<small>{said.detail}</small>{/if}</span>
          {#if source?.kind === 'stock'}
            <button class="plan-count" aria-label={t("Sheets to use")}
              onclick={() => osk.number(t('Rack sheets to use'), source.count, 'sheets', (v) => setCount(i, v))}>{source.count}</button>
          {:else if source?.kind === 'sheet'}
            <button class="plan-count" aria-label={t("New sheets to use")}
              title={t("0 = as many as needed")}
              onclick={() => osk.number(t('New sheets to use · 0 = auto'), source.count, 'sheets', (v) => setCount(i, v))}>{source.count || t("Auto")}</button>
          {/if}
          {#if source}
            <button class="plan-remove" aria-label={t("Leave out")} onclick={() => edit(plan.filter((_, j) => j !== i))}><i class="ic ic-x"></i></button>
          {/if}
        </div>
      {/each}
      <button class="btn btn-ghost add-sheets" onclick={() => stockOpen = true}><i class="ic ic-plus"></i>{t("Add sheets")}</button>
      {#if full && result}
        <div class="full" role="alert">
          <strong>{t('{0} of {1} parts fit', result.placed, result.total)}</strong>
          <span>{t("The sheets are full. Choose the next sheet for the rest.")}</span>
          {#if more}
            {@const said = describe(plan.at(-1))}
            <button class="btn btn-primary lg block" onclick={addOne}>{t('Add one more: {0}', said.title)}</button>
          {/if}
          <button class="btn btn-ghost lg block" onclick={chooseNext}>{t("Choose another sheet")}</button>
        </div>
      {/if}
    </div>
    {#if ui.nestPicking}
      <p class="pick-hint">{t("Tap the closed sheet outline on the drawing.")}<button
        class="btn btn-ghost" onclick={() => ui.nestPicking = false}>{t("Cancel")}</button></p>
    {/if}
    <div class="quantity">
      <span>{quantityTitle}<small>{quantityHint}</small></span>
      {#if selected === 1}
        <button class="number" onclick={() => { const key = part![0]!; number(t('Part quantity'), quantity, 'copies', v => quantities[key] = v); }}>{quantity}</button>
      {:else if selected > 1}
        <button class="number" title={t("The selected parts nest as one, as a lettering")} onclick={() => number(t('Quantity of the selection as one part'), 1, 'copies', v => void asOne(v))}>1</button>
      {:else}
        <button class="btn btn-ghost" onclick={onselectall}>{t("Select all")}</button>
      {/if}
    </div>
    <div class="distances">
      <button class="value" onclick={() => number(t('Distance between parts'), settings.spacing, 'mm', v => settings.spacing = v)}>
        <span>{t("Part spacing")}</span>
        <strong>{measure(settings.spacing, 'mm')}</strong>
      </button>
      <button class="value" onclick={() => number(t('Sheet edge margin'), settings.margin, 'mm', v => settings.margin = v)}>
        <span>{t("Edge margin")}</span>
        <strong>{measure(settings.margin, 'mm')}</strong>
      </button>
    </div>
    {#if outsize && settings.margin < crossMargin}
      <div class="notice warn crosses">
        <span>{t("Larger than the table: Large format engraves its crosses at the sides of the sheet and needs {0} edge margin for them.", measure(crossMargin, 'mm'))}</span>
        <button class="btn btn-ghost" onclick={() => { settings.margin = crossMargin; invalidate(); }}>{t("Set {0} edge margin", measure(crossMargin, 'mm'))}</button>
      </div>
    {/if}
    {#if flush}
      <label class="common">
        <input type="checkbox" bind:checked={commonEdges} onchange={invalidate} />
        <span>{t("Cut shared edges once")}<small>{t("At 0 mm, rectangular parts are laid edge to edge and each shared edge is cut only once.")}</small></span>
      </label>
    {/if}
    {#if plan.some((source) => source.kind === 'remnant') || stock?.kind === 'remnant'}
      <button
        class="value remnant-buffer"
        onclick={() => number(t('Extra remnant clearance'), settings.remnant_clearance, 'mm', v => settings.remnant_clearance = v)}>
        <span>{t("Extra remnant clearance")}<small>{t("Old cutouts + sheet edge")}</small></span>
        <strong>{measure(settings.remnant_clearance, 'mm')}</strong>
      </button>
    {/if}
    <h3>{t("Rotation & grain")}</h3>
    <div class="rotations">
      {#each rotations as [rotation, title, detail]}
        <button aria-pressed={settings.rotation === rotation} onclick={() => setRotation(rotation)}>
          <strong>{title}</strong>
          <small>{detail}</small>
        </button>
      {/each}
    </div>
    <details class="search-options">
      <summary>{t('Search time · {0} s', seconds)}</summary>
      <div class="seg">
        {#each [5, 10, 30] as duration}
          <button class:on={seconds === duration} onclick={() => setSeconds(duration)}>{t('{0} s', duration)}</button>
        {/each}
      </div>
      <small class="nest-note">{t("Large quantities are laid out in rows and columns at once; the search time is for the rest.")}</small>
    </details>
  </fieldset>
{/if}
<details class="credits">
  <summary>{t("Powered by Sparrow · credits")}</summary>
  <p><a href="https://github.com/JeroenGar/sparrow" target="_blank" rel="noreferrer">{t("Sparrow")}</a> {t("and")}
    <a href="https://github.com/JeroenGar/jagua-rs" target="_blank" rel="noreferrer">{t("jagua-rs")}</a> {t("by Jeroen Gardeyn, KU Leuven.")}
    <a href="/licenses/sparrow-MIT.txt" target="_blank" rel="noreferrer">{t("MIT")}</a> /
    <a href="/licenses/jagua-rs-MPL-2.0.txt" target="_blank" rel="noreferrer">{t("MPL-2.0")}</a>.</p>
</details>
</div>
<!-- Beside the button that was pressed, wherever the options are scrolled to. -->
{#if error || (stale && !ready && !result?.running)}
  <p class="error" role="alert">{error || t("The drawing changed. Preview again.")}</p>
{/if}
{#if ready && result}
  <div class="nest-actions">
    <button class="btn btn-primary lg block primary" disabled={busy} onclick={apply}>{t("Use this layout")}</button>
    <button class="btn btn-ghost lg block" disabled={busy} onclick={invalidate}>{t("Back to nesting options")}</button>
  </div>
{:else if !result?.running}
  <div class="nest-actions">
    <button class="btn btn-primary lg block primary" disabled={busy || ui.nestPicking} onclick={start}>
      {busy ? t('Preparing…') : t("Preview sheets")}
    </button>
  </div>
{/if}
</div>
{#if stockOpen}
  <StockChooser onclose={() => { stockOpen = false; resume = false; }} onselected={() => { chosen = null; invalidate(); }}
    taken={plan.flatMap((s) => s.kind === 'stock' ? [s.id] : [])} onadd={add} />
{/if}

<style>
  .remnant-buffer { width:100%; margin-top:10px; } .remnant-buffer small { display:block; max-width:230px; margin-top:5px; font-size:var(--t-sm); line-height:1.5; color:var(--ink-3); font-weight:400; }
  .nest-panel { flex:1; min-height:0; display:flex; flex-direction:column; gap:16px; }
  .feat-head { flex-shrink:0; }
  .feat-head button { min-height:48px; }
  .nest-scroll { flex:1; min-height:0; overflow-y:auto; padding-right:3px; }
  .nest-actions { flex-shrink:0; display:grid; gap:10px; padding-top:14px; border-top:1px solid var(--line); }
  fieldset { border:0; padding:0; margin:0; min-width:0; }
  .stock-plan h3 { margin:0 0 8px; }
  .plan-row { display:flex; align-items:center; gap:8px; padding:8px 0; border-top:1px solid var(--line); }
  .plan-name { flex:1; min-width:0; display:grid; gap:4px; }
  .plan-name strong { font-size:var(--t-base); overflow-wrap:anywhere; }
  .plan-name small { font-size:var(--t-sm); color:var(--ink-3); line-height:1.5; }
  .plan-count { min-width:52px; min-height:44px; border:1px solid var(--line); border-radius:9px; background:var(--panel-2); color:var(--ink); font-size:var(--t-lg); cursor:pointer; }
  .plan-remove { min-width:44px; min-height:44px; border:0; background:transparent; color:var(--ink-3); cursor:pointer; }
  .add-sheets { min-height:48px; margin-top:6px; }
  .full { display:grid; gap:10px; margin-top:18px; padding:14px; border:1px solid var(--warn); border-radius:12px; background:var(--warn-soft); }
  .full strong { font-size:var(--t-lg); }
  .full span { font-size:var(--t-sm); color:var(--ink-2); line-height:1.5; }
  .quantity { display:flex; align-items:center; justify-content:space-between; gap:16px; margin:24px 0; font-size:var(--t-sm); } .quantity small { display:block; font-size:var(--t-sm); color:var(--ink-3); margin-top:7px; line-height:1.6; }
  .number { min-width:76px; min-height:58px; border:1px solid var(--line); background:var(--panel-2); color:var(--ink); font-size:var(--t-xl); border-radius:10px; cursor:pointer; }
  .crosses { display:grid; gap:10px; margin-top:12px; }
  .distances, .rotations { display:grid; grid-template-columns:1fr 1fr; gap:10px; }
  .value, .rotations button { border:1px solid var(--line); border-radius:9px; background:var(--panel-2); color:var(--ink); text-align:left; padding:15px; cursor:pointer; min-height:74px; }
  .value span { display:block; color:var(--ink-3); font-size:var(--t-sm); margin-bottom:10px; }
  .value strong { font-size:var(--t-lg); }
  h3 { margin:24px 0 12px; color:var(--ink-2); text-transform:none; letter-spacing:0; font-size:var(--t-sm); }
  .rotations strong { font-size:var(--t-sm); }
  .rotations small { display:block; margin-top:8px; font-size:var(--t-sm); color:var(--ink-3); }
  .rotations button[aria-pressed="true"] { border-color:var(--accent); color:var(--accent); background:var(--accent-soft); }
  .nest-note.warn { color:var(--warn); }
  .common { display:flex; gap:12px; align-items:flex-start; margin-top:12px; padding:12px; border:1px solid var(--line); border-radius:9px; background:var(--panel-2); cursor:pointer; font-size:var(--t-sm); }
  .common input { width:22px; height:22px; flex-shrink:0; }
  .common small { display:block; margin-top:6px; color:var(--ink-3); line-height:1.5; }
  .nest-note { color:var(--ink-3); font-size:var(--t-sm); line-height:1.7; margin:16px 0; }
  .search-options summary { cursor:pointer; min-height:48px; display:flex; align-items:center; color:var(--ink-3); font-size:var(--t-sm); }
  .search-options .seg button { min-height:48px; }
  .primary { min-height:58px; }
  .result-summary { display:grid; gap:10px; padding:18px 0 24px; }
  .result-summary strong { font-size:var(--t-xl); }
  .result-summary span { font-size:var(--t-sm); line-height:1.6; color:var(--ink-3); }
  .preview-pages { display:grid; grid-template-columns:1fr 1fr; gap:10px; max-height:360px; overflow:auto; padding:2px; }
  .preview-pages button { min-height:84px; padding:14px; text-align:left; border:1px solid var(--line); border-radius:9px; background:var(--panel-2); color:var(--ink); cursor:pointer; }
  .preview-pages span, .preview-pages small { display:block; font-size:var(--t-sm); margin-top:9px; color:var(--ink-3); }
  .preview-pages .on { border-color:var(--accent); background:var(--accent-soft); }
  .searching { padding:40px 0; }
  .searching strong { font-size:var(--t-lg); }
  .searching p { color:var(--ink-3); font-size:var(--t-sm); }
  /* A sheen crosses the fill while the search runs, so a pause between arrangements never looks hung. */
  .bar { height:8px; margin:12px 0; border-radius:4px; background:var(--panel-2); overflow:hidden; }
  .bar span { position:relative; display:block; height:100%; border-radius:4px; background:var(--accent); overflow:hidden; transition:width .3s; }
  .bar.working span::after { content:''; position:absolute; inset:0; background:linear-gradient(90deg, transparent, rgba(255,255,255,.45), transparent); transform:translateX(-100%); animation:sheen 1.4s ease-in-out infinite; }
  @keyframes sheen { to { transform:translateX(100%); } }
  @media (prefers-reduced-motion: reduce) { .bar.working span::after { animation:none; } }
  .error { flex-shrink:0; margin:0; padding:10px 14px; border-radius:9px; background:var(--warn-soft); color:var(--warn); font-size:var(--t-sm); line-height:1.65; }
  .pick-hint { font-size:var(--t-sm); color:var(--accent); line-height:1.7; }
  .pick-hint button { min-height:44px; width:100%; margin-top:7px; }
  .credits { margin-top:22px; color:var(--ink-3); font-size:var(--t-sm); line-height:1.7; } .credits summary { cursor:pointer; padding:10px 0; } .credits a { color:inherit; text-decoration:underline; }
</style>
