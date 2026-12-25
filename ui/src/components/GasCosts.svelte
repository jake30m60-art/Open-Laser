<script lang="ts">
  import { t as tl } from '../i18n/index';
  import { t } from '../i18n/index';

  // Settings → Gas costs: where each gas comes from, its price, how its
  // flow is known and its calibration. Each change saves at once; the server
  // keeps them in the data directory.
  import { api } from '../api/client';
  import type { GasCosts, GasKind, Source } from '../api';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { osk } from '../lib/osk.svelte';
  import { numberAtLeast } from '../lib/prompt';
  import { GASES, GAS_COLORS, gasKindName, isAir, calibrationStatus, money, pricePerM3 } from '../lib/gas';
  import GasCalibration from './GasCalibration.svelte';
  import { withBusy } from '../lib/busy';
  import { quantity, toDisplay, unitLabel } from '../lib/units.svelte';

  const saved = $derived(server.doc!.gas.costs);
  const problem = $derived(server.doc!.gas.error);
  let busy = $state(false);
  let calibrating = $state<GasKind | null>(null);
  const costs = $derived(saved);

  // Each change saves at once against the values it was made from.
  async function change(apply: (copy: GasCosts) => void): Promise<void> {
    const base = $state.snapshot(saved);
    const next = $state.snapshot(saved);
    apply(next);
    if (JSON.stringify(next) === JSON.stringify(base)) return;
    await withBusy((b) => (busy = b), () => api.saveGasCosts(next, base));
  }
  function setSource(gas: GasKind, kind: Source['kind']): void {
    change(c => {
      const current = c[gas].source;
      if (current.kind === kind) return;
      c[gas].source = kind === 'refill' ? { kind, price: 0, volume: 10 }
        : kind === 'bulk' ? { kind, price_per_m3: pricePerM3(current) ?? 0 }
        : { kind, cost_per_hour: 0 };
    });
  }
  const priceText = (gas: GasKind): string => {
    const source = costs[gas].source;
    if (source.kind === 'compressor') {
      return source.cost_per_hour > 0 ? t('{0} per hour open', money(source.cost_per_hour, costs.currency)) : t('No running cost yet');
    }
    const m3 = pricePerM3(source);
    return m3 === null ? t('No price yet') : t('{0} per {1}', money(toDisplay(m3, '/m³'), costs.currency), unitLabel('m³'));
  };
  type Refill = Extract<Source, { kind: 'refill' }>;
  type Bulk = Extract<Source, { kind: 'bulk' }>;
  type Compressor = Extract<Source, { kind: 'compressor' }>;
  function editCurrency(): void {
    osk.text('Currency symbol', costs.currency, v => {
      const t = v.trim();
      if (t && [...t].length <= 4) change(c => { c.currency = t; });
      else ui.say('Use 1 to 4 characters.', true);
    });
  }
  /** The currency is one symbol for every price; switching does not convert. */
  const CURRENCIES = ['€', '$'];
  function editShop(key: 'machine_per_hour' | 'setup_per_job' | 'minutes_per_sheet' | 'margin_percent', label: string, unit: string): void {
    numberAtLeast(t(label), costs.shop[key], unit, v => change(c => { c.shop[key] = v; }));
  }
  function editRefillPrice(gas: GasKind, source: Refill): void {
    numberAtLeast(t('{0} price per refill', gasKindName(gas)), source.price, costs.currency,
      v => change(c => { c[gas].source = { ...source, price: v }; }));
  }
  function editVolume(gas: GasKind, source: Refill): void {
    numberAtLeast(t('{0} cylinder volume', gasKindName(gas)), source.volume, 'm³',
      v => { if (v > 0) change(c => { c[gas].source = { ...source, volume: v }; }); });
  }
  function editBulkPrice(gas: GasKind, source: Bulk): void {
    numberAtLeast(t('{0} price per {1}', gasKindName(gas), unitLabel('m³')), source.price_per_m3, '/m³',
      v => change(c => { c[gas].source = { ...source, price_per_m3: v }; }));
  }
  function editRunningCost(gas: GasKind, source: Compressor): void {
    numberAtLeast(t('Compressor running cost per hour'), source.cost_per_hour, `${costs.currency}/h`,
      v => change(c => { c[gas].source = { ...source, cost_per_hour: v }; }));
  }
  function estimateFlow(gas: GasKind): void {
    change(c => { c[gas].flow = { kind: 'estimated' }; });
  }
  function manualFlow(gas: GasKind): void {
    change(c => { if (c[gas].flow.kind !== 'manual') c[gas].flow = { kind: 'manual', rate: 100 }; });
  }
  function editFlowRate(gas: GasKind, rate: number): void {
    numberAtLeast(t('{0} flow', gasKindName(gas)), rate, 'L/min',
      v => { if (v > 0) change(c => { c[gas].flow = { kind: 'manual', rate: v }; }); });
  }
