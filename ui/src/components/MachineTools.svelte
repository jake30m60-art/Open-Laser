<script lang="ts">
  import { t } from '../i18n/index';

  // Machine tests: things that fire the beam, open a valve or change the
  // machine, kept beside the jog pad rather than among the settings. Every
  // one is held (DESIGN.md rules 1 and 5); Stop stays in the top bar.
  import { onMount } from 'svelte';
  import Modal from './Modal.svelte';
  import ManualTests from './ManualTests.svelte';
  import HoldButton from './HoldButton.svelte';
  import { Hold } from '../lib/hold';
  import { access } from '../lib/access.svelte';
  import { api } from '../api/client';
  import { GAS } from '../lib/recipe';
  import { gasName } from '../lib/gas-names';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { osk } from '../lib/osk.svelte';
  import { explain, laserLabel } from '../lib/format';
  import { plain } from '../lib/plain';
  import { quantity } from '../lib/units.svelte';
  import type { OutputRequest } from '../api';

  /** `laser`: switch between Fiber and CO₂ here too, where no bar at the top does. */
  let { laser = false, onclose }: { laser?: boolean; onclose: () => void } = $props();
  const doc = $derived(server.doc!);
  const bindings = $derived(doc.bindings);
  const readiness = $derived(doc.readiness);

  async function run(action: () => Promise<unknown>): Promise<void> {
    try { await action(); } catch (error) { ui.say(explain(error), true); }
  }

  const held = new Hold({
    heartbeat: (lease) => api.machine('heartbeat', { lease }),
    release: (lease) => api.machine('release', { lease }),
  }, (error) => ui.say(explain(error), true), () => server.link && access.canControl);
  onMount(() => held.mount());
  $effect(() => { if (!server.link || !access.canControl) held.cancel(); });
  let gasPressure = $state(5);
  const portLabel = (port: number | null | undefined): string => (port ? t('Output {0}', port) : t('Unassigned'));
  function hold(event: PointerEvent, output: OutputRequest): void {
    held.press(event, (lease) => api.machine('outputs', { output, lease }));
  }
  const MODES = ['fiber', 'co2'] as const;
  function close(): void {
    held.cancel();
    onclose();
  }
  function switchMode(mode: 'fiber' | 'co2'): Promise<void> {
    return run(() => api.machine('mode', { mode }));
  }
  function editGasPressure(): void {
    osk.number('Gas pressure', gasPressure, 'bar', (v) => { if (v >= 0 && v <= 100) gasPressure = v; });
  }
</script>

<Modal title={t("Machine tests")} wide onclose={close}>
  <div class="machine-tools">
    {#if laser}<div class="setting-group"><h3>{t("Laser mode")}</h3>
      <div class="setting"><div class="lbl">{t("Operating mode")}<small>{t("Hold to switch · the XY reference is kept")}</small></div>
        <div class="seg">
          {#each MODES as mode}
            {#if doc.mode === mode}
              <button class="on" disabled>{laserLabel(mode)}</button>
            {:else}
              <HoldButton class="" disabled={!readiness.mode.ok} title={plain(readiness.mode.reason).text} onhold={() => switchMode(mode)}>{laserLabel(mode)}</HoldButton>
            {/if}
          {/each}
        </div>
      </div>
      {#if !readiness.mode.ok && readiness.mode.reason}<p class="gate-reason">{plain(readiness.mode.reason).text}</p>{/if}
    </div>{/if}

    <ManualTests />

    <div class="setting-group"><h3>{t("Manual outputs")}</h3>
      <div class="setting"><div class="lbl">{t("Hold a button")}<small>{t("Release to turn off.")}</small></div></div>
      <div class="setting">
        <div class="lbl">{t("Pointer")}<small>{laserLabel(doc.mode)} · {portLabel(bindings?.outputs.pointer_port)}</small></div>
        <button class="btn btn-ghost deadman" disabled={!bindings?.outputs.pointer || !readiness.outputs.ok} onpointerdown={(event) => hold(event, { kind: 'pointer' })}>
          {t("Hold")}
        </button>
      </div>
      <div class="setting">
        <div class="lbl">{t("Shutter")}<small>{laserLabel(doc.mode)} · {portLabel(bindings?.outputs.shutter_port)}</small></div>
        <button class="btn btn-warn deadman" disabled={!bindings?.outputs.shutter || !readiness.outputs.ok} onpointerdown={(event) => hold(event, { kind: 'shutter' })}>
          {t("Hold")}
        </button>
      </div>
      {#each GAS as _, selector}
        {#if bindings?.outputs.gas[selector]}
          <div class="setting">
            <div class="lbl">{gasName(selector)}<small>{t('valve')}{selector < 3 ? ' ' + t("and proportional pressure") : ''}</small></div>
            <button class="btn btn-warn deadman" disabled={!readiness.outputs.ok} onpointerdown={(event) => hold(event, { kind: 'gas', selector, pressure: gasPressure })}>
              {t("Hold")}
            </button>
          </div>
        {/if}
      {/each}
      <div class="setting">
        <div class="lbl">{t("Gas pressure")}<small>{t("for the proportional valve")}</small></div>
        <button class="val" data-numpad onclick={editGasPressure}>{quantity(gasPressure, 'bar')}</button>
      </div>
      {#if !readiness.outputs.ok && readiness.outputs.reason}<p class="gate-reason">{plain(readiness.outputs.reason).text}</p>{/if}
    </div>
  </div>
</Modal>

<style>
  .machine-tools { display: grid; gap: 16px; min-width: min(640px, 100%); }
</style>
