<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { t } from '../../i18n/index';
  import { quantity as measure } from '../../lib/units.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { explain } from '../../lib/format';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { bendSettings } from '../../sketch/bend-settings.svelte';
  import { bendSession } from '../../lib/bend-session.svelte';
  import type { BendOptions } from '../../sketch/bend-relief';

  // Bend reliefs, all in this panel: tap a bend line on the part, see its
  // slots on the sheet at once, change the values until they suit, then
  // apply. The panel stays open for the next line; closing it tidies up the
  // parts the bends made along the way.
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft!);
  // The job's material says how thick the sheet is; what suits another
  // thickness was left from the last job. A value typed here stays until then.
  const sheet = $derived(draft.recipe?.thickness_mm ?? 0);
  $effect.pre(() => {
    const thickness = sheet;
    untrack(() => { if (thickness > 0 && thickness !== bendSettings.value.thickness) bendSettings.set({ thickness }); });
  });
  const v = $derived(bendSettings.value);
  const preview = $derived(bendSession.preview(v));
  const partName = $derived(doc.library.parts.find((p) => p.id === bendSession.part)?.name ?? bendSession.name);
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
  async function apply(): Promise<void> {
    try {
      const done = await bendSession.apply(draft, v);
      ui.say(t('Bend line cut: {0} slots, narrowest web {1}', done.slots, measure(done.narrowest, 'mm')));
    } catch (error) { ui.say(explain(error), true); }
  }
  onDestroy(() => { void bendSession.finish(server.doc?.draft ?? null); });
</script>

<div class="feat-head">
  <h2 class="feat-title">{t("Bend relief")}</h2>
  <button class="btn btn-ghost" onclick={() => (ui.setupPanel = null)}>{t("Close")}</button>
</div>

{#if !draft.parts.length}
  <p class="muted">{t("No part in this job.")}</p>
{:else if !bendSession.lines.length}
  <div class="pick">
    <strong>{bendSession.first ? t('Now tap the other end of the bend line, on the opposite edge') : t("Tap the bend line on the part")}</strong>
    <p class="muted">{t("A line drawn in the part becomes the bend line and is no longer cut; where none is drawn, tap the part edge where the bend starts and then the opposite edge. The slots show at once and follow the values below.")}</p>
    {#if bendSession.first}<button class="btn btn-ghost" onclick={() => bendSession.undoLast()}>{t("Cancel")}</button>{/if}
  </div>
{:else}
  <div class="pick ready">
    <strong>{t("{0} bend lines on {1}", bendSession.lines.length, partName)}</strong>
    {#if preview?.error}
      <p class="error">{t(preview.error)}</p>
    {:else if preview}
      <p>{t("{0} slots, narrowest web {1}", preview.count, measure(preview.narrowest, 'mm'))}</p>
      {#if preview.narrowest < v.web - 1e-6}<p class="error">{t("A web is narrower than set: the hooks come too near other cuts.")}</p>{/if}
    {/if}
    <button class="btn btn-primary lg block" disabled={bendSession.busy || !!preview?.error} onclick={apply}>{bendSession.busy ? t('Cutting the bend reliefs…') : t("Apply bend reliefs")}</button>
    <div class="row">
      <button class="btn btn-ghost" disabled={bendSession.busy} onclick={() => bendSession.undoLast()}>{t("Remove last line")}</button>
      <button class="btn btn-ghost" disabled={bendSession.busy} onclick={() => bendSession.discard()}>{t("Discard")}</button>
    </div>
    <p class="muted">{t("Tap more lines on the same part to add them.")}</p>
  </div>
{/if}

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
  .pick { display:flex; flex-direction:column; gap:8px; padding:12px 14px; border:1px dashed var(--accent, currentColor); border-radius:10px; }
  .pick.ready { border-style:solid; }
  .pick p { margin:0; }
  .row { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .error { color:#ef4444; }
  h3 { margin:12px 0 4px; color:var(--ink-2); font-size:var(--t-sm); }
</style>
