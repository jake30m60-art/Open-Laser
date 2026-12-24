<script lang="ts">
  import { t } from '../i18n/index';

  // The chosen sketch beside the library: what it is, and what can be done
  // with it. Setting it up for cutting needs no part among the parts.
  import Menu, { type MenuItem } from '../components/Menu.svelte';
  import MoveToFolder from '../components/MoveToFolder.svelte';
  import { cutPlan, cutSketch } from '../lib/sketch-cut.svelte';
  import { ago, explain } from '../lib/format';
  import { folderPath } from '../lib/folders';
  import { osk } from '../lib/osk.svelte';
  import { boxOf, pathOf, viewBoxFor } from '../lib/svg';
  import { hasCut } from '../sketch/dxf';
  import { fileRemote, outline as outlineOf, type RemoteSummary } from '../sketch/remote';
  import { sketchStore as store } from '../sketch/store.svelte';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';

  let { sketch, onopen, onchanged, onremoved }: {
    sketch: { id: string; name: string; folder: string | null; size: string; updated: number; outline: number[][][] };
    onopen: () => unknown;
    onchanged: (id: string, change: Partial<RemoteSummary>) => void;
    onremoved: (id: string) => void;
  } = $props();
  let busy = $state(false);
  let moving = $state(false);
  const box = $derived(boxOf(sketch.outline));
  const folderName = $derived(folderPath(server.doc!.library.folders, sketch.folder).map((f) => f.name).join(' / ') || t('All parts'));

  /** Acts on the sketch opened in full; the library stays in front. */
  async function opened(action: () => unknown): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      if (!store.documents.some((d) => d.id === sketch.id)) await store.sync();
      if (!await store.openDocument(sketch.id)) throw new Error(t('Could not load sketches.'));
      await action();
    } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
  }
  const cut = () => opened(async () => {
    // From the library it is a job of its own, unless the open one cuts it already.
    if (hasCut(store.sketch)) await cutSketch(cutPlan() === 'update' ? 'update' : 'new');
    else ui.say(t('This sketch has nothing to cut yet.'), true);
  });
  const rename = () => osk.text(t('Sketch name'), sketch.name, (typed) => {
    const name = typed.trim();
    if (name) void opened(() => { store.rename(name); onchanged(sketch.id, { name }); });
  });
  const copy = () => opened(() => {
    store.duplicate();
    if (store.activeDocument === sketch.id) return;
    onchanged(store.activeDocument, { name: store.name, folder: store.folder, outline: outlineOf(store.sketch) });
    ui.selected = store.activeDocument;
  });
  async function move(folder: string | null): Promise<void> {
    if (!await fileRemote(sketch.id, folder)) throw new Error(t('Could not move the sketch.'));
    store.filed(sketch.id, folder);
    onchanged(sketch.id, { folder });
  }
  async function remove(): Promise<void> {
    const ok = await ui.confirm({ title: t('Remove sketch?'), body: t('{0} leaves the list. The ⋯ menu on the sketch page brings it back.', sketch.name), confirm: t('Remove sketch'), danger: true });
    if (!ok) return;
    store.removeById(sketch.id);
    onremoved(sketch.id);
    ui.say(t('Sketch removed'));
  }
  const more = $derived<MenuItem[]>([
    { label: t('Move to folder'), icon: 'ic-folder', run: () => (moving = true) },
    { label: t('Make a copy'), icon: 'ic-copy', disabled: !box, run: copy },
    { label: t('Remove sketch'), icon: 'ic-trash', danger: true, line: true, run: remove },
  ]);
</script>

<aside class="panel side">
  <div class="scroll">
    <div class="preview"><svg viewBox={box ? viewBoxFor(box, 160, 100) : '0 0 160 100'} role="img" aria-label={t('Drawing of {0}', sketch.name)}>{#each sketch.outline as line}<path
      d={pathOf(line)} fill="none" stroke="var(--ink)" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>{/each}</svg></div>
    <div class="title"><h2>{sketch.name}</h2><div class="muted">{t('Sketch')} · {t('updated {0}', ago(sketch.updated))}</div></div>
    <div class="actions-row">
      <button class="btn btn-ghost" disabled={busy} onclick={rename}>{t('Rename')}</button>
      <Menu label={t('More')} items={more} />
    </div>
    <dl class="kv">
      <dt>{t('Bounding box')}</dt><dd>{sketch.size}</dd>
      <dt>{t('Folder')}</dt><dd>{folderName}</dd>
    </dl>
  </div>
  <div class="side-foot">
    <button class="btn btn-ghost lg block" disabled={busy} onclick={onopen}>{t('Edit sketch')}</button>
    <button class="btn btn-primary lg block" disabled={busy || !box} onclick={cut}>{t('Set up job →')}</button>
  </div>
</aside>
{#if moving}<MoveToFolder name={sketch.name} current={sketch.folder} onmove={move} onclose={() => (moving = false)} />{/if}

<style>
  .scroll { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; display: flex; flex-direction: column; gap: 12px; }
  .preview { flex: none; height: clamp(140px, 24vh, 240px); border-radius: 12px; background: var(--panel-2); border: 1px solid var(--line); display: grid; place-items: center; padding: 12px; }
  .preview svg { width: 100%; height: 100%; }
  .title h2 { overflow-wrap: anywhere; }
  .actions-row { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 8px; }
</style>
