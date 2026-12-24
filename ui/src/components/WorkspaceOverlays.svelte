<script lang="ts">
  import type { PostflightReview, PreflightReview } from '../api';
  import { api } from '../api/client';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { explain } from '../lib/format';
  import { repairPart } from '../lib/part-repair';
  import { repairableSketch } from '../lib/sketch-repair';
  import { toSetup } from '../lib/sketch-workflow';
  import { cad } from '../sketch/cad-session.svelte';
  import FlightChecklist from './FlightChecklist.svelte';
  import Toast from './Toast.svelte';
  import Osk from './Osk.svelte';
  import NativeKeyboard from './NativeKeyboard.svelte';
  import Alarms from './Alarms.svelte';
  import Pending from './Pending.svelte';
  import MergeJob from './MergeJob.svelte';
  import RepairDrawing from './RepairDrawing.svelte';
  import CalibrationWizard from './CalibrationWizard.svelte';

  let { nativeKeyboard = false }: { nativeKeyboard?: boolean } = $props();
  let completion = $state<PostflightReview | null>(null);
  let dismissed = $state('');
  const notice = $derived(server.doc?.postflight?.id);
  let pause = $state<PreflightReview | null>(null);
  let seenPause: number | null = null;
  const pausedExecution = $derived(server.doc?.machine.program?.state === 'held' && server.doc.recovery?.ready ? server.doc.execution?.id ?? null : null);
  $effect(() => {
    const id = pausedExecution;
    if (id === null) { pause = null; return; }
    if (id === seenPause) return;
    let current = true;
    void api.preflight('resume').then(review => {
      if (current) { seenPause = id; if (review.steps.length) pause = review; }
    }).catch(error => ui.say(explain(error), true));
    return () => { current = false; };
  });
  $effect(() => {
    const id = notice;
    if (!id || id === dismissed) { completion = null; return; }
    let current = true;
    void api.postflight().then(review => {
      if (current && review?.notice.id === id) completion = review;
    }).catch(error => ui.say(explain(error), true));
    return () => { current = false; };
  });
  // Asked for in Setup, the repaired sketch goes back there.
  function repaired(): void {
    const back = ui.repair === 'setup';
    ui.repair = null;
    if (back) void toSetup().catch((error) => ui.say(explain(error), true));
    else cad.focus();
  }
  // Leaving the sketch leaves its repair.
  $effect(() => { if (ui.tab !== 'sketch' && typeof ui.repair === 'string') ui.repair = null; });
  const flawed = $derived(typeof ui.repair === 'object' && ui.repair ? server.doc?.library.parts.find((p) => p.id === (ui.repair as { part: string }).part) : undefined);
</script>

<Toast />
{#if nativeKeyboard}<NativeKeyboard />{:else}<Osk />{/if}
{#if pause}<FlightChecklist initial={pause} onclose={() => { pause = null; }} />{/if}
{#if completion && notice === completion.notice.id}
  {#key completion.notice.id}<FlightChecklist initial={completion} onclose={() => { dismissed = completion?.notice.id ?? ''; completion = null; }} />{/key}
{/if}
{#if flawed}<RepairDrawing open={() => repairPart(flawed!)} onclose={() => { ui.repair = null; }} />
{:else if typeof ui.repair === 'string' && ui.tab === 'sketch' && (!cad.active || cad.phase === 'ready')}<RepairDrawing open={repairableSketch} onclose={repaired} />{/if}
{#if ui.modal === 'alarms'}<Alarms onclose={() => ui.modal = null} />{/if}
{#if ui.calibrationOpen && server.doc}<CalibrationWizard />{/if}
{#if ui.modal === 'pending' && server.doc}<Pending onclose={() => ui.modal = null} />{/if}
{#if ui.modal === 'merge' && ui.pendingJobName !== null}<MergeJob name={ui.pendingJobName} onclose={() => { ui.modal = null; ui.pendingJobName = null; }} />{/if}

