<script lang="ts">
  import { materialLabel } from '../../lib/materials';
  import { t as tl } from '../../i18n/index';
  import { t } from '../../i18n/index';

  import { distance, quantity, unitLabel } from '../../lib/units.svelte';
  import Modal from '../../components/Modal.svelte';
  import MaterialSummary from '../../components/MaterialSummary.svelte';
  import { api } from '../../api/client';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { explain, laserLabel, recipeLabel } from '../../lib/format';
  import { pictureOf, materialsOf, materialKey, recentRecipes } from '../../lib/materials';
  import { isEngraving } from '../../lib/engraving';
  import { gasLabel } from '../../lib/gas-names';
  import { layerLabel } from '../../lib/drawing-layers';
  import { recipeDetail } from '../../lib/recipe-choice';
  import type { RecipeView } from '../../api';

  // `layer`: the layer chosen under the material; with more than one layer
  // the pick is that layer's own recipe and nothing else changes.
  let { onclose, layer = null }: { onclose: () => void; layer?: string | null } = $props();
  const doc = $derived(server.doc!);
  const target = $derived(doc.draft?.layers.find((l) => l.name === layer) ?? null);
  const perLayer = $derived(!!target && (doc.draft?.layers.length ?? 0) > 1 && !!doc.draft?.recipe);
  // Cutting and engraving recipes apart: each list offers only its own.
  const all = $derived(doc.library.recipes);
  const opened = server.doc?.draft?.layers.find((l) => l.name === layer);
  const openedRecipe = opened?.recipe ?? server.doc?.draft?.recipe;
  // A marked layer opens on the engraving recipes, a cut layer on the cutting ones.
  let process = $state<'cut' | 'engrave'>(opened ? (opened.mode === 'mark' ? 'engrave' : 'cut') : openedRecipe && isEngraving(openedRecipe) ? 'engrave' : 'cut');
  const engraving = $derived(process === 'engrave');
  // Only the laser in use, as Mlaser's laser choice; both while none is known.
  const recipes = $derived(all.filter((r) => isEngraving(r) === engraving && (!doc.mode || r.laser === doc.mode)));
  const recent = $derived(recentRecipes(recipes, ui.usedRecipes, doc.library.jobs));
  const materials = $derived(materialsOf(recipes));

  let pick = $state<RecipeView | null>(null);
  $effect(() => { if (!pick || isEngraving(pick) !== engraving) pick = recipes.find((r) => r.id === doc.draft?.recipe?.id) ?? recent[0] ?? recipes[0] ?? null; });
  const group = $derived(pick ? recipes.filter((r) => materialKey(r) === materialKey(pick!)) : []);
  const thicknesses = $derived([...new Set(group.map((r) => r.thickness_mm))].sort((a, b) => a - b));
  const gases = $derived(group.filter((r) => r.thickness_mm === pick?.thickness_mm));

  function choose(r: RecipeView): void { pick = r; }
  const thicknessList = (rs: RecipeView[]): string => [...new Set(rs.map((r) => r.thickness_mm))].sort((a, b) => a - b).map(t => distance(t)).join(', ');
  const gasList = (rs: RecipeView[]): string => [...new Set(rs.map((r) => gasLabel(r.gas)))].join(' / ');
  function use(): void {
    if (!pick) return;
    if (perLayer && target) {
      const chosen = pick;
      api.changeLayers({ kind: 'recipe', layer: target.name, recipe: chosen.id })
        .then(() => { ui.recipeUsed(chosen.key); ui.say(t('{0}: {1}', target.name, recipeLabel(chosen))); onclose(); })
        .catch((error) => ui.say(explain(error), true));
      return;
    }
    const chosen = pick;
    api.setRecipe(chosen.id).then(() => { ui.recipeUsed(chosen.key); ui.say(t('Job material: {0}', recipeLabel(chosen))); onclose(); }).catch((error) => ui.say(explain(error), true));
  }
</script>

