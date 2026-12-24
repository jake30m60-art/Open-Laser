<script lang="ts">
  import { t } from '../../i18n/index';

  // Setup with nothing open, as on the first start and once the sheet is cleared.
  import { beginProject } from '../../lib/sketch-workflow';
  import { ui } from '../../stores/ui.svelte';

  let { ontext }: { ontext: () => void } = $props();
</script>

<div class="start">
  <h2>{t("What would you like to cut?")}</h2>
  <button class="btn btn-primary lg block" onclick={() => beginProject('new')}>{t("New sketch")}</button>
  <button class="btn btn-ghost lg block" onclick={() => (ui.tab = 'parts')}>{t("Open a part")}</button>
  <button class="btn btn-ghost lg block" onclick={ontext}>{t("Add text")}</button>
</div>

<style>
  .start { flex: 1; display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 14px 0 6px; }
</style>
