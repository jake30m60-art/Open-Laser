<script lang="ts">
  import { t } from '../i18n/index';

  import { editPart } from '../lib/sketch-workflow';
  import SimplifyPart from '../components/SimplifyPart.svelte';
  import RepairPart from '../components/RepairPart.svelte';
  import MoveToFolder from '../components/MoveToFolder.svelte';
  import Menu, { type MenuItem } from '../components/Menu.svelte';
  import { listed } from '../lib/library-parts';
  import { api } from '../api/client';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { osk } from '../lib/osk.svelte';
  import { ago, explain, laserLabel, recipeLabel, size } from '../lib/format';
  import { boxOf, pathOf, viewBoxFor } from '../lib/svg';
  import { folderPath } from '../lib/folders';
  import { partsOf } from '../lib/job-parts';

  const doc = $derived(server.doc!);
  const library = $derived(doc.library);
  const job = $derived(library.jobs.find((j) => j.id === ui.selected) ?? null);
  /** The parts a saved job cuts; a job whose part is gone is not shown. */
  const jobParts = $derived(job ? partsOf(job, library.parts) : []);
  const part = $derived(job ? null : library.parts.find((p) => p.id === ui.selected && listed(p)) ?? null);
  const item = $derived(job && jobParts.length === job.parts.length ? job : part);
  const folderName = $derived.by(() => {
    const id = item?.folder ?? null;
    return folderPath(library.folders, id).map((folder) => folder.name).join(' / ') || t('All parts');
  });

  async function run(action: () => Promise<unknown>, then?: () => void): Promise<void> {
    try {
      await action();
      then?.();
    } catch (error) {
      ui.say(explain(error), true);
    }
  }

  function open(tab: 'setup' | 'run'): void {
    if (job) run(async () => {
      const { edited } = await api.openJob(job.id);
      if (edited) ui.say(t('Opened as saved. Undo brings back the changes not saved.'));
    }, () => (ui.tab = tab));
    else if (part) run(() => api.openPart(part.id), () => (ui.tab = tab));
  }

  function rename(): void {
    const current = item?.name ?? '';
    osk.text(t("Rename"), current, (name) => {
      if (!name.trim()) return;
      if (job) run(() => api.updateJob(job.id, { name: name.trim() }));
      else if (part) run(() => api.updatePart(part.id, { name: name.trim() }));
    });
  }

  async function remove(): Promise<void> {
    const what = job ? 'job' : 'part';
    const confirmed = await ui.confirm({
      title: t('Delete this {0}?', t(what)),
      body: t("“{0}” leaves the library. Library history can undo it.", item?.name ?? ''),
      confirm: t("Delete {0}", what),
      danger: true,
    });
    if (!confirmed) return;
    if (job) run(() => api.removeJob(job.id), () => { ui.selected = null; ui.say('Job deleted.'); });
    else if (part) run(() => api.removePart(part.id), () => { ui.selected = null; ui.say('Part deleted.'); });
  }

  /** Saves the part's drawing as a DXF of plain lines and arcs. */
  async function saveDxf(id: string): Promise<void> {
    try {
      const { name, dxf } = await api.partDxf(id);
      const url = URL.createObjectURL(new Blob([dxf], { type: 'application/dxf' }));
      const a = document.createElement('a');
      a.href = url;
      a.download = `${name.replace(/[\\/:*?"<>|]/g, '_') || 'Teil'}.dxf`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (e) { ui.say(explain(e), true); }
  }
  /** Copies the selected saved item without replacing the open draft. */
  function duplicate(): void {
    if (job) {
      run(async () => { const { id } = await api.duplicateJob(job.id); ui.selected = id; }, () => ui.say('Job copied.'));
    } else if (part) {
      run(async () => { const { id } = await api.duplicatePart(part.id); ui.selected = id; }, () => ui.say('Part copied.'));
    }
  }

  function editNotes(): void {
    if (!item) return;
    const id = item.id, savedJob = !!job;
    osk.text(t("Notes"), item.notes, (notes) => run(() => savedJob ? api.updateJob(id, { notes }) : api.updatePart(id, { notes })));
  }

  const outline = $derived(item?.outline ?? []);
  let simplifying = $state(false), repairing = $state(false), moving = $state(false);
  /** What is seldom needed with the chosen item. */
  const more = $derived.by((): MenuItem[] => {
    const p = part;
    return [
      ...(p ? [{ label: t("Rename"), icon: 'ic-edit', run: rename }] : []),
      { label: t("Move to folder"), icon: 'ic-folder', run: () => (moving = true) },
      { label: t("Duplicate"), icon: 'ic-copy', run: duplicate },
      ...(p ? [
        { label: t("Simplify drawing…"), run: () => (simplifying = true) },
        { label: t("Repair contours…"), run: () => (repairing = true) },
        { label: t("Save as clean DXF"), icon: 'ic-arrow-down', run: () => saveDxf(p.id) },
      ] : []),
      { label: t("Delete"), icon: 'ic-trash', danger: true, line: true, run: remove },
    ];
  });
  async function move(folder: string | null): Promise<void> {
    if (job) await api.updateJob(job.id, { folder });
    else if (part) await api.updatePart(part.id, { folder });
  }
  const thumb = $derived.by(() => { const box = boxOf(outline); return box ? viewBoxFor(box, 160, 100) : '0 0 160 100'; });
</script>

<aside class="panel side">
  {#if !item}
    <h2>{t("Start with a part")}</h2>
    <p class="muted">{t("Choose a part, a job or a sketch, or import a drawing at the top.")}</p>
  {:else}
    <div class="side-scroll">
    <div class="side-preview"><svg viewBox={thumb} role="img" aria-label="Drawing of {item.name}">{#each outline as line}<path
      d={pathOf(line)} fill="none" stroke="var(--ink)" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>{/each}</svg></div>
    <div class="side-title"><h2>{item.name}</h2><div class="muted">{job ? t('Saved job') : t('Part')}{#if job}{' · '}{laserLabel(job.recipe.laser)}{/if} · {t('updated {0}', ago(item.updated))}</div></div>
    <div class="item-actions">
      {#if part}<button class="btn btn-ghost" onclick={() => editPart(part.id)}>{t("Edit in sketch")}</button>
      {:else}<button class="btn btn-ghost" onclick={rename}>{t("Rename")}</button>{/if}
      <Menu label={t("More")} items={more} />
    </div>
    <dl class="kv">
      <dt>{t("Bounding box")}</dt><dd>{size(item.bounds)}</dd>
      <dt>{t("Cut paths")}</dt><dd>{item.contours}</dd>
      <dt>{t("Material")}</dt><dd>{#if job}{recipeLabel(job.recipe)}{:else}<span class="muted">{t("not set")}</span>{/if}</dd>
      {#if job && jobParts.length > 1}
        <dt>{t("Parts")}</dt><dd>{jobParts.map((p) => p.name).join(', ')}</dd>
      {:else}
        <dt>{t("Source")}</dt><dd class="mono">{(jobParts[0] ?? part)?.file_name}</dd>
      {/if}
      <dt>{t("Folder")}</dt><dd>{folderName}</dd>
    </dl>
    <div class="item-meta">
      <button class="meta-notes" onclick={editNotes}><span class="meta-label">{t("Notes")}<span class="edit-label">{t("Edit")}</span></span><span class:placeholder={!item.notes}>{item.notes || t('Add a note')}</span></button>
    </div>
    </div>
    <div class="side-foot">
      {#if job}
        <button class="btn btn-ghost lg block" onclick={() => open('setup')}>{t("Open in Setup")}</button>
        <button class="btn btn-primary lg block" onclick={() => open('run')}>{t("Go to Run →")}</button>
      {:else if part}
        <button class="btn btn-ghost lg block" onclick={() => (ui.partPicks = [part.id])}>{t("Cut with other parts…")}</button>
        <button class="btn btn-primary lg block" onclick={() => open('setup')}>{t("Set up job →")}</button>
      {/if}
    </div>
  {/if}
</aside>
{#if moving && item}<MoveToFolder name={item.name} current={item.folder} onmove={move} onclose={() => (moving = false)} />{/if}
{#if simplifying && part}<SimplifyPart {part} onclose={() => (simplifying = false)} />{/if}
{#if repairing && part}<RepairPart {part} onclose={() => (repairing = false)} onsaved={(id) => { ui.selected = id; }} />{/if}

<style>
  /* Details scroll on a short screen; the actions at the foot stay in reach. */
  .side-preview { flex: none; height: clamp(140px, 24vh, 240px); border-radius: 12px; background: var(--panel-2); border: 1px solid var(--line); display: grid; place-items: center; padding: 12px; }
  .side-preview svg { width: 100%; height: 100%; }
  .side-title h2 { overflow-wrap: anywhere; }
  .item-actions { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 8px; }
  .side-scroll { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; display: flex; flex-direction: column; gap: 12px; }
  .item-meta { display: grid; gap: 10px; border-top: 1px solid var(--line); padding-top: 16px; }
  .meta-notes {
    appearance: none; display: grid; gap: 8px; width: 100%; text-align: left; padding: 14px 16px; font-size: var(--t-sm);
    border: 1px solid var(--line); border-radius: 12px; background: var(--panel-2); color: var(--ink); cursor: pointer;
  }
  .meta-notes:hover { border-color: var(--accent); }
  .meta-notes:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .meta-label { display: flex; justify-content: space-between; align-items: center; color: var(--ink-2); font-weight: 600; }
  .edit-label { color: var(--accent-2); font-weight: 600; font-size: var(--t-sm); }
  .placeholder { color: var(--ink-3); }
  .meta-notes { min-height: 100px; }
  .meta-notes > span:last-child { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 110px; overflow: auto; }
</style>
