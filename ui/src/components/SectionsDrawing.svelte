<script lang="ts">
  // The sections of a large job around the one prepared or cut now: what the
  // others cut, where they meet, their numbers, and the crosses each engraves
  // for the next. Inside a Stage, in drawing millimetres.
  import type { SectionsView } from '../api';
  import { crossPath, crossZone, otherSections, sectionsBox } from '../lib/sections';
  import { distance, unitLabel } from '../lib/units.svelte';

  let { sections, mark, faint = false, zone = null, lengths = false, moved = [] }: {
    sections: SectionsView;
    /** A length that keeps its size on the screen. */
    mark: number;
    /** On Run only the section that is up stands out. */
    faint?: boolean;
    /** The boundary a cross is being placed beside. */
    zone?: number | null;
    /** How long every section is, under its number. */
    lengths?: boolean;
    /** The boundaries being dragged. */
    moved?: number[];
  } = $props();
  const list = $derived(sections.sections);
  const box = $derived(sectionsBox(list));
  const others = $derived(otherSections(sections));
  const strip = $derived(zone === null ? null : crossZone(list, zone));
  const edges = $derived(list.slice(0, -1).map((section) => section.to));
  /** As long as the machine reaches: it cannot get longer. */
  const full = (length: number) => length > sections.longest - 0.5;
</script>

{#if box && list.length > 1}
  <g class="sections" class:faint pointer-events="none">
    {#if strip}<rect class="zone" x={strip.minX} y={strip.minY} width={strip.maxX - strip.minX} height={strip.maxY - strip.minY} />{/if}
    <path class="path cut" d={others.ahead} vector-effect="non-scaling-stroke" />
    <path class="path done" d={others.done} vector-effect="non-scaling-stroke" />
    {#each edges as y, i}<path class="edge" class:moving={moved.includes(i)} d="M{box.minX - 5 * mark} {y}H{box.maxX + 5 * mark}" vector-effect="non-scaling-stroke" />{/each}
    {#each list as section, i}
      <g class="number" class:up={i === sections.active} class:over={i < sections.done}
        transform="translate({box.minX - 5 * mark} {(section.from + section.to) / 2}) scale(1 -1)">
        <circle r={2.4 * mark} vector-effect="non-scaling-stroke" />
        <text font-size={3 * mark} dy={1.05 * mark}>{i + 1}</text>
        {#if lengths}<text class="length" class:full={full(section.to - section.from)} font-size={2.2 * mark} dy={6.2 * mark}>{distance(section.to - section.from, 0)} {unitLabel('mm')}</text>{/if}
      </g>
      {#each section.marks ?? [] as at}<path class="cross" class:moving={moved.includes(i)} d={crossPath(at, Math.max(sections.mark_size, 2.5 * mark))} vector-effect="non-scaling-stroke" />{/each}
    {/each}
  </g>
{/if}

<style>
  .faint .path.cut { opacity:.3; }
  .edge { fill:none; stroke:var(--accent); stroke-width:1.5; stroke-dasharray:10 6; }
  .edge.moving { stroke-width:3; stroke-dasharray:none; }
  .zone { fill:var(--accent); fill-opacity:.1; }
  .cross { fill:none; stroke:#c2410c; stroke-width:2; }
  .cross.moving { opacity:.4; }
  .number circle { fill:var(--panel); stroke:var(--accent); stroke-width:1.5; }
  .number text { fill:var(--ink); text-anchor:middle; font-weight:700; }
  .number .length { font-weight:600; }
  .number .length.full { fill:var(--warn); }
  .number.up circle { fill:var(--accent); }
  .number.up text:not(.length) { fill:var(--accent-ink); }
  .number.over:not(.up) { opacity:.55; }
</style>
