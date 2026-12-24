<script lang="ts">
  import { t } from '../../i18n/index';

  // The layers in the order the job works through them, each with what it
  // runs with when that is not the job's material. A tap opens what is set
  // for the layer; the arrows move it earlier or later.
  import { api } from '../../api/client';
  import { swatchColor } from '../../lib/drawing-layers';
  import { explain, recipeLabel } from '../../lib/format';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';

  const layers = $derived(server.doc?.draft?.layers ?? []);
  let busy = $state(false);

  async function move(index: number, by: number): Promise<void> {
    const names = layers.map((layer) => layer.name);
    const other = index + by;
    if (busy || other < 0 || other >= names.length) return;
    [names[index], names[other]] = [names[other]!, names[index]!];
    busy = true;
    try { await api.changeLayers({ kind: 'order', layers: names }); } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
  }
</script>

<div class="card2 compact order">
  <h3>{t("Layers in cutting order")}</h3>
  <ol>
    {#each layers as layer, i (layer.name)}
      <li>
        <button class="layer" onclick={() => (ui.layerSheet = layer.name)}>
          <strong><span class="layer-swatch" style:--layer={swatchColor(layers, layer.name)}></span>{layer.name}</strong>
          <small class:warn-text={layer.output && !layer.chosen}>{layer.mode === 'mark' ? t("Engraving") : t("Cutting")}{' · '}{!layer.output ? t("Output off") : !layer.chosen ? t("Recipe missing") : layer.recipe ? recipeLabel(layer.recipe) : t('{0} contours', layer.contours)}</small>
        </button>
        <button class="btn btn-ghost icon-only" title={t("Move up")} aria-label={t("Move {0} up", layer.name)} disabled={busy || i === 0} onclick={() => move(i, -1)}><i class="ic ic-arrow-up"></i></button>
        <button class="btn btn-ghost icon-only" title={t("Move down")} aria-label={t("Move {0} down", layer.name)} disabled={busy || i === layers.length - 1} onclick={() => move(i, 1)}><i class="ic ic-arrow-down"></i></button>
      </li>
    {/each}
  </ol>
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
</style>
