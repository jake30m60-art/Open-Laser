<script lang="ts">
  import { t } from '../../i18n/index';

  // A close look at the place a setting changes, which the whole drawing is
  // too small to show: the start of a contour with its leads and seam, a
  // joint, or the beam beside the drawn line. It shows the prepared cut, so
  // it follows each change by itself.
  import type { Features, Preview, PreviewContour } from '../../api';
  import { beside, cutDetail, lengthOf, shortened } from '../../lib/cut-detail';
  import { selectionView } from '../../lib/selection-machining';
  import { pathOf } from '../../lib/svg';
  import { quantity } from '../../lib/units.svelte';

  let { of, preview, features, selected, layer }: {
    of: 'leads' | 'joints' | 'kerf';
    preview: Preview | null;
    /** The job's features, from which each contour's own are read. */
    features: Features;
    selected: number[];
    layer: string | null;
  } = $props();

  const W = 360, H = 190;
  const marks = $derived(new Set((features.layers ?? []).filter((l) => l.mode === 'mark').map((l) => l.name)));
  const chosen = $derived(new Set(selected));
  /** The contour looked at: a selected one, else the first that shows it. */
  const contour = $derived.by((): PreviewContour | null => {
    const cuts = (preview?.contours ?? []).filter((c) => !marks.has(c.layer) && c.paths.length);
    const mine = cuts.filter((c) => c.sources.some((s) => chosen.has(s)));
    const pool = mine.length ? mine : layer ? cuts.filter((c) => c.layer === layer) : cuts;
    if (of === 'joints') return pool.find((c) => c.paths.some((p) => p.kind === 'joint')) ?? null;
    return pool.find((c) => c.closed) ?? pool[0] ?? null;
  });
  const own = $derived(contour ? selectionView(features, contour.sources[0] ?? -1, contour.layer) : features);
  const detail = $derived(contour ? cutDetail(contour, own) : null);
  const drawn = $derived(of === 'kerf' && contour
    ? (preview?.source_contours ?? []).filter((c) => c.sources.some((s) => contour.sources.includes(s))).flatMap((c) => c.paths.map((p) => p.points)) : []);

  /** What must be in the picture. */
  const frame = $derived.by(() => {
    if (!detail) return null;
    const joint = detail.joints[0];
    const points: (readonly number[])[] = of === 'joints' ? joint ?? [detail.start]
      : of === 'kerf' ? [detail.start]
      : [detail.start, ...(detail.leadIn ?? []), ...(detail.leadOut ?? []), ...(detail.seam?.points ?? [])];
    const xs = points.map((p) => p[0]!), ys = points.map((p) => p[1]!);
    const x = (Math.min(...xs) + Math.max(...xs)) / 2, y = (Math.min(...ys) + Math.max(...ys)) / 2;
    const least = of === 'kerf' ? Math.max(1, (own.kerf?.width ?? 0.2) * 8) : 3;
    const h = Math.max(least, (Math.max(...ys) - Math.min(...ys)) * 1.5, (Math.max(...xs) - Math.min(...xs)) * 1.35 * H / W);
    return { x, y, w: h * W / H, h };
  });
  const px = $derived(frame ? frame.h / H : 1);
  const second = $derived(detail?.seam?.kind === 'overcut' ? beside(detail.seam.points, 7 * px, detail.leadIn?.[0] ?? null) : null);
  const mm = (v: number) => quantity(v, 'mm');
  /** A length read off the drawn cut; its coordinates are rounded. */
  const measured = (points: readonly (readonly number[])[]) => mm(Math.round(lengthOf(points) * 100) / 100);
  const shortIn = $derived(contour && detail ? shortened(contour, own, 'entry', detail.leadIn) : null);
  const shortOut = $derived(contour && detail ? shortened(contour, own, 'exit', detail.leadOut) : null);
</script>

