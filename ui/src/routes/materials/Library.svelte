<script lang="ts">
  import { untrack } from 'svelte';
  import { t as tr } from '../../i18n/index';

  import { quantity } from '../../lib/units.svelte';
  // The library tree: materials under their laser, one opened to its
  // recipes by gas, then thickness. Importing the vendor's process library
  // folder adds every recipe file and the photo of the same name beside it.
  import MaterialSummary from '../../components/MaterialSummary.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { explain, laserLabel, plural } from '../../lib/format';
  import { gasLabel } from '../../lib/gas-names';
  import { materialLabel, pictureOf, materialsOf, materialKey, type Material } from '../../lib/materials';
  import { isEngraving } from '../../lib/engraving';
  import { droppedFiles, picked, type Picked } from '../../lib/recipe-import';
  import Menu from '../../components/Menu.svelte';
  import ImportRecipes from './ImportRecipes.svelte';
  import type { RecipeView } from '../../api';
  import { recipeDetail } from '../../lib/recipe-choice';
  import { CALIBRATED, recipeOrigin, type RecipeOrigin } from '../../lib/recipe-source';

  let { recipes, selected, onselect, onadd, selectOnExpand = true }: {
    recipes: RecipeView[];
    selected: RecipeView | null;
    /** Whether the selection took. */
    onselect: (recipe: RecipeView) => boolean;
    onadd: () => void;
    selectOnExpand?: boolean;
  } = $props();

  let process = $state<'cut' | 'engrave'>('cut');
  $effect(() => { if (selected) process = isEngraving(selected) ? 'engrave' : 'cut'; });
  function switchProcess(next: 'cut' | 'engrave'): void {
    if (selected && isEngraving(selected) !== (next === 'engrave')) {
      const candidate = recipes.find(r => isEngraving(r) === (next === 'engrave'));
      if (candidate && !onselect(candidate)) return;
    }
    process = next;
    open = null;
  }
  let search = $state('');
  // Which recipes show by where they came from; remembered on this screen.
  const ORIGIN_KEY = 'ol-recipe-origin';
  // 'favourite' shows only starred (tested and approved) recipes.
  type Origin = RecipeOrigin | 'all' | 'favourite';
  let origin = $state<Origin>((() => { try { return (localStorage.getItem(ORIGIN_KEY) as Origin | null) ?? 'all'; } catch { return 'all'; } })());
  function chooseOrigin(next: Origin): void { origin = next; try { localStorage.setItem(ORIGIN_KEY, next); } catch { /* not kept */ } }
  const origins = $derived(((['calibrated', 'gweike', 'own', 'sample'] as const)).filter((o) => recipes.some((r) => recipeOrigin(r) === o)));
  const shown = $derived(
    origin === 'favourite' ? recipes.filter((r) => r.favourite)
    : origin === 'all' || !origins.includes(origin) ? recipes : recipes.filter((r) => recipeOrigin(r) === origin));
  // A recipe just added or copied is listed, whatever the filter showed before.
  let listed: string | null | undefined;
  $effect(() => {
    const id = selected?.id ?? null;
    untrack(() => {
      if (listed !== undefined && id !== null && id !== listed && !shown.some((r) => r.id === id)) { chooseOrigin('all'); search = ''; }
      listed = id;
    });
  });
  /** What tells the recipes of one thickness apart; the rest is on its page. */
  const SHORT = ['speed', 'nozzle'] as const;
  const ORIGIN_NAMES = { calibrated: 'Calibrated', gweike: 'Gweike', own: 'Own', sample: 'Samples' } as const;
  let open = $state<string | null>(null);
  /** Engraving recipes are listed apart, under keys of their own. */
  const keyOf = (r: RecipeView) => (isEngraving(r) ? `engrave:${materialKey(r)}` : materialKey(r));
  const opened = $derived(open ?? (selected ? keyOf(selected) : null));
  const found = (m: Material) => [m.name, materialLabel(m.name)].some((n) => n.toLowerCase().includes(search.trim().toLowerCase()));
  const materials = $derived(materialsOf(shown.filter((r) => !isEngraving(r))).filter(found));
  const engravings = $derived(materialsOf(shown.filter(isEngraving)).map((m) => ({ ...m, key: `engrave:${m.key}` })).filter(found));
  const lasers = $derived((['fiber', 'co2'] as const).filter((laser) => materials.some((m) => m.laser === laser)));
  const thicknessRange = (m: Material) => {
    const sizes = m.recipes.map(r => r.thickness_mm).filter(t => t > 0);
    if (!sizes.length) return tr("Thickness not set");
    const min = Math.min(...sizes), max = Math.max(...sizes);
    return min === max ? quantity(min, 'mm') : `${quantity(min, 'mm')} – ${quantity(max, 'mm')}`;
  };
  /** A material's gases, each heading its thicknesses. */
  const gasesOf = (m: Material) => [...new Set(m.recipes.map((r) => r.gas))].sort((a, b) => a.localeCompare(b));
  /** The selected recipe's row stays in view. */
  let tree = $state<HTMLDivElement | null>(null);
  $effect(() => { void selected; tree?.querySelector('.rec.on')?.scrollIntoView({ block: 'nearest' }); });

  function tap(m: Material): void {
    if (opened === m.key) { open = ''; return; }
    if (!selectOnExpand) { open = m.key; return; }
    if (onselect(m.recipes[0]!)) open = m.key;
  }

  // Import: recipe files, a whole folder, or files and folders dropped on
  // the library. Each recipe file brings the photo of the same name beside
  // it, and everything is reviewed before it is saved.
  let importing = $state<Picked[] | null>(null);
  let dragging = $state(false);
  let filesInput = $state<HTMLInputElement | null>(null);
  let folderInput = $state<HTMLInputElement | null>(null);
  function chosen(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const files = picked(input.files ?? []);
    input.value = '';
    if (files.length) importing = files;
  }
  function drop(event: DragEvent): void {
    event.preventDefault();
    dragging = false;
    if (!event.dataTransfer) return;
    droppedFiles(event.dataTransfer).then((files) => { if (files.length) importing = files; }).catch((error) => ui.say(explain(error), true));
  }
  const carriesFiles = (event: DragEvent) => event.dataTransfer?.types.includes('Files') ?? false;
