<script lang="ts">
  import { t } from '../i18n/index';

  // The one material summary (lib/summary.ts): speed, power, duty,
  // frequency, gas and pressure, nozzle, focus, lens, cut height and
  // pierce, in that order and under those names on every screen, those the
  // recipe says. `line` runs them together as one wrapping line for lists and
  // narrow headers, only those in `keys` when it is given; `compact` lists
  // one name and value to a row, for a side panel.
  import { summaryItems, type SummaryKey, type SummarySource } from '../lib/summary';

  let { source, variant = 'line', keys }: { source: SummarySource; variant?: 'line' | 'compact'; keys?: readonly SummaryKey[] } = $props();
  const items = $derived(summaryItems(source).filter((i) => i.set && (!keys || keys.includes(i.key))));
</script>

{#if variant === 'line'}
  <span class="summary-line">{#each items as item, n (item.key)}{#if n}<span class="sep" aria-hidden="true">·</span>{' '}{/if}<span class="item"><span class="k">{t(item.label)}</span> {t(item.value)}</span>{/each}</span>
{:else}
  <dl class="summary-compact">
    {#each items as item (item.key)}
      <div><dt>{t(item.label)}</dt><dd>{t(item.value)}</dd></div>
    {/each}
  </dl>
{/if}

<style>
  .summary-compact { display: grid; gap: 4px; margin: 0; }
  .summary-compact div { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; min-width: 0; }
  .summary-compact dt { font-size: var(--t-sm); color: var(--ink-3); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .summary-compact dd { flex: none; margin: 0; font-size: var(--t-sm); font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .summary-line { font-size: var(--t-sm); color: var(--ink-2); line-height: 1.5; overflow-wrap: anywhere; }
  .summary-line .item { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .summary-line .k { color: var(--ink-3); }
  .summary-line .sep { color: var(--ink-3); margin-left: .4em; }
</style>
