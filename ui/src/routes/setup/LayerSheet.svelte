<script lang="ts">
  import { materialLabel } from '../../lib/materials';
  import { andDetail } from '../../lib/recipe-choice';
  import { t as tr } from '../../i18n/index';

  // One layer, as LightBurn's cut settings have it: its colour and name,
  // whether it runs and shows, whether it cuts through or marks the
  // surface, the recipe it runs under, and its machining. Every change
  // applies at once; Undo takes it back.
  import { untrack } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import { api } from '../../api/client';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { explain, plural, recipeLabel } from '../../lib/format';
  import { gasLabel } from '../../lib/gas-names';
  import { quantity } from '../../lib/units.svelte';
  import { materialsOf } from '../../lib/materials';
  import { fillOf, isEngraving, offsetAt, sameMaterial } from '../../lib/engraving';
  import { defaultFill, hasOwn, layerLabel, PALETTE, setFill, swatchColor } from '../../lib/drawing-layers';
  import Stepper from '../../components/params/Stepper.svelte';
  import Toggle from '../../components/params/Toggle.svelte';
  import FillSettings from './FillSettings.svelte';
  import { imageLayers } from '../../lib/images';
  import { scanOffsets } from '../../stores/scan-offsets.svelte';
  import { featureEdits } from '../../stores/feature-edits';
  import type { Fill, LayerChange, LayerMode } from '../../api';

  let { name: initial, onclose }: { name: string; onclose: () => void } = $props();
  // Renaming changes the layer's name, so the sheet follows it.
  let name = $state(untrack(() => initial));
  const draft = $derived(server.doc!.draft!);
  const layer = $derived(draft.layers.find((l) => l.name === name) ?? null);
  // Gone, as Undo can make it; a rename in flight has it briefly missing.
  $effect(() => { if (!layer && !busy) onclose(); });
  // Kept while the preview is worked out again, so the picture settings stay.
  let lastPictures = new Set<string>();
  const pictures = $derived.by(() => (draft.preview ? (lastPictures = imageLayers(draft.preview)) : lastPictures));
  const own = $derived(hasOwn(featureEdits.value(draft), name));
  // The job's laser's recipes, by material; the job's material first. A
  // marked layer is offered engraving recipes only, a cut layer cutting ones.
  const library = $derived.by(() => {
    const job = draft.recipe;
    const all = (server.doc?.library.recipes ?? []).filter((r) => !job || r.laser === job.laser);
    const sorted = (list: typeof all) => materialsOf(list).sort((a, b) => Number(sameMaterial(b.name, job?.name)) - Number(sameMaterial(a.name, job?.name)) || a.name.localeCompare(b.name));
    return { engraving: sorted(all.filter(isEngraving)), cutting: sorted(all.filter((r) => !isEngraving(r))) };
  });
  const groups = $derived(layer?.mode === 'mark'
    ? [[tr("Engraving"), library.engraving]] as const
    : [[tr("Cutting"), library.cutting]] as const);
  let coloring = $state(false);
  let busy = $state(false);

  async function change(...edits: LayerChange[]): Promise<void> {
    busy = true;
    try {
      for (const edit of edits) {
        await api.changeLayers(edit);
        if (edit.kind === 'rename') name = edit.to;
      }
    } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
  }
  function rename(): void {
    osk.text(tr("Layer name"), layerLabel(name), (to) => {
      const next = to.trim();
      if (!next || next === name || next === layerLabel(name)) return;
      void change({ kind: 'rename', from: name, to: next });
    });
  }
  function color(value: string | null): void {
    coloring = false;
    const rgb = value ? ([1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16)) as [number, number, number]) : null;
    void change({ kind: 'color', layer: name, color: rgb });
  }
  const setMode = (mode: LayerMode) => { if (layer && layer.mode !== mode) void change({ kind: 'mode', layer: name, mode }); };
  /** A recipe, or the material when `null`; choosing one also turns the layer on. */
  function use(recipe: string | null): void {
    const edits: LayerChange[] = [];
    if (!layer?.output) edits.push({ kind: 'output', layer: name, on: true });
    edits.push({ kind: 'recipe', layer: name, recipe });
    // An engraving recipe brings its lines: a marked layer fills with them.
    const chosen = server.doc?.library.recipes.find((r) => r.id === recipe);
    const engrave = layer?.mode === 'mark' && chosen && isEngraving(chosen) ? fillOf(chosen.attributes) : null;
    void change(...edits).then(() => { if (engrave) writeFill(engrave); });
  }
  const hidden = $derived(ui.drawingLayerHidden(name));
  function machining(): void {
    ui.machiningLayer = name;
    ui.setupPanel = 'leads';
    onclose();
  }
  // A mark's scan fill: engraving its closed shapes line by line.
  const fill = $derived(featureEdits.value(draft).layers?.find((l) => l.name === name)?.machining?.fill ?? null);
  function writeFill(next: Fill | null): void {
    const order = draft.layers.map((l) => l.name);
    featureEdits.change((f) => setFill(f, name, next, order)).catch((error) => ui.say(explain(error), true));
  }
  const fillWith = (change: Partial<Fill>) => { if (fill) writeFill({ ...fill, ...change }); };
  /** The speed the layer engraves at, from its recipe or the job's. */
  const speed = $derived.by(() => { const v = Number((layer?.recipe ?? draft.recipe)?.attributes['CutSpeed']); return Number.isFinite(v) && v > 0 ? v : null; });
  const offset = $derived(fill && speed ? offsetAt(scanOffsets.entries((layer?.recipe ?? draft.recipe)?.laser ?? 'fiber'), speed, fill.angle) : null);
  const usesJob = $derived(!!layer && layer.output && layer.chosen && !layer.recipe);
  const swatch = $derived(swatchColor(draft.layers, name));
