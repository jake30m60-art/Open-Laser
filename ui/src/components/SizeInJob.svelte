<script lang="ts">
  import { t } from '../i18n/index';

  // A sketch shows its part as it is drawn. The open job may have it larger
  // or smaller, and then what is drawn here comes out in that size.
  import { sizesIn } from '../lib/job-parts';
  import { sketchStore as store } from '../sketch/store.svelte';
  import { server } from '../stores/server.svelte';

  const sizes = $derived(sizesIn(server.doc?.draft, store.sourcePart));
  const size = $derived(sizes[0] ?? 1);
</script>

{#if sizes.length > 1}<div class="size-in-job" role="note">{t("The job has this part in several sizes.")}</div>
{:else if size !== 1}<div class="size-in-job" role="note">{t("At {0} % in the job: 10 mm here are {1} mm there.", +(size * 100).toFixed(1), +(size * 10).toFixed(2))}</div>{/if}

<style>
  .size-in-job { padding: 5px 11px; border: 1px solid var(--warn); border-radius: 9px; background: var(--panel); color: var(--ink); font-size: var(--t-sm); }
</style>
