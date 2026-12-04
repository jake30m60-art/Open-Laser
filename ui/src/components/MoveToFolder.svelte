<script lang="ts">
  // Files a part, a saved job or a sketch in a project folder, or at the top.
  import { t } from '../i18n/index';
  import Modal from './Modal.svelte';
  import { server } from '../stores/server.svelte';
  import { folderPath } from '../lib/folders';

  let { name, current, onmove, onclose }: {
    name: string;
    current: string | null;
    onmove: (folder: string | null) => Promise<void>;
    onclose: () => void;
  } = $props();
  const folders = $derived((server.doc?.library.folders ?? [])
    .map((f) => ({ id: f.id, path: folderPath(server.doc!.library.folders, f.id).map((p) => p.name).join(' / ') }))
    .sort((a, b) => a.path.localeCompare(b.path)));
  let busy = $state(false);
  let error = $state('');
  async function move(folder: string | null): Promise<void> {
    busy = true; error = '';
    try { await onmove(folder); onclose(); }
    catch (reason) { error = reason instanceof Error ? reason.message : String(reason); }
    finally { busy = false; }
  }
</script>

<Modal title={t('Move “{0}”', name)} {onclose}>
  <div class="move">
    <div class="chips">
      <button class="chip" class:on={current === null} disabled={busy} onclick={() => move(null)}>{t('All parts')}</button>
      {#each folders as f (f.id)}
        <button class="chip" class:on={current === f.id} disabled={busy} onclick={() => move(f.id)}><i class="ic ic-folder sm"></i>{f.path}</button>
      {/each}
    </div>
    {#if !folders.length}<p class="muted">{t('No folders yet: make one with Folder in the library.')}</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions"><button class="btn" onclick={onclose}>{t('Cancel')}</button></div>
  </div>
</Modal>

<style>
  .move { display:grid; gap:18px; min-width:min(420px, 100%); }
  .chips { display:flex; flex-wrap:wrap; gap:8px; }
  .chip { min-height:48px; gap:6px; }
  .muted { color:var(--ink-3); font-size:var(--t-sm); margin:0; }
  .error { color:var(--warn); font-size:var(--t-sm); }
  .actions { display:flex; justify-content:flex-end; }
  .actions .btn { min-height:48px; }
</style>
