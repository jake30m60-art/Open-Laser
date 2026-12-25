<script lang="ts">
  // A large job at the machine: which section is up, how far to push the
  // sheet, and finding it again by the two crosses. Nothing is cut before both
  // are found; the job origin comes with them, so none is set by hand.
  import { t } from '../i18n/index';
  import { api } from '../api/client';
  import type { SectionsChange } from '../api';
  import HoldButton from './HoldButton.svelte';
  import Menu, { type MenuItem } from './Menu.svelte';
  import { access } from '../lib/access.svelte';
  import { withBusy } from '../lib/busy';
  import { explain } from '../lib/format';
  import { plain, serverText } from '../lib/plain';
  import { askNewSheet } from '../lib/new-sheet';
  import { crossesTilt, DISTANCE_WORTH_A_LOOK, sectionsOf, sectionStep, toPush } from '../lib/sections';
  import { distance, unitLabel } from '../lib/units.svelte';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';

  const doc = $derived(server.doc!);
  const s = $derived(sectionsOf(doc.draft));
  const step = $derived(sectionStep(s));
  const count = $derived(s?.sections.length ?? 0);
  const tilt = $derived(s && crossesTilt(s));
  const push = $derived(s ? toPush(s) : 0);
  const corner = $derived(doc.draft?.sheet_corner);
  /** A later section was opened to look at it; it is not the one cut next. */
  const looking = $derived(!!s && step?.kind === 'cut' && s.active !== s.done);

  let busy = $state(false);
  const change = (value: SectionsChange): Promise<void> => withBusy((b) => (busy = b), () => api.changeSections(value));
  const locked = $derived(busy || !access.canControl || !!doc.machine.operation || doc.machine.program?.state === 'held');
  const drive = $derived(access.canControl ? doc.readiness.position : { ok: false, reason: t('Take control to move the machine') });
  const pointer = $derived(doc.bindings?.outputs.pointer ?? false);
  const lit = $derived(doc.machine.light);

  async function machine(action: () => Promise<unknown>): Promise<void> {
    try { await action(); } catch (error) { ui.say(explain(error), true); }
  }
  const go = (cross: 0 | 1) => machine(() => api.machine('go-cross', { cross }));
  const light = (on: boolean) => machine(() => api.machine('pointer', { on }));

  function settings(): void { ui.setupPanel = 'sections'; ui.tab = 'setup'; }
  async function takeAsCut(): Promise<void> {
    const sure = await ui.confirm({
      title: t('Is section {0} cut?', s!.active + 1),
      body: t('OpenLaser goes on to the next one, as if this section had run to its end. Its crosses must be engraved.'),
      confirm: t('Section is cut'),
    });
    if (sure) await change({ kind: 'cut' });
  }
  const more = $derived.by((): MenuItem[] => {
    if (!s || !step) return [];
    const items: MenuItem[] = [];
    if (step.kind === 'cut' && !looking) items.push({ label: t('This section is cut already'), icon: 'ic-check', disabled: locked, run: takeAsCut });
    if (s.can_go_back) items.push({ label: t('Cut the last section again'), icon: 'ic-undo', disabled: locked, run: () => change({ kind: 'back' }) });
    if (s.started && step.kind !== 'finished') items.push({ label: t('New sheet'), icon: 'ic-plus', disabled: locked, run: async () => { if (await askNewSheet()) await change({ kind: 'restart' }); } });
    items.push({ label: t('Large format settings'), icon: 'ic-tool-sections', line: items.length > 0, run: settings });
    return items;
  });
</script>

