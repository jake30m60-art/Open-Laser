<script lang="ts">
  import { t } from '../../i18n/index';
  import { quantity as measure } from '../../lib/units.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { editPart } from '../../lib/sketch-workflow';
  import { sketchStore } from '../../sketch/store.svelte';
  import { bendSettings } from '../../sketch/bend-settings.svelte';
  import type { BendOptions } from '../../sketch/bend-relief';

  // Bend reliefs from the Prepare tab: set the sheet and the webs here, then
  // open a part in the sketch with the bend tool ready and click its bend
  // lines. Saving the sketch replaces the part in the job, as any edit does.
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft!);
  const v = $derived(bendSettings.value);
  const nameOf = (id: string) => doc.library.parts.find((p) => p.id === id)?.name ?? t('Missing part');
  /** The least slot width that lets straight webs fold this far without the inner edges meeting. */
  const wedge = (o: BendOptions) => o.thickness * Math.tan((o.angle * Math.PI) / 360);

  type Key = Exclude<keyof BendOptions, 'truss'>;
  const FIELDS: { key: Key; label: string; unit: string }[] = [
    { key: 'thickness', label: t("Sheet thickness"), unit: 'mm' },
    { key: 'angle', label: t("Bend angle"), unit: '°' },
    { key: 'margin', label: t("Edge margin"), unit: 'mm' },
    { key: 'slot', label: t("Slot width"), unit: 'mm' },
    { key: 'web', label: t("Web width"), unit: 'mm' },
    { key: 'hook', label: t("Hook length"), unit: 'mm' },
    { key: 'hookAngle', label: t("Hook angle"), unit: '°' },
    { key: 'length', label: t("Slot length"), unit: 'mm' },
  ];
  function edit(key: Key, label: string, unit: string): void {
    osk.number(label, v[key], unit, (value) => { if (value > 0 && (key !== 'angle' || value < 180)) bendSettings.set({ [key]: value }); });
  }
  async function open(id: string): Promise<void> {
    await editPart(id);
    // editPart leaves the Prepare tab only when the part opened.
    if (ui.tab === 'sketch') { sketchStore.act('bend'); ui.say(t("Click a bend line from edge to edge, or draw one first with the line tool.")); }
  }
</script>

<div class="feat-head">
  <h2 class="feat-title">{t("Bend relief")}</h2>
  <button class="btn btn-ghost" onclick={() => (ui.setupPanel = null)}>{t("Close")}</button>
</div>
<p class="feat-desc">{t("Cuts a bend line into slots with angled hooks, so sheet can be folded by hand. The diagonal webs left between the hooks twist instead of bending, and the faces turn about their inner edges without wedging.")}</p>

<div class="stack">
  {#if draft.parts.length}
    <button class="btn btn-primary lg block" class:on={!!ui.bendPicking} onclick={() => (ui.bendPicking = ui.bendPicking ? null : { first: null, busy: false })}>
      {ui.bendPicking ? t("Stop picking bend lines") : t("Pick a bend line on the part")}
    </button>
    <p class="muted">{t("Tap the part's edge where the bend starts, then the opposite edge: the slots are cut along that line with the values below, and the part in the job is replaced. Undo brings the part back.")}</p>
    <details>
      <summary class="muted">{t("Or draw the bend line in the sketch")}</summary>
      {#each draft.parts as part (part.id)}
        <button class="btn btn-ghost block" onclick={() => open(part.id)}>{t("Open in sketch with bend tool")}: {nameOf(part.id)}</button>
      {/each}
    </details>
  {:else}
    <p class="muted">{t("No part in this job.")}</p>
  {/if}
</div>

<h3>{t("Sheet and webs")}</h3>
<div class="values">
  {#each FIELDS as f (f.key)}
    <button class="value" onclick={() => edit(f.key, f.label, f.unit)}>
      <span>{f.label}</span>
      <strong>{f.unit === '°' ? `${measure(v[f.key], '°')}` : measure(v[f.key], 'mm')}</strong>
    </button>
  {/each}
</div>

<div class="layout" role="group" aria-label={t("Web layout")}>
  <button class:on={v.truss} onclick={() => bendSettings.set({ truss: true })}><strong>{t("Truss")}</strong><small>{t("Webs alternate / \\ / \\; the fold does not walk sideways")}</small></button>
  <button class:on={!v.truss} onclick={() => bendSettings.set({ truss: false })}><strong>{t("Same way")}</strong><small>{t("All webs lean the same way")}</small></button>
</div>

<p class="muted note">{t("Every value follows sheet thickness and bend angle and can be changed after: the slot widens with tan(angle/2), the hooks grow with the angle so the webs twist no harder, and lie flatter so they reach no further to the side. Hooks coming too near other cuts are flattened until every web is as wide as set. Straight webs without hooks would need slots of at least {0} for this angle.", measure(wedge(v), 'mm'))}</p>
<button class="btn btn-ghost block" onclick={() => bendSettings.reset()}>{t("Values from sheet thickness and bend angle")}</button>

<style>
  .values { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .value, .layout button { border:1px solid var(--line); border-radius:9px; background:var(--panel-2); color:var(--ink); text-align:left; padding:12px 15px; cursor:pointer; }
  .value span { display:block; color:var(--ink-3); font-size:var(--t-sm); margin-bottom:6px; }
  .value strong { font-size:var(--t-lg); }
  .layout { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .layout button small { display:block; color:var(--ink-3); font-size:var(--t-sm); margin-top:4px; }
  .layout button.on { border-color:var(--accent, currentColor); box-shadow:inset 0 0 0 1px var(--accent, currentColor); }
  .note { font-size:var(--t-sm); }
  .stack { display:flex; flex-direction:column; gap:8px; }
  h3 { margin:12px 0 4px; color:var(--ink-2); font-size:var(--t-sm); }
</style>
