<script lang="ts">
  import { t } from '../../i18n/index';

  // Whether a change goes to the same contours of every identical part on
  // the sheet, as after nesting, or stays with the ones chosen.
  import { ui } from '../../stores/ui.svelte';

  let { parts = 0 }: {
    /** How many identical parts there are, where that is one number. */
    parts?: number;
  } = $props();

  const all = $derived(parts ? t('Applies to all {0} identical parts', parts) : t('Applies to all identical parts'));
</script>

<div class="same">
  <span>{ui.same ? all : t('Applies only here')}</span>
  <button class="switch small" class:on={ui.same} aria-label={all} aria-pressed={ui.same} onclick={() => (ui.same = !ui.same)}></button>
</div>

<style>
  .same { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; font-weight: 600; }
  .same span { min-width: 0; }
</style>
