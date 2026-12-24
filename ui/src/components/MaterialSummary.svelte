<script lang="ts">
  import { t } from '../i18n/index';

  // The one material summary (lib/summary.ts): speed, power, duty,
  // frequency, gas and pressure, nozzle, focus, lens, cut height and
  // pierce, in that order and under those names on every screen. `grid`
  // lays every value out as a tile, `—` where the recipe does not say;
  // `line` runs the values that are set together as one wrapping line for
  // lists and narrow headers; `compact` lists the values that are set, one
  // name and value to a row, for a side panel. With `ontap` the grid's tiles
  // are buttons that open the value for editing.
  import { summaryItems, type SummaryKey, type SummarySource } from '../lib/summary';

  let { source, variant = 'grid', ontap }: { source: SummarySource; variant?: 'grid' | 'line' | 'compact'; ontap?: (key: SummaryKey) => void } = $props();
  const items = $derived(summaryItems(source));
</script>

{#if variant === 'line'}
  <span class="summary-line">{#each items.filter((i) => i.set) as item, n (item.key)}{#if n}<span class="sep" aria-hidden="true">·</span>{' '}{/if}<span class="item"><span class="k">{t(item.label)}</span> {t(item.value)}</span>{/each}</span>
{:else if variant === 'compact'}
  <dl class="summary-compact">
    {#each items.filter((i) => i.set) as item (item.key)}
      <div><dt>{t(item.label)}</dt><dd>{t(item.value)}</dd></div>
    {/each}
  </dl>
{:else}
  <dl class="summary-grid">
    {#each items as item (item.key)}
      {#if ontap}
        <div class="tap" class:unset={!item.set}><button type="button" onclick={() => ontap(item.key)} aria-label={t("Edit {0}", t(item.label))}><dt>{t(item.label)}</dt><dd>{t(item.value)}</dd></button></div>
      {:else}
        <div class:unset={!item.set}><dt>{t(item.label)}</dt><dd>{t(item.value)}</dd></div>
      {/if}
    {/each}
  </dl>
{/if}

<style>
  .summary-grid div.tap { padding: 0; }
  .summary-grid div.tap button { display: flex; flex-direction: column; gap: 2px; width: 100%; min-height: 44px; padding: 8px 10px; border: 0; border-radius: 10px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .summary-grid div.tap:hover { border-color: var(--accent); }
  .summary-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(max(172px, 18%), 1fr)); gap: 8px; margin: 0; }
  .summary-grid div { display: flex; flex-direction: column; gap: 2px; min-width: 0; padding: 8px 10px; border-radius: 10px; background: var(--panel-2); border: 1px solid var(--line); }
  .summary-grid dt { font-size: var(--t-sm); color: var(--ink-3); }
  .summary-grid dd { margin: 0; font-size: var(--t-base); font-weight: 700; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .summary-grid .unset dd { color: var(--ink-3); font-weight: 600; }
  .summary-compact { display: grid; gap: 4px; margin: 0; }
  .summary-compact div { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; min-width: 0; }
  .summary-compact dt { font-size: var(--t-sm); color: var(--ink-3); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .summary-compact dd { flex: none; margin: 0; font-size: var(--t-sm); font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .summary-line { font-size: var(--t-sm); color: var(--ink-2); line-height: 1.5; overflow-wrap: anywhere; }
  .summary-line .item { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .summary-line .k { color: var(--ink-3); }
  .summary-line .sep { color: var(--ink-3); margin-left: .4em; }
</style>
