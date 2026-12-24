<script lang="ts">
  import { t } from '../i18n/index';

  // The sketch page with the parametric sketcher. Its frame is slow to start,
  // so it stays loaded behind the other pages once it was used.
  import { onDestroy, untrack } from 'svelte';
  import CadTools from './CadTools.svelte';
  import SheetSketchBar from './SheetSketchBar.svelte';
  import SizeInJob from './SizeInJob.svelte';
  import SketchPicker from './SketchPicker.svelte';
  import SketchSwitch from './SketchSwitch.svelte';
  import { cutPlan, cutSketch } from '../lib/sketch-cut.svelte';
  import { trimToJob } from '../lib/sketch-trim';
  import { sketchSave } from '../lib/sketch-save.svelte';
  import { cad } from '../sketch/cad-session.svelte';
  import { hasCut } from '../sketch/dxf';
  import { sketchStore as store } from '../sketch/store.svelte';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';

  let { shown }: { shown: boolean } = $props();
  let frame = $state<HTMLIFrameElement | null>(null);
  let round = $state(0);
  const cuttable = $derived(hasCut(store.sketch));
  /** Its start holds up the whole page for two seconds, and Stop with it: as
   *  long as the machine moves it waits, unless the operator says otherwise. */
  const moving = $derived(!!server.doc?.machine.operation || ['running', 'finishing'].includes(server.doc?.machine.program?.state ?? ''));
  let open = $state(false);

  $effect(() => { if (shown && !moving) open = true; });
  $effect(() => { void round; if (frame) void cad.start(frame); });
  onDestroy(() => cad.stop());
  // Another sketch, or the page is back in front.
  $effect(() => {
    void store.activeDocument; void store.sketch;
    if (shown && cad.phase === 'ready') void cad.show().catch(() => {});
  });
  // What was deleted in Setup meanwhile goes here as well.
  $effect(() => {
    void store.activeDocument;
    if (shown && cad.phase === 'ready') untrack(() => { void cad.show().then(trimToJob, () => {}); });
  });
  $effect(() => cad.setTheme(ui.theme));
  // The keys belong to the drawing as soon as it can be seen.
  $effect(() => {
    if (shown && cad.phase === 'ready') cad.focus();
  });
</script>

<section class="panel main cad" class:away={!shown} inert={!shown} aria-hidden={!shown}>
  {#if ui.sheetSketch}<SheetSketchBar />{:else}
    <header>
      <SketchPicker parametric />
      <span class="room"></span>
      {#if cutPlan() === 'new' && server.doc?.draft}<button class="btn btn-ghost" disabled={sketchSave.busy || !cuttable} onclick={() => sketchSave.run(() => cutSketch('add'))}>{t("Add to the open job")}</button>{/if}
      <button class="btn btn-ghost" disabled={sketchSave.busy || !cuttable} onclick={() => sketchSave.asPart()}>{t("Save as part")}</button>
      <div class="to-setup"><SketchSwitch /></div>
    </header>
  {/if}
  <CadTools />
  <div class="stage">
    {#if open}{#key round}<iframe bind:this={frame} title={t("Sketcher")} src="/solidcraft/embed.html?embed=editor" allow="clipboard-read; clipboard-write; fullscreen"></iframe>{/key}
    {:else}<div class="cover" role="status"><h2>{t("The machine is moving")}</h2><p>{t("The sketcher opens as soon as it stands still. While it opens, Stop does not react for about two seconds.")}</p>
        <div class="again"><button class="btn btn-ghost" onclick={() => (open = true)}>{t("Open it now anyway")}</button></div>
      </div>
    {/if}
    <div class="notes">
      {#if cad.phase === 'ready' && cad.free !== null}<div class="state" class:done={cad.free === 0 && !cad.clash} class:clash={cad.clash} role="status">{cad.clash ? t('Dimensions contradict each other') : cad.free === 0 ? t('Fully dimensioned') : cad.free === 1 ? t('1 dimension still open') : t('{0} dimensions still open', cad.free)}</div>{/if}
      <SizeInJob />
    </div>
    {#if cad.phase === 'starting'}<div class="cover" role="status"><h2>{t("Opening the sketcher…")}</h2><p>{t("The very first time on a computer this takes about 20 seconds.")}</p></div>
    {:else if cad.phase === 'failed'}
      <div class="cover" role="alert"><h2>{t("The sketcher stopped")}</h2><p>{cad.problem}</p><p>{t("The sketch is kept as it was a moment ago.")}</p>
        <div class="again"><button class="btn btn-ghost" onclick={() => cad.choose(false)}>{t("Use the simple sketcher")}</button><button class="btn btn-primary" onclick={() => (round += 1)}>{t("Start it again")}</button></div>
      </div>
    {/if}
  </div>
</section>

<style>
  .cad.away { position: absolute; inset: 0; z-index: -1; visibility: hidden; }
  header { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 10px; padding: 8px 10px; border-bottom: 1px solid var(--line); }
  header :global(.sk-pick) { flex: 0 1 460px; }
  .room { flex: 1; }
  .to-setup { width: clamp(260px, 20vw, 320px); }
  .stage { position: relative; flex: 1; min-height: 0; overflow: hidden; }
  iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; }
  .notes { position: absolute; left: 12px; bottom: 12px; display: flex; flex-wrap: wrap; gap: 8px; pointer-events: none; }
  .state { padding: 5px 11px; border: 1px solid var(--line); border-radius: 9px; background: var(--panel); color: var(--ink-2); font-size: var(--t-sm); }
  .state.done { color: var(--ok); }
  .state.clash { color: var(--stop); border-color: var(--stop); }
  .cover { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; text-align: center; background: var(--panel); }
  .cover p { margin: 0; color: var(--ink-2); }
  .again { display: flex; gap: 10px; margin-top: 8px; }
</style>
