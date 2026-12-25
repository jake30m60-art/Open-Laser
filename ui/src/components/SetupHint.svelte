<script lang="ts">
  // One quiet line above the way to the machine: what to do next. A tap goes there.
  import { untrack } from 'svelte';
  import { frameOf } from '../lib/frame';
  import { otherLaser } from '../lib/next-step';
  import { outsizeOf } from '../lib/sections';
  import { setupStep, type SetupStep } from '../lib/setup-step';
  import { server } from '../stores/server.svelte';

  let { onstep, disabled = false }: { onstep: (step: SetupStep) => void; disabled?: boolean } = $props();
  const draft = $derived(server.doc?.draft ?? null);
  const gate = $derived(server.doc?.readiness.compile);
  const large = $derived(draft && !draft.sections ? outsizeOf(server.canvasDraft?.preview, frameOf(server.doc!).bed) : null);
  let step = $state<SetupStep | null>(null);
  let key = '';
  $effect.pre(() => {
    const next = draft && setupStep(draft, !!gate?.ok, gate?.reason ?? null, large, otherLaser(server.doc!)), job = draft?.key ?? '';
    untrack(() => { if (next || job !== key) step = next; key = job; });
  });
  const leads = $derived(!!step && ['part', 'material', 'layer', 'save', 'large'].includes(step.kind));
</script>

<div class="setup-hint" role="status">
  {#if step && leads}
    <button {disabled} onclick={() => onstep(step!)}><i class="dot"></i><span>{step.text}</span><i class="ic ic-arrow-right"></i></button>
  {:else if step}
    <p class={step.kind}><i class="dot"></i><span>{step.text}</span></p>
  {/if}
</div>

<style>
  .setup-hint { min-width:0; }
  .setup-hint:empty { display:none; }
  button, p { width:100%; margin:0; display:flex; align-items:center; gap:10px; padding:6px 12px; font:inherit; font-size:var(--t-sm); text-align:left; color:var(--ink-3); }
  button { min-height:44px; border:1px solid var(--line); border-radius:10px; background:transparent; color:var(--ink); cursor:pointer; }
  button:disabled { cursor:default; opacity:.6; }
  span { flex:1; min-width:0; }
  .dot { flex:none; width:8px; height:8px; border-radius:50%; background:var(--warn); }
  .ready .dot { background:var(--ok); }
  .problem { color:var(--warn); }
  .ic { flex:none; color:var(--ink-3); }
</style>
