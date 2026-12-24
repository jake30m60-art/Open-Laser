<script lang="ts">
  import { t } from '../../../i18n/index';

  // Where each contour's cut starts and which way it runs. How its end meets
  // its start is set with the exit lead.
  import Chips from '../../../components/params/Chips.svelte';
  import Placed from '../../../components/params/Placed.svelte';
  import Stepper from '../../../components/params/Stepper.svelte';
  import { WORDS } from '../../../lib/features';
  import { explain } from '../../../lib/format';
  import { featureEdits } from '../../../stores/feature-edits';
  import { ui } from '../../../stores/ui.svelte';
  import type { Features } from '../../../api';
  import type { PickFeature, SetFeatures } from './form';

  let { features, selectedContours, set, pick }: {
    features: Features;
    /** The contours this is for; none for a layer's or the job's. */
    selectedContours: number[];
    set: SetFeatures;
    /** Starts picking start points on the drawing. */
    pick: (feature: PickFeature) => void;
  } = $props();

  const POSITIONS = [['keep', WORDS['keep']!], ['automatic', WORDS['automatic']!], ['manual', t('Along each contour')]] as const;
  const DIRECTIONS = [['keep', WORDS['keep']!], ['clockwise', t('Clockwise')], ['counterclockwise', t('Counterclockwise')], ['reverse', WORDS['reverse']!]] as const;

  const start = $derived(features.start);
  const chosen = $derived(new Set(selectedContours));
  /** The start points picked on the contours this is for. */
  const spots = $derived(chosen.size ? start.spots.filter((s) => chosen.has(s.contour)) : start.spots);

  const setPosition = (v: string) => set((f) => { f.start.position = v === 'manual' ? { manual: 0.5 } : (v as 'keep' | 'automatic'); });
  const setAlong = (v: number) => set((f) => { f.start.position = { manual: Math.min(100, v) / 100 }; });
  const setDirection = (v: string) => set((f) => { f.start.direction = v as Features['start']['direction']; });
  /** Picked starts are kept with the job, whatever the rest applies to. */
  function clearSpots(): void {
    const contours = chosen;
    featureEdits.change((f) => { f.start.spots = f.start.spots.filter((s) => contours.size > 0 && !contours.has(s.contour)); })
      .catch((error) => ui.say(explain(error), true));
  }
</script>

<Chips label={t("Start point")} options={POSITIONS} current={typeof start.position === 'string' ? start.position : 'manual'} apply={setPosition} />
{#if typeof start.position !== 'string'}
  <Stepper label={t("Along the contour")} max={100} value={Math.round(start.position.manual * 100)} unit="%" step={5} apply={setAlong} />
{/if}
<Placed count={spots.length} what="chosen start" onclear={clearSpots} onpick={() => pick('start')} />
<Chips label={t("Direction")} options={DIRECTIONS} current={start.direction} apply={setDirection} />
