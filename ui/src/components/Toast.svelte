<script lang="ts">
  import { t } from '../i18n/index';

  import { explain, technicalDetail } from '../lib/format';
  import { ui } from '../stores/ui.svelte';
  import { server } from '../stores/server.svelte';

  // The server's notes arrive with the document; each new one is shown once.
  // The one already there when the page loads is old news unless it is an
  // error: "Paused" long after the job went on would only mislead.
  let shown = $state<number | null>(null);
  $effect(() => {
    const doc = server.doc;
    if (!doc) return;
    const message = doc.message;
    if (message && message.id !== shown && (shown !== null || message.error)) ui.say(explain(message.text), message.error);
    shown = message?.id ?? 0;
  });
  $effect(() => { if (ui.toast?.offer?.meant?.() === false) ui.dismissToast(); });
</script>

{#if ui.toast}
  <div class="toast" class:error={ui.toast.error} class:ask={ui.toast.stay && !ui.toast.error} role={ui.toast.error ? 'alert' : 'status'}>
    <span class="toast-text">{t(ui.toast.text)}{#if technicalDetail(ui.toast.text)}<details
      class="toast-detail"><summary>{t("Details")}</summary><code>{technicalDetail(ui.toast.text)}</code></details>{/if}</span>{#if ui.toast.offer}<button
      class="toast-close main" onclick={ui.toast.offer.run}>{ui.toast.offer.label}</button><button class="toast-close" onclick={() => ui.dismissToast()}>{t("Not now")}</button>{:else if ui.toast.error || ui.toast.stay}<button
      class="toast-close" onclick={() => ui.dismissToast()}>OK</button>{/if}
  </div>
{/if}

<style>
  .toast-text { white-space: pre-line; }
  .toast-detail { margin-top: 4px; font-size: var(--t-sm); }
  .toast-detail summary { cursor: pointer; min-height: 44px; display: flex; align-items: center; }
  .toast-detail code { display: block; overflow-wrap: anywhere; opacity: .8; }
</style>
