<script lang="ts">
  // What a finger or the mouse takes hold of to divide a large job by hand:
  // every boundary along its whole length, with a knob at its right end, and
  // every section at its number. Drawn over everything else in the Stage;
  // the canvas reads `data-section-drag` from what was hit.
  import type { SectionsView } from '../api';
  import { sectionsBox } from '../lib/sections';

  let { sections, mark, pixel }: {
    sections: SectionsView;
    /** The length `SectionsDrawing` draws with. */
    mark: number;
    /** One pixel of the screen, in drawing millimetres. */
    pixel: number;
  } = $props();
  const list = $derived(sections.sections);
  const box = $derived(sectionsBox(list));
  const edges = $derived(list.slice(0, -1).map((section) => section.to));
  const ends = $derived(box && { left: box.minX - 5 * mark, right: box.maxX + 5 * mark });
  /** The number as drawn, in pixels. */
  const disc = $derived((2.4 * mark) / pixel);
</script>

{#if ends && list.length > 1}
  <g class="section-handles">
    {#each edges as y, i}
      <g data-section-drag="boundary:{i}">
        <path class="hit" d="M{ends.left} {y}H{ends.right}" vector-effect="non-scaling-stroke" />
        <g transform="translate({ends.right} {y}) scale({pixel} {-pixel})">
          <circle class="reach" r="24" />
          <circle class="knob" r="14" />
          <path class="arrows" d="M-4 -3.5L0 -8L4 -3.5M-4 3.5L0 8L4 3.5" />
        </g>
      </g>
    {/each}
    {#each list as section, i}
      <g data-section-drag="section:{i}" transform="translate({ends.left} {(section.from + section.to) / 2}) scale({pixel} {-pixel})">
        <circle class="reach" r={Math.max(24, disc)} />
        <path class="arrows" d="M-4 {-disc - 4}l4 -4.5l4 4.5M-4 {disc + 4}l4 4.5l4 -4.5" />
      </g>
    {/each}
  </g>
{/if}

<style>
  .section-handles > g { cursor:ns-resize; }
  .hit { fill:none; stroke:transparent; stroke-width:44; pointer-events:stroke; }
  .reach { fill:transparent; pointer-events:all; }
  .knob { fill:var(--panel); stroke:var(--accent); stroke-width:2; }
  .arrows { fill:none; stroke:var(--accent); stroke-width:2; stroke-linecap:round; stroke-linejoin:round; }
</style>