{#snippet drives(cross: 0 | 1, label: string)}
  <HoldButton onhold={() => go(cross)} disabled={!drive.ok || busy} title={plain(drive.reason).text} {label}>{label}</HoldButton>
{/snippet}

{#snippet lamp()}
  {#if pointer && lit}<button class="btn btn-move lit" disabled={!access.canControl} onclick={() => light(false)}>{t("Red light off")}</button>
  {:else if pointer}<HoldButton onhold={() => light(true)} disabled={locked}>{t("Red light")}</HoldButton>{/if}
{/snippet}

{#if s && step}
  <section class="sections-run" aria-label={t("Large format")}>
    <header>
      <strong><small>{t("Large format")}</small>{step.kind === 'finished' ? t("All {0} sections are cut", count) : t("Section {0} of {1}", s.active + 1, count)}</strong>
      <span class="dots" aria-hidden="true">{#each s.sections as _, i}<i class:cut={i < s.done} class:up={i === s.active && step.kind !== 'finished'}></i>{/each}</span>
      <Menu label={t("More")} text="" icon="ic-more" items={more} />
    </header>

    {#if step.kind === 'finished'}
      <button class="btn btn-primary block" disabled={locked} onclick={() => change({ kind: 'restart' })}>{t("New sheet")}</button>
    {:else if looking}
      <p>{t("Section {0} is only open to look at.", s.active + 1)}</p>
      <button class="btn btn-primary block" disabled={locked} onclick={() => change({ kind: 'show', section: s.done })}>{t("Show section {0}", s.done + 1)}</button>
    {:else if step.kind === 'find'}
      {#if !s.found[0] && !s.found[1]}
        {#if push}
          <p class="do"><b>1</b><span>{push > 0 ? t("Push the sheet about {0} mm to the front.", distance(push, 0)) : t("Push the sheet about {0} mm to the back.", distance(-push, 0))}</span></p>
        {/if}
      {:else}
        <p class="done"><i class="ic ic-check"></i><span>{step.cross ? t("Left cross taken") : t("Right cross taken")}</span>
          <button class="text-button" disabled={locked} onclick={() => change({ kind: 'again' })}>{t("Search again")}</button></p>
      {/if}
      <p class="do"><b>{(push ? 2 : 1) + step.cross}</b><span>{step.cross ? t("Put the red light exactly on the right cross.") : t("Put the red light exactly on the left cross.")}</span></p>
      <div class="pair">
        {@render drives(step.cross, t("Go to the cross"))}
        {@render lamp()}
      </div>
      {#if step.cross}<p class="tip">{t("If it misses: push the sheet straight and search again, or move the head there and the cut turns along.")}</p>
      {:else if pointer}<p class="tip">{t("Lower Z carefully until the spot is fine, then move X and Y slowly.")}</p>
      {:else}<p class="tip">{t("This laser's red light is not switched by OpenLaser. Use the one at the head.")}</p>{/if}
      <HoldButton class="btn take" kind="zero" onhold={() => change({ kind: 'found', mark: step.cross })} disabled={locked || !doc.machine.session.homed}
        title={doc.machine.session.homed ? '' : plain('home XY first').text}>{step.cross ? t("Take the right cross here") : t("Take the left cross here")}</HoldButton>
    {:else if s.aligned}
      {@const off = s.distance_off ?? 0}
      {@const wide = Math.abs(off) > DISTANCE_WORTH_A_LOOK}
      <p class="done"><i class="ic ic-check"></i><span>{t("Sheet found, turned by {0}°", (doc.draft?.sheet_angle_deg ?? 0).toFixed(2))}</span></p>
      {#if tilt !== null}<p class="says">{Math.abs(tilt) < 0.05 ? t("Both crosses lie level.") : tilt > 0 ? t("The right cross lies {0} mm farther back than the left one.", distance(tilt, 1)) : t("The right cross lies {0} mm farther forward than the left one.", distance(-tilt, 1))}</p>{/if}
      <p class="says" class:warn={wide}>{Math.abs(off) < 0.05 ? t("They are as far apart as engraved.") : t("The crosses are {0} mm off their engraved distance.", distance(Math.round(Math.abs(off) * 100) / 100, 2))}{#if wide}{' '}{t("Better search both again.")}{/if}</p>
      <div class="pair">
        {@render drives(0, t("Check left"))}{@render drives(1, t("Check right"))}
        {@render lamp()}
        <HoldButton class="btn btn-move {pointer ? '' : 'wide'}" kind="zero" onhold={() => change({ kind: 'again' })} disabled={locked}>{t("Search both crosses again")}</HoldButton>
      </div>
    {:else if s.started}
      <p>{t("The origin is where it was. If the sheet still lies as before, just start.")}</p>
    {:else}
      <!-- A sheet with a place of its own: the crosses go near its edges, so it must lie there. -->
      <p>{corner ? t("Lay the sheet with its front left corner at X {0} · Y {1} {2}; the rest stands out at the back. The crosses go near its edges.", distance(corner[0]), distance(corner[1]), unitLabel('mm'))
        : t("Lay the lower end of the drawing on the table; the rest of the sheet stands out at the back.")}{#if !doc.draft?.placement.captured}{' '}{t("Then set the origin and start as always.")}{/if}</p>
    {/if}

    {#if step.kind === 'cut' && !looking && !s.blocked && !s.sections[s.active]?.cuts}
      <p class="says">{t("Nothing is cut in this section. Only the crosses for the next one are engraved.")}</p>
    {/if}
    {#if step.kind === 'cut' && !looking && s.blocked}
      <p class="says warn">{serverText(s.blocked)}</p>
      <button class="btn btn-ghost block" onclick={settings}>{t("Large format")}…</button>
    {/if}
  </section>
{/if}

<style>
  .sections-run { display:grid; gap:8px; padding:10px; border:1px solid var(--accent); border-radius:12px; background:var(--panel-2); }
  header { display:flex; align-items:center; gap:10px; }
  header strong { flex:1; font-size:var(--t-base); line-height:1.25; }
  header small { display:block; color:var(--ink-3); font-size:var(--t-sm); font-weight:400; }
  .dots { display:flex; gap:5px; }
  .dots i { width:12px; height:12px; border-radius:50%; border:2px solid var(--accent); }
  .dots .cut { background:var(--accent); opacity:.45; }
  .dots .up { background:var(--accent); }
  p { margin:0; font-size:var(--t-sm); line-height:1.4; color:var(--ink-2); }
  .do { display:flex; align-items:center; gap:10px; color:var(--ink); font-size:var(--t-base); }
  .do b { flex:none; display:grid; place-items:center; width:26px; height:26px; border-radius:50%; background:var(--accent); color:var(--accent-ink); font-size:var(--t-sm); }
  .done { display:flex; align-items:center; gap:8px; color:var(--ok); font-weight:600; }
  .done span { flex:1; }
  .tip { color:var(--ink-3); }
  .warn { color:var(--warn); }
  .pair { display:grid; grid-template-columns:1fr 1fr; gap:8px; }
  .pair:has(> :only-child) { grid-template-columns:1fr; }
  .sections-run :global(.btn-move) { min-height:52px; min-width:0; padding:0 8px; }
  .sections-run :global(.take) { width:100%; min-height:56px; background:var(--accent); color:var(--accent-ink); border-color:transparent; }
  .sections-run :global(.take:disabled) { opacity:.4; }
  .text-button { min-height:44px; padding:0 8px; border:0; background:transparent; color:var(--accent); font:inherit; font-size:var(--t-sm); font-weight:600; cursor:pointer; }
  .text-button:disabled { opacity:.4; cursor:default; }
  .sections-run :global(.wide) { grid-column:1 / -1; }
</style>
