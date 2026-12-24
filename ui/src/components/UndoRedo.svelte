<script lang="ts">
  import { t } from '../i18n/index';

  // One step back and one forward again. They are needed more often than any
  // tool, so they are keys of their own at the start of the tool bar, the same
  // in both sketchers, and never one faint icon among many.
  let { canUndo, canRedo, onundo, onredo }: {
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => unknown;
    onredo: () => unknown;
  } = $props();
</script>

<div class="undo-redo" role="group" aria-label={t("Undo and redo")}>
  <button class="btn btn-ghost" title={t("Undo (Ctrl+Z)")} aria-label={t("Undo")} disabled={!canUndo} onclick={() => void onundo()}><i class="ic ic-undo"></i><span>{t("Undo")}</span></button>
  <button class="btn btn-ghost" title={t("Redo (Ctrl+Y)")} aria-label={t("Redo")} disabled={!canRedo} onclick={() => void onredo()}><i class="ic ic-redo"></i><span>{t("Redo")}</span></button>
</div>

<style>
  .undo-redo { flex: none; display: flex; flex-direction: column; gap: 6px; }
  .btn { flex: 1; min-width: var(--touch); padding: 0; justify-content: center; }
  .btn .ic { width: 26px; height: 26px; }
  /* With nothing to take back yet they still show where they are. */
  .btn:disabled { opacity: 1; color: var(--ink-3); }
  .btn:disabled .ic { opacity: .7; }
  .btn span { display: none; }
  /* Their names too, where the tools still fit in one row beside them. */
  @media (min-width: 1700px) { .btn { padding: 0 16px 0 12px; justify-content: flex-start; } .btn span { display: inline; } }
</style>
