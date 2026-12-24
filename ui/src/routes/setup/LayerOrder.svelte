<script lang="ts">
  import { t } from '../../i18n/index';

  // The layers in the order the job works through them, each with what it
  // runs with when that is not the job's material. A tap opens what is set
  // for the layer; the arrows move it earlier or later.
  import { api } from '../../api/client';
  import { layerLabel, seldomCut, swatchColor } from '../../lib/drawing-layers';
  import { explain, plural, recipeLabel } from '../../lib/format';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { DraftLayer, LayerChange } from '../../api';

  const layers = $derived(server.doc?.draft?.layers ?? []);
  let busy = $state(false);

  async function change(edit: LayerChange): Promise<void> {
    if (busy) return;
    busy = true;
    try { await api.changeLayers(edit); } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
  }
  function move(index: number, by: number): void {
    const names = layers.map((layer) => layer.name);
    const other = index + by;
    if (other < 0 || other >= names.length) return;
    [names[index], names[other]] = [names[other]!, names[index]!];
    void change({ kind: 'order', layers: names });
  }
  /** Bend lines and engraving, cut through unless told otherwise. */
  const through = (layer: DraftLayer) => layer.output && layer.mode === 'cut' && seldomCut(layer.name);
  /** What a layer runs with, or what is missing. */
  const note = (layer: DraftLayer) =>
    !layer.output ? t("Output off") : !layer.chosen ? t("Recipe missing") : through(layer) ? t("is cut through like this")
    : layer.recipe ? recipeLabel(layer.recipe) : plural(layer.contours, 'contour');
</script>

<div class="card2 compact order">
  <h3>{t("Layers in cutting order")}</h3>
  <ol>
    {#each layers as layer, i (layer.name)}
      <li>
        <button class="layer" onclick={() => (ui.layerSheet = layer.name)}>
          <strong><span class="layer-swatch" style:--layer={swatchColor(layers, layer.name)}></span>{layerLabel(layer.name)}</strong>
          <small class:warn-text={layer.output && !layer.chosen || through(layer)}>{layer.mode === 'mark' ? t("Engraving") : t("Cutting")}{' · '}{note(layer)}</small>
        </button>
        <button class="btn btn-ghost icon-only" title={t("Move up")} aria-label={t("Move {0} up", layerLabel(layer.name))} disabled={busy || i === 0} onclick={() => move(i, -1)}><i class="ic ic-arrow-up"></i></button>
        <button class="btn btn-ghost icon-only" title={t("Move down")} aria-label={t("Move {0} down", layerLabel(layer.name))} disabled={busy || i === layers.length - 1} onclick={() => move(i, 1)}><i class="ic ic-arrow-down"></i></button>
      </li>
    {/each}
  </ol>
  <p class="muted note">{t("Inner contours come before the outline around them, whichever layer they are on.")}</p>
  {#if layers.some((layer) => layer.joinable)}
    <button class="link" disabled={busy} onclick={() => change({ kind: 'join' })}>{t("Put the cuts on one layer")}</button>
  {/if}
</div>

<style>
  .order { min-width: 0; padding: 10px 12px; gap: 8px; }
  ol { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; }
  li { display: flex; gap: 6px; }
  .layer { flex: 1; min-width: 0; min-height: 48px; display: grid; align-content: center; gap: 2px; padding: 6px 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--panel-2); color: var(--ink); font: inherit; text-align: left; cursor: pointer; }
  .layer strong, .layer small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .layer-swatch { display: inline-block; width: 12px; height: 12px; margin-right: 8px; border-radius: 4px; vertical-align: -1px; background: var(--layer, var(--cut)); }
  .layer small { font-size: var(--t-sm); color: var(--ink-3); }
  .layer small.warn-text { color: var(--warn); }
  .note { margin: 0; font-size: var(--t-sm); }
</style>
