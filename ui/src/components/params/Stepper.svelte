<script lang="ts">
  import { t } from '../../i18n/index';

  // A number with − and + either side; a tap on the number types a new one.
  // A value outside its range becomes the nearest one inside, and the screen says so.
  import { displayNumber, unitLabel } from '../../lib/units.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { ui } from '../../stores/ui.svelte';

  let { label, value, unit, step, min = 0, max = Infinity, disabled = false, apply }: {
    label: string;
    value: number;
    unit: string;
    step: number;
    min?: number;
    max?: number;
    disabled?: boolean;
    apply: (v: number) => void;
  } = $props();

  const down = () => apply(within(+(value - step).toFixed(3)));
  const up = () => apply(within(+(value + step).toFixed(3)));
  function type(): void {
    if (!disabled) osk.number(label, value, unit, typed);
  }
  const within = (v: number) => Math.min(max, Math.max(min, v));
  const shown = (v: number) => `${displayNumber(v, unit, 3)}${unitLabel(unit) ? ` ${unitLabel(unit)}` : ''}`;
  function typed(v: number): void {
    const kept = within(v);
    if (kept !== v) ui.say(max === Infinity ? t('{0}: at least {1}. Set to {2}.', t(label), shown(min), shown(kept)) : t('{0}: {1} to {2}. Set to {3}.', t(label), shown(min), shown(max), shown(kept)));
    apply(kept);
  }
</script>

<div class="param"><div class="lbl">{t(label)}</div>
  <div class="stepper">
    <button onclick={down} disabled={disabled || value <= min}>−</button>
    <div class="val tappable" data-numpad role="button" aria-disabled={disabled} tabindex={disabled ? -1 : 0}
      onclick={type} onkeydown={() => undefined}>{displayNumber(value, unit, step < 0.1 ? 2 : ['', '°', '%'].includes(unit) && Number.isInteger(value) && Number.isInteger(step) ? 0 : 1)}<small>{unitLabel(unit)}</small></div>
    <button onclick={up} disabled={disabled || value >= max}>+</button>
  </div>
</div>
