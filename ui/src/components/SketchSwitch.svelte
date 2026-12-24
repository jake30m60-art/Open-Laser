<script lang="ts">
  import { t } from '../i18n/index';

  // Between drawing and setting up the same job, at the same place on both
  // pages. Going back to Setup takes what was drawn along into the job.
  import { explain } from '../lib/format';
  import { partsOn, toSetup, toSketch } from '../lib/sketch-workflow';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';

  /** The contours selected on the drawing: they say which part is meant. */
  let { selected = [] }: { selected?: number[] } = $props();
  let busy = $state(false);
  let choosing = $state(false);
  let root = $state<HTMLDivElement | null>(null);
  const drawing = $derived(ui.tab === 'sketch');
  const nameOf = (id: string) => server.doc?.library.parts.find((p) => p.id === id)?.name ?? t('Missing part');
  const parts = $derived(server.doc?.draft?.parts ?? []);

  $effect(() => {
    if (!choosing) return;
    const away = (e: PointerEvent) => { if (root && !root.contains(e.target as Node)) choosing = false; };
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') { choosing = false; e.preventDefault(); e.stopImmediatePropagation(); } };
    document.addEventListener('pointerdown', away, true);
    window.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', away, true);
      window.removeEventListener('keydown', escape, true);
    };
  });

  async function go(action: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = true;
    choosing = false;
    try { await action(); } catch (error) { ui.say(explain(error), true); } finally { busy = false; }
  }
  function draw(): void {
    if (drawing) return;
    const meant = partsOn(selected);
    if (meant.length > 1) { choosing = !choosing; return; }
    void go(() => toSketch(meant[0]));
  }
</script>

<div class="switch-row" bind:this={root}>
  <div class="seg block" role="group" aria-label={t("Draw or set up")}>
    <button class:on={drawing} aria-pressed={drawing} aria-expanded={choosing} disabled={busy} onclick={draw}><i class="ic ic-edit"></i> {t("Sketch")}</button>
    <button class:on={!drawing} aria-pressed={!drawing} disabled={busy} onclick={() => { if (drawing) void go(toSetup); }}><i class="ic ic-tool-leads"></i> {t("Set up")}</button>
  </div>
  {#if choosing}
    <div class="which" role="menu" aria-label={t("Which part?")}>
      <span>{t("Which part?")}</span>
      {#each parts as part (part.id)}<button role="menuitem" onclick={() => void go(() => toSketch(part.id))}>{nameOf(part.id)}</button>{/each}
    </div>
  {/if}
</div>

<style>
  .switch-row { position: relative; flex: none; }
  .seg button { display: flex; align-items: center; justify-content: center; gap: 8px; min-width: 0; min-height: 48px; padding: 0 6px; white-space: nowrap; }
  .seg button.on { color: var(--accent-2); }
  .which { position: absolute; top: calc(100% + 6px); left: 0; right: 0; z-index: 30; max-height: 320px; overflow-y: auto; padding: 6px; display: flex; flex-direction: column; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; box-shadow: var(--shadow); }
  .which span { padding: 10px 14px 6px; font-size: var(--t-sm); color: var(--ink-3); }
  .which button { flex: none; min-height: 48px; padding: 0 14px; border: 0; border-radius: 10px; background: none; color: var(--ink); font: inherit; font-weight: 600; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; }
  .which button:hover { background: var(--panel-2); }
</style>
