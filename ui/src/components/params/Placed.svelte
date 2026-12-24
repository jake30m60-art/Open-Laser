<script lang="ts">
  import { t } from '../../i18n/index';

  // How many places were picked on the drawing, with Clear and Pick.
  import { plural } from '../../lib/format';

  let { count, what, disabled = false, onclear, onpick }: {
    count: number;
    /** What one place is, such as "joint". */
    what: string;
    disabled?: boolean;
    onclear: () => void;
    onpick: () => void;
  } = $props();
</script>

<div class="param"><div class="lbl">{t('{0} on the drawing', plural(count, what))}</div>
  <div class="row">
    <button class="btn btn-ghost" onclick={onclear} disabled={disabled || count === 0}>{t("Clear")}</button>
    <button class="btn btn-soft" onclick={onpick} {disabled}>{t("Pick")}</button>
  </div>
</div>

<style>
  /* A long label pushes the buttons onto their own line instead of off the panel. */
  .param { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 12px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; margin-left: auto; }
  .row .btn { flex: none; white-space: nowrap; }
</style>
