<script lang="ts">
  import { t } from '../i18n/index';

  import Menu, { type MenuItem } from './Menu.svelte';
  import Modal from './Modal.svelte';
  import ImportReview from './ImportReview.svelte';
  import ImportImage from './ImportImage.svelte';
  import { api } from '../api/client';
  import type { ImportOptions, ImportReview as Review } from '../api';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { explain } from '../lib/format';
  import { notice } from '../lib/notice';
  import { needsReview } from '../lib/import-review';
  import { macMetadata } from '../lib/files';
  import { listed, shownTags } from '../lib/library-parts';
  import { offerPartRepair } from '../lib/part-repair';

  /** With `more`, the rarer imports sit in a menu with those actions. */
  let { more }: { more?: MenuItem[] } = $props();
  let folderInput = $state<HTMLInputElement | null>(null);
  let pictureInput = $state<HTMLInputElement | null>(null);

  type Choice = 'import' | 'skip' | 'stop';
  interface Reviewing { file: File; bytes: ArrayBuffer; review: Review; options: ImportOptions; busy: boolean; error: string; resolve: (choice: Choice) => void }

  let importing = $state<{ done: number; total: number } | null>(null);
  let failed = $state<string[]>([]);
  let notes = $state<string[]>([]);
  let reviewing = $state<Reviewing | null>(null);
  let picture = $state<File | null>(null);
  let cancelled = false;

  function choosePicture(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    picture = input.files?.[0] ?? null;
    input.value = '';
  }

  // A file with a choice to make, a repair or a problem is shown first; a
  // clean one imports straight away.
  async function reviewed(file: File, bytes: ArrayBuffer): Promise<{ choice: Choice; options: ImportOptions; review: Review }> {
    const review = await api.reviewPart(file.name, bytes);
    if (!needsReview(review)) return { choice: 'import', options: {}, review };
    const choice = await new Promise<Choice>((resolve) => { reviewing = { file, bytes, review, options: {}, busy: false, error: '', resolve }; });
    const { options, review: last } = reviewing ?? { options: {}, review };
    reviewing = null;
    return { choice, options, review: last };
  }

  async function rereview(options: ImportOptions): Promise<void> {
    const current = reviewing;
    if (!current || current.busy) return;
    current.busy = true;
    current.error = '';
    try {
      const review = await api.reviewPart(current.file.name, current.bytes, options);
      if (reviewing === current) { current.review = review; current.options = options; }
    } catch (error) {
      if (reviewing === current) current.error = explain(error);
    } finally {
      current.busy = false;
    }
  }

  async function importFiles(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const files = [...(input.files ?? [])].filter((f) => /\.(dxf|svg)$/i.test(f.name) && !macMetadata(f.webkitRelativePath || f.name));
    input.value = '';
    if (!files.length) { ui.say(t("Choose DXF or SVG files."), true); return; }
    importing = { done: 0, total: files.length };
    cancelled = false;
    let added = 0, existing = 0, skipped = 0;
    const errors: string[] = [];
    const warnings: string[] = [];
    const known = new Set(server.doc?.library.parts.filter(listed).map((p) => p.id));
    for (const file of files) {
      if (cancelled) break;
      try {
        const bytes = await file.arrayBuffer();
        const { choice, options, review } = await reviewed(file, bytes);
        if (choice === 'stop') { cancelled = true; break; }
        if (choice === 'skip') {
          skipped += 1;
        } else {
          const { id, warnings: messages = [] } = await api.importPart(file.name, bytes, options);
          // A reviewed file's notices were read in its review.
          if (!needsReview(review)) warnings.push(...messages.map((message) => `${file.name}: ${notice(message)}`));
          // Taken off the lists when it was overwritten, it is wanted again.
          const before = server.doc?.library.parts.find((p) => p.id === id);
          if (before && !listed(before)) await api.updatePart(id, { tags: shownTags(before.tags, true) });
          if (known.has(id)) existing += 1; else { added += 1; known.add(id); }
          ui.selected = id;
        }
      } catch (error) { errors.push(`${file.webkitRelativePath || file.name}: ${explain(error)}`); }
      importing.done += 1;
    }
    const remaining = importing.total - importing.done;
    importing = null;
    failed = errors;
    notes = warnings;
    // A single drawing with something wrong in it can be put right at once.
    if (files.length === 1 && added + existing === 1 && await offerPartRepair(ui.selected!)) return;
    ui.say(t("{0} added · {1} already in library{2}{3}{4}", added, existing, skipped ? ` · ${t('{0} skipped', skipped)}` : '', errors.length ? ` · ${t('{0} failed', errors.length)}` : '', remaining ? ` · ${t('{0} not imported', remaining)}` : ''));
  }
</script>

<div class="import-parts">
  <label class="btn btn-primary">{importing ? `${importing.done} / ${importing.total}` : '+ DXF / SVG'}<input type="file" multiple accept=".dxf,.svg" hidden disabled={!!importing} onchange={importFiles}></label>
  <label class="btn btn-ghost" hidden={!!more}>{t("Import folder")}<input bind:this={folderInput} type="file" multiple webkitdirectory accept=".dxf,.svg" hidden disabled={!!importing} onchange={importFiles}></label>
  <label class="btn btn-ghost" hidden={!!more}>{t("+ Picture")}<input bind:this={pictureInput} type="file" accept="image/png,image/jpeg,image/bmp,image/webp,image/gif" hidden disabled={!!importing} onchange={choosePicture}></label>
  {#if more}<Menu label={t("More")} text="" icon="ic-more" items={[
    { label: t("Import folder"), icon: 'ic-folder', disabled: !!importing, run: () => folderInput?.click() },
    { label: t("Import picture"), icon: 'ic-tool-engrave', disabled: !!importing, run: () => pictureInput?.click() },
    ...more.map((item, i) => (i ? item : { ...item, line: true })),
  ]} />{/if}
  {#if importing}<button class="btn btn-ghost" onclick={() => (cancelled = true)}>{t("Stop importing")}</button>{/if}
</div>
{#if picture}<ImportImage file={picture} onclose={() => (picture = null)} />{/if}
{#if reviewing}
  {@const current = reviewing}
  <ImportReview review={current.review} options={current.options} busy={current.busy} error={current.error}
    remaining={importing ? importing.total - importing.done - 1 : 0}
    onoptions={rereview}
    onimport={() => current.resolve('import')}
    onskip={() => { if (!current.busy) current.resolve('skip'); }}
    onstop={() => current.resolve('stop')} />
{/if}
{#if failed.length}<Modal title={t("Files that did not import")} onclose={() => (failed = [])}><div class="import-log">{failed.join('\n')}</div><button class="btn btn-primary" onclick={() => (failed = [])}>{t("Close")}</button></Modal>{/if}
{#if notes.length && !failed.length}<Modal title={t("Import notes")} onclose={() => (notes = [])}><div class="import-log">{notes.join('\n')}</div><button class="btn btn-primary" onclick={() => (notes = [])}>{t("Close")}</button></Modal>{/if}

<style>
  .import-parts { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  label { cursor: pointer; white-space: nowrap; }
  label[hidden] { display: none; }
</style>
