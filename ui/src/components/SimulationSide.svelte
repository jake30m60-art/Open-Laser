<script lang="ts">
  // Beside the simulation, in the place of the machine's functions: what the
  // job takes and what it costs, to scroll through.
  import { t } from '../i18n/index';
  import { server } from '../stores/server.svelte';
  import { cutLength } from '../lib/cut-length';
  import { seconds } from '../lib/format';
  import { serverText } from '../lib/plain';
  import { displayNumber, unitLabel } from '../lib/units.svelte';
  import type { Timeline } from '../lib/timeline';
  import CostCard from './CostCard.svelte';
  import GasLaserCard from './GasLaserCard.svelte';

  let { timeline }: { timeline: Timeline | null } = $props();
  const draft = $derived(server.doc!.draft!);
</script>

<aside class="panel side sim-side">
  <h2><span class="dot"></span>{t('Simulation')}</h2>
  <div class="sim-scroll">
    <p class="muted">{t('The machine stands still. The circle grows as the head lifts. Tap a cut in the drawing to jump to it.')}</p>
    {#if !draft.recipe}<p class="notice info">{t('No material chosen yet: the speeds are only assumed, and there are no costs.')}</p>
    {:else if draft.error && !draft.compiled}<p class="notice warn" role="alert">{t('Partial simulation: {0}. Fix this before running the job.', serverText(draft.error))}</p>{/if}
    <div class="stats">
      <div><b>{timeline?.seconds && draft.recipe ? seconds(timeline.seconds) : '—'}</b><span>{t('Run time')}</span></div>
      <div><b>{timeline?.passes ?? '—'}</b><span>{t('Cuts')}</span></div>
      <div><b>{displayNumber(cutLength(draft), 'mm', 0)}</b><span>{t('{0} cut', unitLabel('mm'))}</span></div>
    </div>
    <CostCard expanded />
    <GasLaserCard />
  </div>
</aside>

<style>
  .sim-side { overflow:hidden; border-color:var(--sim); }
  h2 { display:flex; align-items:center; gap:10px; min-height:40px; color:var(--sim); }
  .dot { width:14px; height:14px; border-radius:50%; background:var(--sim); }
  .sim-scroll { flex:1; min-height:0; overflow:hidden auto; overscroll-behavior:contain; scrollbar-width:thin; display:flex; flex-direction:column; gap:12px; margin-right:-6px; padding-right:6px; }
  .sim-scroll > :global(*) { flex-shrink:0; }
  .sim-scroll p { margin:0; font-size:var(--t-sm); line-height:1.45; }
</style>