</script>

{#if layer}
<Modal title={tr("Layer")} {onclose}>
  <div class="layer-sheet">
    <div class="ident">
      <button class="swatch-btn" aria-label={tr("Colour")} disabled={busy} onclick={() => (coloring = !coloring)}>
        <span class="swatch" class:mark={layer.mode === 'mark'} style:--layer={swatch}></span>
      </button>
      <button class="name" disabled={busy} onclick={rename}>
        <strong>{layerLabel(layer.name)}</strong><small>{tr("{0} · Rename", plural(layer.contours, 'shape'))}</small>
      </button>
      <button class="icon-btn" class:off={hidden} aria-label={hidden ? tr('Show on the drawing') : tr('Hide on the drawing')} onclick={() => ui.toggleDrawingLayer(name)}>
        <i class="ic {hidden ? 'ic-eye-off' : 'ic-eye'}"></i>
      </button>
    </div>
    {#if coloring}
      <div class="colors">
        {#each PALETTE as value (value)}
          <button class="color" style:--layer={value} aria-label={tr("Colour {0}", value)} onclick={() => color(value)}></button>
        {/each}
        <button class="btn btn-ghost from-file" onclick={() => color(null)}>{tr("From the file")}</button>
      </div>
    {/if}

    {#if layer.joined.length}
      <div class="setting">
        <span><strong>{tr("Put together")}</strong><small>{tr("From {0}", layer.joined.join(', '))}</small></span>
        <button class="btn btn-ghost" disabled={busy} onclick={() => change({ kind: 'split' })}>{tr("Take apart")}</button>
      </div>
    {/if}

    <div class="setting">
      <span><strong>{tr("Output")}</strong><small>{layer.output ? tr("Runs with the job") : tr("Skipped")}</small></span>
      <button class="switch" class:on={layer.output} disabled={busy} aria-label={tr("Output")}
        onclick={() => change({ kind: 'output', layer: name, on: !layer.output })}></button>
    </div>

    {#if layer.output}
      <div class="setting">
        <span><strong>{tr("Mode")}</strong><small>{layer.mode === 'cut' ? tr("Through the sheet, with the machining") : tr("Traces the surface, bare")}</small></span>
        <div class="seg" role="group" aria-label={tr("Mode")}>
          <button class:on={layer.mode === 'cut'} disabled={busy} onclick={() => setMode('cut')}>{tr("Cut")}</button>
          <button class:on={layer.mode === 'mark'} disabled={busy} onclick={() => setMode('mark')}>{tr("Mark")}</button>
        </div>
      </div>

      {#if layer.mode === 'mark'}
        <div class="setting">
          <span><strong>{tr("Fill")}</strong><small>{fill ? tr("Engraves the closed shapes line by line") : tr("Traces the outlines only")}</small></span>
          <button class="switch" class:on={!!fill} disabled={busy} aria-label={tr("Fill")}
            onclick={() => writeFill(fill ? null : defaultFill())}></button>
        </div>
        {#if fill}
          <FillSettings {fill} apply={fillWith} speed={speed} offset={offset} image={pictures.has(name)} />
        {/if}
      {/if}

      <div class="setting">
        <span><strong>{tr("Machining")}</strong><small>{own ? tr("Its own") : layer.mode === 'mark' ? tr("None") : tr("The job's")}</small></span>
        <button class="btn btn-ghost" onclick={machining}>{tr("Edit")}</button>
      </div>

      <h3 class:warn-text={!layer.chosen}>{tr("Recipe")}{layer.chosen ? '' : ` ${tr("· choose one")}`}</h3>
      <p class="recipe-note">{layer.mode === 'cut' ? tr("Cuts run on the material unless you choose another.") : tr("The material's recipe would cut through: choose an engraving or marking recipe.")}</p>
      <div class="recipes">
        {#if layer?.mode !== 'mark' || (draft.recipe && isEngraving(draft.recipe))}
        <button class="choice" class:on={usesJob} disabled={busy} onclick={() => use(null)}>
          <strong>{tr("Material")}</strong><small>{draft.recipe ? `${recipeLabel(draft.recipe)} · ${quantity(draft.recipe.attributes['CutSpeed'], 'mm/s')}` : tr("Not chosen yet")}</small>
        </button>
        {/if}
        {#each groups as [heading, materials] (heading)}
          {#if materials.length}
            <span class="group-head">{heading === tr("Engraving") ? tr("Engraving recipes") : tr("Cutting recipes")}</span>
            {#each materials as m (m.key)}
              <div class="material">
                <span class="mat-name">{materialLabel(m.name)}</span>
                <div class="chips">
                  {#each m.recipes as r (r.id)}
                    <button class="chip" class:on={layer.recipe?.id === r.id} disabled={busy} onclick={() => use(r.id)}>
                      {r.thickness_mm > 0 ? `${quantity(r.thickness_mm, 'mm')} · ` : ''}{quantity(r.attributes['CutSpeed'], 'mm/s')} · {gasLabel(r.gas)}{andDetail(r, m.recipes, ['speed'])}
                    </button>
                  {/each}
                </div>
              </div>
            {/each}
          {/if}
        {/each}
      </div>
    {/if}
  </div>
</Modal>
{/if}

<style>
  .layer-sheet { display:grid; gap:10px; }
  .ident { display:flex; align-items:center; gap:6px; min-width:0; }
  .swatch-btn, .icon-btn { flex:none; width:48px; height:48px; display:grid; place-items:center; border:1px solid var(--line); border-radius:12px; background:var(--panel-2); color:var(--ink-2); cursor:pointer; }
  .icon-btn.off { color:var(--ink-3); }
  .swatch { width:24px; height:24px; border-radius:6px; background:var(--layer); }
  .swatch.mark { background:transparent; border:3px dashed var(--layer); }
  .name { flex:1; min-width:0; min-height:48px; display:grid; gap:2px; padding:0 8px; border:0; background:transparent; color:var(--ink); text-align:left; cursor:pointer; }
  .name strong { font-size:var(--t-lg); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .name small, .setting small, .choice small { font-size:var(--t-sm); color:var(--ink-3); }
  .colors { display:grid; grid-template-columns:repeat(5, 1fr); gap:8px; }
  .color { height:44px; border:2px solid var(--line); border-radius:10px; background:var(--layer); cursor:pointer; }
  .from-file { grid-column:1 / -1; min-height:44px; }
  .setting { display:flex; align-items:center; justify-content:space-between; gap:12px; min-height:52px; padding:4px 0; border-top:1px solid var(--line); }
  .setting > span { display:grid; gap:2px; min-width:0; }
  .setting strong { font-size:var(--t-base); }
  .setting .seg { flex:none; flex-wrap:nowrap; }
  .setting .seg button { min-height:44px; padding:0 16px; }
  .setting .btn { min-height:44px; }
  h3 { margin:6px 0 0; padding-top:12px; border-top:1px solid var(--line); }
  .recipe-note { margin:-4px 0 0; font-size:var(--t-sm); color:var(--ink-3); }
  .group-head { font-size:var(--t-sm); font-weight:700; color:var(--ink-2); text-transform:uppercase; letter-spacing:.04em; margin-top:4px; }
  /* Last, and as long as it is: the whole sheet scrolls, not a box inside it. */
  .recipes { display:grid; gap:10px; }
  .choice { min-height:52px; display:grid; gap:2px; padding:8px 14px; border:1px solid var(--line); border-radius:10px; background:var(--panel-2); color:var(--ink); font:inherit; text-align:left; cursor:pointer; }
  .choice.on { border-color:var(--accent); background:var(--accent-soft); }
  .material { display:grid; gap:6px; }
  .mat-name { font-weight:700; font-size:var(--t-sm); color:var(--ink-2); }
  .chips { display:flex; flex-wrap:wrap; gap:6px; }
  .chips .chip { min-height:44px; }
</style>