<Modal title={perLayer && target ? t("Choose the recipe for layer {0}", layerLabel(target.name)) : t("Choose material for this job")} wide {onclose}>
  <div class="sheet">
    <div class="sheet-list">
      <div class="seg block process" role="group" aria-label={t("Process")}>
        <button class:on={!engraving} aria-pressed={!engraving} onclick={() => (process = 'cut')}>{t("Cutting")}</button>
        <button class:on={engraving} aria-pressed={engraving} onclick={() => (process = 'engrave')}>{t("Engraving")}</button>
      </div>
      {#if recent.length}<h3>{tl("Recent")}</h3><div class="recent">{#each recent as r}<button class="chip" class:on={pick?.id === r.id} onclick={() => choose(r)}>{[recipeLabel(r), recipeDetail(r, recipes)].filter(Boolean).join(' · ')}</button>{/each}</div>{/if}
      <h3 style="margin-top:6px">{t("All materials")}</h3>
      {#each materials as m}
        {@const picture = pictureOf(m.name, m.recipes.find((r) => r.photo)?.photo)}
        <div class="mat-row" class:on={pick && materialKey(pick) === m.key} role="button" tabindex="0" onclick={() => choose(m.recipes[0]!)} onkeydown={(e) => { if (e.key === 'Enter') choose(m.recipes[0]!); }}>
          {#if picture}<img class="swatch" src={picture} alt="">{:else}<div class="swatch" style="background:var(--panel-2)"></div>{/if}
          <div><div class="name">{m.recipes.some((r) => r.favourite) ? '★ ' : ''}{materialLabel(m.name)}</div><div
            class="meta">{laserLabel(m.recipes[0]!.laser)}{#if !engraving}{' · '}{thicknessList(m.recipes)} {unitLabel('mm')}{/if} · {gasList(m.recipes)}</div></div>
          <span class="tag">{m.recipes.length}</span>
        </div>
      {:else}
        <p class="muted">{tl("No recipes yet. Add one on the Materials page.")}</p>
      {/each}
    </div>
    <div class="sheet-side">
      {#if pick}
        {@const picture = pictureOf(pick.name, pick.photo)}
        <div class="side-title">{#if picture}<img class="swatch" src={picture} alt="">{:else}<div
          class="swatch" style="background:var(--panel-2)"></div>{/if}<div><h2>{materialLabel(pick.name)}</h2><div class="muted">{laserLabel(pick.laser)}</div></div></div>
        {#if !engraving}<div class="field"><h3>{tl("Thickness")}</h3><div class="chips">{#each thicknesses as t}<button
          class="chip" class:on={t === pick.thickness_mm} onclick={() => choose(group.find((r) => r.thickness_mm === t)!)}
        >{quantity(t, 'mm')}</button>{/each}</div></div>{/if}
        <div class="field"><h3>{t("Assist gas")}</h3><div class="chips">{#each gases as r}<button class="chip" class:on={r.id === pick.id} onclick={() => choose(r)}>{gasLabel(r.gas)}{#if recipeDetail(r, group)}<small>{recipeDetail(r, group)}</small>{/if}</button>{/each}</div></div>
        <MaterialSummary source={pick} variant="compact" />
        <button class="btn btn-primary lg block" onclick={use}>{t('Use {0}', engraving ? materialLabel(pick.name) : `${materialLabel(pick.name)} ${quantity(pick.thickness_mm, 'mm')}`)}</button>
        <button class="link" onclick={() => { onclose(); ui.selectedRecipe = pick!.id; ui.tab = 'materials'; }}>{tl("Edit recipes in the library")}</button>
      {/if}
    </div>
  </div>
</Modal>

<style>
  .process { margin-bottom: 10px; }
  .process button { flex: 1; }
  .chip small { display: block; font-size: var(--t-sm); font-weight: 600; opacity: .85; }
  .chip:has(small) { padding-block: 6px; text-align: left; }
</style>
