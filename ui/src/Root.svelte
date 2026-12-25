<script lang="ts">
  import { t } from './i18n/index';

  import { onMount, untrack } from 'svelte';
  import { access, layout } from './lib/access.svelte';
  import { subscribe } from './api/client';
  import { server } from './stores/server.svelte';
  import { ui } from './stores/ui.svelte';
  import ControlGate from './components/ControlGate.svelte';
  import Confirm from './components/Confirm.svelte';

  async function loadShell(which: 'mobile' | 'full') {
    if (which === 'mobile') return await import('./mobile/Mobile.svelte');
    return await import('./App.svelte');
  }
  // The shell follows the window; the pages' state lives in stores and survives the switch.
  const shell = $derived(loadShell(layout.current));
  const openingTitle = $derived(access.error ? t('Waiting for OpenLaser') : t('Connecting to your machine…'));
  $effect(() => { document.documentElement.dataset.layout = layout.current; });
  // A panel open in Setup belongs to the job it was opened for: another job
  // starts with the job's own panel. Saving keeps the generation, and the panel.
  let opened: number | undefined;
  $effect(() => {
    const generation = server.doc?.draft?.generation;
    if (generation === undefined) return;
    if (opened !== undefined && generation !== opened) untrack(() => (ui.setupPanel = null));
    opened = generation;
  });
  onMount(() => {
    const stopAccess = access.mount();
    const stopLayout = layout.mount();
    const stopEvents = subscribe(server.apply, server.setLink);
    return () => { stopAccess(); stopLayout(); stopEvents(); };
  });
</script>

{#if !access.info}
  <div class="opening"><img src="/logo.svg" alt={t("OpenLaser")} /><h1>{t(openingTitle)}</h1>{#if access.error}<p>{access.error}</p><button
    class="btn btn-primary" onclick={() => access.refresh()}>{t("Try again")}</button>{/if}</div>
{:else}
  <div class="interface-shell" inert={!access.canControl}>{#await shell}<div class="opening">{t("Opening OpenLaser…")}</div>{:then { default: Shell }}<Shell />{/await}</div>
{/if}
{#if access.manage}{#await import('./components/Network.svelte') then { default: Network }}<Network />{/await}{/if}
<ControlGate />
<Confirm />

<style>
  .interface-shell { display:contents; }
  .opening { min-height:100dvh; padding:24px; display:flex; align-items:center; justify-content:center; flex-direction:column; gap:24px; text-align:center; }
  .opening img { width:160px; }
  .opening h1 { font-size:var(--t-lg); }
  .opening p { max-width:450px; color:var(--ink-2); }
</style>