</script>

<div class="setting-group gas-costs"><h3>{tl("Gas costs")}</h3>
  <p class="intro">
    {tl("Prices turn each compiled job's gas time into money on the Setup screen. Flow is estimated from the recipe's nozzle and pressure unless you enter one; calibrate it with a 60-second test.")}
  </p>
  {#if problem}<p class="warn-text intro">{problem}</p>{/if}
  <div class="setting">
    <div class="lbl">{tl("Currency symbol")}<small>{tl("Shown before every amount")}</small></div>
    <div class="seg currency" role="group" aria-label={tl("Currency symbol")}>
      {#each CURRENCIES as symbol (symbol)}<button class:on={costs.currency === symbol} aria-pressed={costs.currency === symbol} onclick={() => change(c => { c.currency = symbol; })}>{symbol}</button>{/each}
      <button class:on={!CURRENCIES.includes(costs.currency)} onclick={editCurrency}>{CURRENCIES.includes(costs.currency) ? tl("Other") : costs.currency}</button>
    </div>
  </div>
  <h4 class="shop-head">{tl("Job costs")}</h4>
  <p class="intro">{tl("The Costs card on the Setup screen adds these to the raw material (price in the recipe) and the gas.")}</p>
  <div class="setting">
    <div class="lbl">{tl("Machine hourly rate")}<small>{tl("Power, wear and depreciation, on the run time")}</small></div>
    <button class="val" data-numpad onclick={() => editShop('machine_per_hour', 'Machine hourly rate', `${costs.currency}/h`)}>{money(costs.shop.machine_per_hour, costs.currency)}/h</button>
  </div>
  <div class="setting">
    <div class="lbl">{tl("Setup per job")}<small>{tl("A fixed amount once per job")}</small></div>
    <button class="val" data-numpad onclick={() => editShop('setup_per_job', 'Setup per job', costs.currency)}>{money(costs.shop.setup_per_job, costs.currency)}</button>
  </div>
  <div class="setting">
    <div class="lbl">{tl("Handling per sheet")}<small>{tl("Loading and unloading, at the hourly rate")}</small></div>
    <button class="val" data-numpad onclick={() => editShop('minutes_per_sheet', 'Handling per sheet', 'min')}>{costs.shop.minutes_per_sheet} min</button>
  </div>
  <div class="setting">
    <div class="lbl">{tl("Markup")}<small>{tl("Added to the net cost")}</small></div>
    <button class="val" data-numpad onclick={() => editShop('margin_percent', 'Markup', '%')}>{costs.shop.margin_percent} %</button>
  </div>

  <div class="supplies">
  {#each GASES as gas (gas)}
    {@const supply = costs[gas]}
    <section class="supply" style="--gas:{GAS_COLORS[gas]}">
      <div class="gas-head"><span class="swatch"></span><strong>{gasKindName(gas)}</strong><span class="derived">{priceText(gas)}</span></div>
      {#if gas === 'nitrogen' || gas === 'compressed_air'}<small class="which">{gas === 'nitrogen' ? tl("For recipes that cut with nitrogen") : tl("For recipes that cut with compressed air on the nitrogen valve")}</small>{/if}
      <div class="setting"><div class="lbl">{tl("Source")}</div>
        <div class="seg" role="group" aria-label={t('{0} source', gasKindName(gas))}>
          {#if isAir(gas)}
            <button
              class:on={supply.source.kind === 'compressor'}
              aria-pressed={supply.source.kind === 'compressor'}
              onclick={() => setSource(gas, 'compressor')}
            >{tl("Compressor")}</button>
          {/if}
          <button class:on={supply.source.kind === 'refill'} aria-pressed={supply.source.kind === 'refill'} onclick={() => setSource(gas, 'refill')}>
            {isAir(gas) ? t('Cylinder') : t('Refills')}
          </button>
          {#if !isAir(gas)}
            <button class:on={supply.source.kind === 'bulk'} aria-pressed={supply.source.kind === 'bulk'} onclick={() => setSource(gas, 'bulk')}>
              {t('Bulk per {0}', unitLabel('m³'))}
            </button>
          {/if}
        </div>
      </div>
      {#if supply.source.kind === 'refill'}
        {@const source = supply.source}
        <div class="setting">
          <div class="lbl">{tl("Price per refill")}</div>
          <button class="val" data-numpad onclick={() => editRefillPrice(gas, source)}>{money(source.price, costs.currency)}</button>
        </div>
        <div class="setting">
          <div class="lbl">{tl("Cylinder volume")}<small>{tl("Gas content at standard conditions")}</small></div>
          <button class="val" data-numpad onclick={() => editVolume(gas, source)}>{quantity(source.volume, 'm³', 1)}</button>
        </div>
      {:else if supply.source.kind === 'bulk'}
        {@const source = supply.source}
        <div class="setting">
          <div class="lbl">{t('Price per {0}', unitLabel('m³'))}</div>
          <button class="val" data-numpad onclick={() => editBulkPrice(gas, source)}>{money(toDisplay(source.price_per_m3, '/m³'), costs.currency)}</button>
        </div>
      {:else}
        {@const source = supply.source}
        <div class="setting">
          <div class="lbl">{tl("Running cost")}<small>{tl("Charged per hour the valve is open")}</small></div>
          <button class="val" data-numpad onclick={() => editRunningCost(gas, source)}>{money(source.cost_per_hour, costs.currency)}/h</button>
        </div>
      {/if}
      <div class="setting"><div class="lbl">{tl("Flow")}<small>{unitLabel('L/min')}</small></div>
        <div class="seg" role="group" aria-label={t('{0} flow', gasKindName(gas))}>
          <button class:on={supply.flow.kind === 'estimated'} aria-pressed={supply.flow.kind === 'estimated'} onclick={() => estimateFlow(gas)}>
            {tl("Nozzle estimate")}
          </button>
          <button class:on={supply.flow.kind === 'manual'} aria-pressed={supply.flow.kind === 'manual'} onclick={() => manualFlow(gas)}>{t("Manual")}</button>
        </div>
      </div>
      {#if supply.flow.kind === 'manual'}
        {@const rate = supply.flow.rate}
        <div class="setting">
          <div class="lbl">{tl("Flow rate")}<small>{tl("Used for every nozzle and pressure")}</small></div>
          <button class="val" data-numpad onclick={() => editFlowRate(gas, rate)}>{quantity(rate, 'L/min', 1)}</button>
        </div>
      {/if}
      <div class="setting">
        <div class="lbl">{t("Calibration")}<small class:calibrated={!!supply.calibration}>{calibrationStatus(costs, gas)}</small></div>
        <button class="btn btn-ghost" disabled={busy} onclick={() => (calibrating = gas)}>{t("Calibrate")}</button>
      </div>
    </section>
  {/each}
  </div>

</div>

{#if calibrating}<GasCalibration gas={calibrating} onclose={() => (calibrating = null)} />{/if}

<style>
  .currency { flex-wrap: nowrap; flex: none; }
  .currency button { min-width: 44px; padding: 0 10px; white-space: nowrap; }
  .shop-head { margin: 8px 0 0; font-size: var(--t-base); }
  .intro { margin: 0; font-size: var(--t-sm); color: var(--ink-3); }
  .gas-costs { grid-column: 1 / -1; }
  .supplies { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: 12px; }
  .supply { display: flex; flex-direction: column; gap: 6px; padding: 12px 14px 4px; border: 1px solid var(--line); border-radius: var(--r-s); }
  .gas-head { display: flex; align-items: center; gap: 10px; min-height: 32px; }
  .gas-head strong { font-size: var(--t-base); }
  .swatch { width: 14px; height: 14px; border-radius: 50%; background: var(--gas); flex: none; }
  .derived { margin-left: auto; font-size: var(--t-sm); font-weight: 600; color: var(--ink-2); }
  .supply .seg button { min-height: 44px; padding: 0 12px; }
  .supply .setting .lbl { min-width: 56px; }
  .which { color: var(--ink-3); font-size: var(--t-sm); }
  small.calibrated { color: var(--ink-2); }
</style>