{#if detail && frame}
  <figure class="lens" aria-label={t("Close-up of the cut")}>
    <svg viewBox="{frame.x - frame.w / 2} {-frame.y - frame.h / 2} {frame.w} {frame.h}" aria-hidden="true">
      {#each drawn as line}<path class="drawn" d={pathOf(line)} />{/each}
      {#if of === 'kerf' && own.kerf}<path class="beam" d={pathOf(detail.cut)} stroke-width={own.kerf.width} />{/if}
      {#each contour!.paths as path}
        {#if path.kind !== 'joint'}<path class="run {path.kind}" d={pathOf(path.points)} />{/if}
      {/each}
      {#each detail.joints as joint}<path class="gap" d={pathOf(joint)} />{/each}
      {#if detail.seam?.kind === 'gap'}<path class="gap" d={pathOf(detail.seam.points)} />{/if}
      {#if second}<path class="overcut" d={pathOf(second)} />{/if}
      <circle cx={detail.start[0]} cy={-detail.start[1]} r={4 * px} />
    </svg>
    <figcaption>
      {#if of === 'leads'}
        {#if detail.leadIn}<span class="lead_in">{t("Lead-in")} <b>{measured(detail.leadIn)}</b>{#if shortIn}<em>{t("instead of {0}, no room", mm(shortIn))}</em>{/if}</span>{/if}
        {#if detail.leadOut}<span class="lead_out">{t("Lead-out")} <b>{measured(detail.leadOut)}</b>{#if shortOut}<em>{t("instead of {0}, no room", mm(shortOut))}</em>{/if}</span>{/if}
        {#if detail.seam}<span class={detail.seam.kind}>{detail.seam.kind === 'gap' ? t("Gap") : t("Overcut")} <b>{mm(detail.seam.length)}</b></span>{/if}
      {:else if of === 'joints'}<span class="gap">{t("Stays standing")} <b>{measured(detail.joints[0]!)}</b></span>
      {:else}
        <span class="drawn">{t("As drawn")}</span><span class="beam">{t("Beam")} <b>{mm(own.kerf?.width ?? 0)}</b></span>
      {/if}
    </figcaption>
  </figure>
{/if}

<style>
  .lens { flex:none; position:sticky; top:0; z-index:2; margin:0; border:1px solid var(--line); border-radius:12px; background:var(--bg); overflow:hidden; box-shadow:0 6px 14px color-mix(in srgb, var(--bg) 70%, transparent); }
  svg { display:block; width:100%; height:auto; aspect-ratio:360 / 190; }
  path { fill:none; vector-effect:non-scaling-stroke; stroke-linecap:round; stroke-linejoin:round; }
  .run { stroke:var(--ink-2); stroke-width:2.5; }
  /* Wider, so it shows on both sides where the exit runs back along it. */
  .run.lead_in { stroke:#a66bdc; stroke-width:9; }
  .run.lead_out { stroke:#23a5a2; stroke-width:4; }
  .overcut { stroke:#e3b505; stroke-width:4; }
  .gap { stroke:#ff4fd8; stroke-width:4; stroke-dasharray:2 7; }
  .drawn { stroke:var(--ink-3); stroke-width:1.5; stroke-dasharray:5 4; }
  svg .beam { stroke:var(--accent); opacity:.35; vector-effect:none; stroke-linecap:butt; }
  circle { fill:var(--accent); }
  figcaption { display:flex; flex-wrap:wrap; gap:4px 14px; padding:8px 12px; border-top:1px solid var(--line); font-size:var(--t-sm); color:var(--ink-2); }
  figcaption:empty { display:none; }
  span { display:inline-flex; flex-wrap:wrap; align-items:center; gap:0 6px; --c:var(--ink-3); }
  span::before { content:''; width:14px; height:4px; border-radius:2px; background:var(--c); }
  span.lead_in { --c:#a66bdc; } span.lead_out { --c:#23a5a2; } span.overcut { --c:#e3b505; } span.gap { --c:#ff4fd8; } span.beam { --c:var(--accent); }
  b { color:var(--ink); font-variant-numeric:tabular-nums; }
  em { font-style:normal; color:var(--warn); }
</style>
