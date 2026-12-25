<script lang="ts">
  import { t } from '../../i18n/index';
  import { unitLabel } from '../../lib/units.svelte';
  // One control of the recipe: a number or text box that opens the
  // keypad, a flag that flips, or the gas selections as chips. A pressure
  // whose gas has no proportional output is set at the regulator, and a
  // gas selection the machine has no valve for is shown as unwired.
  import { bare, field, gasName, isOn, pairedGas, type Editor } from '../../lib/recipe';
  import { SUPPLY, choiceName, gasChoices, nitrogenValve, type GasChoice } from '../../lib/gas-names';

  let { ed, key, label, big = false, row = false, plain = false, note, value, oncommit }: {
    ed: Editor;
    key: string;
    /** A label other than the field's own. */
    label?: string;
    /** A large control, as the main pages show. */
    big?: boolean;
    /** A flag as a row with its switch at the end, as the sheets show. */
    row?: boolean;
    /** The gas chips alone, without a label.  */
    plain?: boolean;
    note?: string;
    /** A value other than the key's own, for a control over several keys. */
    value?: string;
    oncommit?: (value: string) => void;
  } = $props();

  const f = $derived(field(key));
  const v = $derived(value ?? ed.values[key] ?? '');
  /** The cutting gas also says what is connected to the nitrogen valve; the
   *  other gases of the recipe then take the same. */
  const cutting = $derived(key === 'CutGasType');
  const changed = $derived(key in ed.edits || (cutting && SUPPLY in ed.edits));
  const wired = (selector: number) => ed.a.gases.includes(selector);
  /** The wired selections, plus the recipe's own when it is not wired. */
  const choices = $derived([...new Set([...ed.a.gases, ...(v !== '' && Number.isFinite(Number(v)) ? [Number(v)] : [])])].sort((a, b) => a - b));
  const options = $derived<GasChoice[]>(cutting ? gasChoices(choices) : choices.map((selector) => ({ selector, supply: nitrogenValve(selector) ? ed.supply : null })));
  const chosen = (o: GasChoice) => v === String(o.selector) && (!cutting || o.supply === ed.supply);
  function choose(o: GasChoice): void {
    if (cutting && o.supply) ed.setMany({ [key]: String(o.selector), [SUPPLY]: o.supply });
    else ed.set(key, String(o.selector));
  }
  const gasKey = $derived(pairedGas(key));
  const regulator = $derived(gasKey !== null && ed.a.gas && !ed.a.pressure(Number(ed.values[gasKey] ?? -1)));
  const tap = () => ed.tap(key, oncommit ? { value: v, commit: oncommit } : undefined);
</script>

{#snippet chips()}
  {#if ed.a.fixedGas !== null}
    <div class="box static"><b>{gasName(ed.a.fixedGas)}</b>{#if !wired(ed.a.fixedGas)}<span class="unit">{t("valve not assigned")}</span>{/if}</div>
  {:else}
  <div class="chips" class:pairs={options.length === 4}>{#each options as o (`${o.selector}${o.supply ?? ''}`)}<button class="chip" class:on={chosen(o)} class:warn={!wired(o.selector)} onclick={() => choose(o)}>{wired(o.selector) ? choiceName(o, choices) : t("Unwired {0}", o.selector)}</button>{/each}</div>
  {#if cutting && nitrogenValve(v) && ed.supply === null}<small class="muted">{t("Choose what is connected to this valve: the gas costs go by it.")}</small>{/if}
  {/if}
{/snippet}

{#if f.kind === 'gas' && plain}
  {@render chips()}
{:else if f.kind === 'flag' && row}
  <div class="toggle-row" class:changed>
    <div><strong>{t(label ?? f.label)}</strong>{#if note ?? f.explain}<small>{t(note ?? f.explain)}</small>{/if}</div>
    <button class="switch" class:on={isOn(v)} onclick={tap} aria-label={t(label ?? f.label)}></button>
  </div>
{:else}
  <div class="fld" class:changed class:big>
    <span class="lbl">{t(label ?? f.label)}{#if f.explain && !note}<small class="explain">{t(f.explain)}</small>{/if}</span>
    {#if f.kind === 'gas'}
      {@render chips()}
    {:else if regulator}
      <div class="box static"><b>{t("Set at regulator")}</b>{#if v !== ''}<span class="unit">{t("file says")} {bare(key, v)} {unitLabel(f.unit ?? '')}</span>{/if}</div>
    {:else}
      <button class="box" class:on={ed.editing === key} data-numpad={f.kind !== 'flag' || undefined} onclick={tap}>
        <b>{f.kind === 'flag' ? t(bare(key, v)) : bare(key, v)}</b>
        {#if f.kind === 'flag'}<span class="switch small" class:on={isOn(v)}></span>{:else if f.unit}<span class="unit">{unitLabel(f.unit ?? '')}</span>{/if}
      </button>
    {/if}
    {#if note}<small class="muted">{t(note)}</small>{/if}
  </div>
{/if}

<style>
  /* Four gases in two rows of two, so that a long name stays on one line. */
  .chips.pairs { display: grid; grid-template-columns: 1fr 1fr; }
</style>
