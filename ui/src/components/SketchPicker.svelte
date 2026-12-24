<script lang="ts">
  import { t } from '../i18n/index';

  // Which sketch is open, a new one, and what is seldom needed with the
  // whole of it: the same beside both sketchers.
  import Menu, { type MenuItem } from './Menu.svelte';
  import { ago } from '../lib/format';
  import { sketchSave } from '../lib/sketch-save.svelte';
  import { beginProject } from '../lib/sketch-workflow';
  import { cad } from '../sketch/cad-session.svelte';
  import { hasCut } from '../sketch/dxf';
  import { sketchStore as store } from '../sketch/store.svelte';
  import { ui } from '../stores/ui.svelte';

  let { parametric = false, onshow = () => {} }: {
    parametric?: boolean;
    /** Another drawing is on the page. */
    onshow?: () => void;
  } = $props();

  async function open(id: string): Promise<void> {
    if (await store.openDocument(id)) onshow();
    else ui.say(t('Could not load sketches.'), true);
  }
  async function copy(): Promise<void> {
    await store.flush();
    store.duplicate();
    onshow();
    ui.say(t('Now drawing in the copy: {0}', store.name));
  }
  const more = $derived<MenuItem[]>([
    { label: t("Rename"), icon: 'ic-edit', run: () => sketchSave.rename() },
    { label: t("Make a copy"), icon: 'ic-copy', disabled: !store.kept, run: () => sketchSave.run(copy) },
    { label: t("Download DXF"), icon: 'ic-arrow-down', disabled: !hasCut(store.sketch), run: () => sketchSave.run(() => sketchSave.download()) },
    // The parametric sketcher's own Undo would not bring it back.
    ...(parametric ? [] : [{ label: t("Clear this sketch"), icon: 'ic-x', disabled: !store.sketch.entities.length, line: true, run: () => store.clear() }]),
    { label: t("Remove sketch"), icon: 'ic-trash', danger: true, disabled: !store.kept, line: parametric, run: () => { store.removeDocument(); onshow(); ui.say(t('Sketch removed. The ⋯ menu brings it back.')); } },
    ...(store.removedDocuments.length ? [{ label: t('Undo remove: {0}', store.removedDocuments.at(-1)?.name), icon: 'ic-undo', run: () => { store.restoreDocument(); onshow(); } }] : []),
    ...(cad.installed ? [{ label: parametric ? t("Use the simple sketcher") : t("Use the parametric sketcher"), icon: 'ic-swap', line: true, run: () => cad.choose(!parametric) }] : []),
  ]);
</script>

<div class="sk-pick">
  <select id="sketch-archive" aria-label={t("Saved sketches")} value={store.activeDocument} onchange={(e) => void open(e.currentTarget.value)}>
    {#if !store.kept}<option value={store.activeDocument}>{store.name}</option>{/if}
    {#each [...store.documents].reverse() as document (document.id)}<option value={document.id}>{document.name}{document.updated && document.id !== store.activeDocument ? ` · ${ago(document.updated)}` : ''}</option>{/each}
  </select>
  <button class="btn btn-ghost icon-only" title={t("New sketch")} aria-label={t("New sketch")} onclick={() => beginProject('new')}><i class="ic ic-plus"></i></button>
  <Menu label={t("More")} text="" icon="ic-more" items={more} />
</div>

<style>
  .sk-pick { display: flex; gap: 8px; min-width: 0; }
  select { flex: 1; min-width: 0; min-height: var(--touch); padding: 0 12px; color: var(--ink); background: var(--panel-2); border: 1px solid var(--line); border-radius: 12px; font: inherit; text-overflow: ellipsis; }
</style>