</script>

{#snippet material(m: Material, engraving: boolean)}
    {@const art = pictureOf(m.name, m.photo)}
    <button class="mat" class:open={opened === m.key} aria-expanded={opened === m.key} onclick={() => tap(m)}>
      {#if art}<img class="art" src={art} alt="" loading="lazy">{:else}<span class="art blank"><i class="ic ic-layers"></i></span>{/if}
      <span class="mat-info"><span class="name">{materialLabel(m.name)}</span><span class="mat-meta">{plural(m.recipes.length, 'recipe')}</span><span class="mat-meta">{engraving ? laserLabel(m.laser) : thicknessRange(m)}</span></span><i class="ic ic-chev-right mat-chevron"></i>
    </button>
    {#if opened === m.key}
      {#each gasesOf(m) as gas (gas)}
        <span class="gas">{gasLabel(gas)}</span>
        {#each m.recipes.filter((r) => r.gas === gas) as r (r.id)}
          {@const detail = recipeDetail(r, m.recipes, SHORT)}
          <button
            class="rec" class:on={r.id === selected?.id} aria-pressed={r.id === selected?.id} onclick={() => onselect(r)}
          >{#if !engraving}<strong>{r.thickness_mm > 0 ? quantity(r.thickness_mm, 'mm') : tr("No thickness")}</strong>{/if}<MaterialSummary source={r} keys={SHORT} />{#if r.attributes[CALIBRATED]}<span class="calibrated-badge"><i class="ic ic-check"></i>{detail}</span>{:else if detail}<small class="muted">{detail}</small>{/if}{#if r.favourite}<i class="ic ic-star-fill fav" aria-label={tr("Favourite")}></i>{/if}</button>
        {/each}
      {/each}
    {/if}
{/snippet}

<aside class="panel library" class:dragging aria-label={tr("Material library")}
  ondragover={(e) => { if (carriesFiles(e)) { e.preventDefault(); dragging = true; } }}
  ondragleave={(e) => { if (e.currentTarget === e.target) dragging = false; }}
  ondrop={drop}>
  <input bind:this={filesInput} type="file" multiple accept=".xml,.png,.jpg,.jpeg" hidden onchange={chosen}>
  <input bind:this={folderInput} type="file" multiple webkitdirectory hidden onchange={chosen}>
  <div class="library-head">
    <div><h2>{tr("Materials")}</h2><span class="muted">{dragging ? tr("Drop recipe files or folders to review them") : `${plural(materials.length, 'material')} · ${plural(recipes.length, 'recipe')}`}</span></div>
    <Menu label={tr("Add recipes")} text="" icon="ic-plus" primary items={[
      { label: tr("New recipe"), icon: 'ic-plus', run: onadd },
      { label: tr("Import files"), icon: 'ic-layers', run: () => filesInput?.click() },
      { label: tr("Import folder"), icon: 'ic-folder', run: () => folderInput?.click() },
    ]} />
  </div>
  <div class="seg block" role="group" aria-label={tr("Recipe kind")}>
    <button class:on={process === 'cut'} aria-pressed={process === 'cut'} onclick={() => switchProcess('cut')}>{tr("Cutting")}</button>
    <button class:on={process === 'engrave'} aria-pressed={process === 'engrave'} onclick={() => switchProcess('engrave')}>{tr("Engraving")}</button>
  </div>
  <div class="search"><i class="ic ic-search"></i><input placeholder={tr("Find a material…")} bind:value={search}></div>
  <div class="origin-chips" role="group" aria-label={tr("Recipe source")}>
    <button class="chip" class:on={origin === 'all' || (origin !== 'favourite' && !origins.includes(origin))} onclick={() => chooseOrigin('all')}>{tr("All")}</button>
    <button class="chip" class:on={origin === 'favourite'} onclick={() => chooseOrigin('favourite')}><i class="ic ic-star-fill"></i> {tr("My recipes")}</button>
    {#each origins as o (o)}<button class="chip" class:on={origin === o} onclick={() => chooseOrigin(o)}>{tr(ORIGIN_NAMES[o])}</button>{/each}
  </div>
  <div class="tree" bind:this={tree}>
    {#if process === 'cut'}
    {#each lasers as laser (laser)}
      {#if lasers.length > 1 || engravings.length}<h3>{laserLabel(laser)}</h3>{/if}
      {#each materials.filter((m) => m.laser === laser) as m (m.key)}{@render material(m, false)}{/each}
    {:else}
      {#if origin === 'favourite' || !engravings.length}<p class="muted">{search ? tr("No material matches.") : origin === 'favourite' ? tr("No starred cutting recipes yet. Star a recipe to collect it here.") : tr("No recipes yet.")}</p>{/if}
    {/each}
    {:else}
    {#if engravings.length}
      <h3>{tr("Engraving")}</h3>
      {#each engravings as m (m.key)}{@render material(m, true)}{/each}
    {:else}<p class="muted">{search ? tr("No material matches.") : origin === 'favourite' ? tr("No starred engraving recipes yet. Star a recipe to collect it here.") : tr("No engraving recipes yet. Add one with +.")}</p>{/if}
    {/if}
  </div>
</aside>

{#if importing}
  <ImportRecipes files={importing} onclose={() => (importing = null)} />
{/if}

<style>
  .library :global(.summary-line .item) { white-space:normal; overflow-wrap:anywhere; }
  .library :global(.summary-line) { min-width:0; max-width:100%; }
  .rec .fav { margin-left:auto; color:var(--warning, #e0a800); flex:none; }
  .origin-chips { display:flex; flex-wrap:wrap; gap:6px; }
  .origin-chips .chip { min-height:40px; padding:0 12px; font-size:var(--t-sm); }
  .library-head .muted { font-size:var(--t-sm); }
</style>
