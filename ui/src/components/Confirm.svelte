<script lang="ts">
  import { t } from '../i18n/index';

  // The one confirmation dialog: Cancel beside a button that names the
  // consequence. It closes on Cancel, Escape or a completed tap on the
  // backdrop, and answers no if this screen loses control.
  import { access } from '../lib/access.svelte';
  import { ui } from '../stores/ui.svelte';

  let pressed = false;
  $effect(() => { if (ui.confirmation && !access.canControl) ui.answer(null); });
</script>

<svelte:window onkeydown={(event) => { if (ui.confirmation && event.key === 'Escape') ui.answer(null); }} />

{#if ui.confirmation}
  {@const asked = ui.confirmation}
  <div class="modal-backdrop confirm-backdrop" role="presentation"
    onpointerdown={(event) => { pressed = event.target === event.currentTarget; }}
    onpointerup={(event) => { if (pressed && event.target === event.currentTarget) ui.answer(null); pressed = false; }}>
    <div class="modal confirm" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title" aria-describedby="confirm-body">
      <div class="confirm-body">
        <h2 id="confirm-title">{t(asked.title)}</h2>
        <p id="confirm-body">{t(asked.body)}</p>
      </div>
      <div class="confirm-actions" class:three={asked.other}>
        <button class="btn btn-ghost lg" onclick={() => ui.answer(null)}>{t("Cancel")}</button>
        {#if asked.other}<button class="btn btn-ghost lg" onclick={() => ui.answer('other')}>{t(asked.other)}</button>{/if}
        <button class="btn lg {asked.danger ? 'btn-danger' : 'btn-primary'}" onclick={() => ui.answer('confirm')}>{t(asked.confirm)}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .confirm-backdrop { z-index:150; }
  .confirm { width:min(460px, 92vw); }
  .confirm-body { display:grid; gap:10px; padding:22px 22px 8px; }
  .confirm-body h2 { font-size:var(--t-lg); }
  .confirm-body p { margin:0; color:var(--ink-2); line-height:1.5; overflow-wrap:anywhere; }
  .confirm-actions { display:grid; grid-template-columns:1fr 1fr; gap:12px; padding:18px 22px 22px; }
  .confirm:has(.three) { width:min(560px, 92vw); }
  /* Three answers keep their words whole; on a phone they stack. */
  .confirm-actions.three { display:flex; flex-wrap:wrap; }
  .confirm-actions.three .btn { flex:1 0 auto; }
  .confirm-actions .btn { min-width:0; white-space:normal; }
</style>
