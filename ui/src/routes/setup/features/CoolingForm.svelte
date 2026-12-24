<script lang="ts">
  import { t } from '../../../i18n/index';

  // Cooling stops: pauses in the cut that let the heat spread.
  import Chips from '../../../components/params/Chips.svelte';
  import Placed from '../../../components/params/Placed.svelte';
  import Stepper from '../../../components/params/Stepper.svelte';
  import Toggle from '../../../components/params/Toggle.svelte';
  import { defaultCooling } from '../../../lib/features';
  import type { Features } from '../../../api';
  import { askPercentages, spots, type PickFeature, type SetFeatures } from './form';

  let { features, on, contours, set, pick, alone = false }: {
    features: Features;
    on: boolean;
    /** How many contours the drawing has. */
    contours: number;
    /** For contours chosen on the drawing, which cannot have picked places of their own. */
    alone?: boolean;
    set: SetFeatures;
    pick: (feature: PickFeature) => void;
  } = $props();

  const PLACEMENTS = [['automatic', t('Automatic')], ['manual', t('Picked')]] as const;
  const cooling = $derived(features.cooling ?? defaultCooling());

  const setDwell = (v: number) => set((f) => { f.cooling!.dwell = Math.max(1, Math.round(v * 1000)); });
  function setPlacement(v: string): void {
    set((f) => {
      f.cooling!.placement = v === 'automatic'
        ? { automatic: { at_start: true, corners_below: 60 } }
        : { manual: spots(f.cooling!.placement) };
    });
  }
  /** Changes the automatic placement, if that is what the cooling uses. */
  function editAutomatic(change: (auto: { at_start: boolean; corners_below: number | null }) => void): void {
    set((f) => { const p = f.cooling!.placement; if ('automatic' in p) change(p.automatic); });
  }
  const setAtStart = (v: boolean) => editAutomatic((a) => { a.at_start = v; });
  const setCorners = (v: boolean) => editAutomatic((a) => { a.corners_below = v ? 60 : null; });
  const setCornerAngle = (v: number) => editAutomatic((a) => { a.corners_below = Math.min(180, v); });
  const clearPicked = () => set((f) => { f.cooling!.placement = { manual: [] }; });
</script>

{#if !alone}<button class="btn btn-soft" onclick={() => askPercentages(features, 'cooling', contours, set)} disabled={!on}>{t("Enter positions (%)…")}</button>{/if}
<Stepper label={t("Dwell")} min={0.01} max={60} value={cooling.dwell / 1000} unit="s" step={0.1} disabled={!on} apply={setDwell} />
{#if !alone}<Chips label={t("Placement")} options={PLACEMENTS} current={'automatic' in cooling.placement ? 'automatic' : 'manual'} disabled={!on} apply={setPlacement} />{/if}
{#if 'automatic' in cooling.placement}
  {@const auto = cooling.placement.automatic}
  <Toggle label={t("Cool after the pierce")} value={auto.at_start} disabled={!on} apply={setAtStart} />
  <Toggle label={t("Cool at sharp corners")} value={auto.corners_below !== null} disabled={!on} apply={setCorners} />
  {#if auto.corners_below !== null}
    <Stepper label={t("Corners sharper than")} max={180} value={auto.corners_below} unit="°" step={5} disabled={!on} apply={setCornerAngle} />
  {/if}
{:else}
  <Placed count={cooling.placement.manual.length} what="stop" disabled={!on} onclear={clearPicked} onpick={() => pick('cooling')} />
{/if}
