<script lang="ts">
  // Large format: a drawing longer than the table is cut in sections, the
  // sheet pushed on between them. Here it is divided, and here is set how the
  // two crosses are engraved by which the pushed sheet is found again.
  // Pushing and finding it happens beside the axes, on Run.
  import { onDestroy } from 'svelte';
  import { t } from '../../i18n/index';
  import Stepper from '../../components/params/Stepper.svelte';
  import { api } from '../../api/client';
  import type { SectionsChange } from '../../api';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { withBusy } from '../../lib/busy';
  import { isEngraving, sameMaterial } from '../../lib/engraving';
  import { frameOf } from '../../lib/frame';
  import { materialLabel } from '../../lib/materials';
  import { gasLabel } from '../../lib/gas-names';
  import { andDetail } from '../../lib/recipe-choice';
  import { serverText } from '../../lib/plain';
  import { available, field, num, refused, shown } from '../../lib/recipe';
  import { askNewSheet } from '../../lib/new-sheet';
  import { boundariesOf, crossRoom, drawingBox, movedBoundaries, sameBoundaries, sectionsOf, SHORTEST, tableFit, type Point } from '../../lib/sections';
  import { distance, unitLabel } from '../../lib/units.svelte';

  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft!);
  const s = $derived(sectionsOf(draft));
  const list = $derived(s?.sections ?? []);
  const bed = $derived(frameOf(doc).bed);
  const table = $derived<Point | null>(bed && [bed.maxX - bed.minX, bed.maxY - bed.minY]);
  // While the job is worked out anew its last drawing still has the size.
  const box = $derived(drawingBox(server.canvasDraft?.preview));
  const size = $derived<Point | null>(box && [box.maxX - box.minX, box.maxY - box.minY]);
  const fit = $derived(size && table ? tableFit(size, table) : 'divide');
  const working = $derived(draft.error === 'preparing geometry');
  /** Why it could not be divided, or cannot be cut as it is divided. */
  const problem = $derived(working ? null : draft.error ?? (s && !s.started && s.active === s.done ? s.blocked : null));

  let busy = $state(false);
  const change = (value: SectionsChange): Promise<void> => withBusy((b) => (busy = b), () => api.changeSections(value));
  const locked = $derived(busy || !!s?.started);

  const divide = (turned: boolean) => withBusy((b) => (busy = b), async () => {
    if (turned) await api.changeSections({ kind: 'turn' });
    await api.changeSections({ kind: 'on' });
  });
  const newSheet = async () => { if (await askNewSheet()) await change({ kind: 'restart' }); };
  /** One boundary moved by its number. Where the machine cannot reach, it stops, and the screen says so. */
  function moveBoundary(index: number, by: number): void {
    const at = movedBoundaries(list, s!.longest, [index], by);
    if (Math.abs(at[index]! - list[index]!.to - by) > 1e-6) ui.say(t('A section can be {0} to {1} mm long on this machine.', distance(SHORTEST, 0), distance(s!.longest, 0)));
    if (!sameBoundaries(list, at)) void change({ kind: 'boundaries', at });
  }

  const settings = (value: Partial<{ max_length: number; overlap: number; edge: number; mark_size: number }>) => {
    if (s) void change({ kind: 'settings', max_length: s.max_length, overlap: s.overlap, edge: s.edge, mark_size: s.mark_size, ...value });
  };

  const picking = (boundary: number, mark: 0 | 1) => ui.crossPicking?.boundary === boundary && ui.crossPicking.mark === mark;
  const pick = (boundary: number, mark: 0 | 1) => (ui.crossPicking = picking(boundary, mark) ? null : { boundary, mark });

  /** The laser's engraving recipes, those of the job's material first. */
  const laser = $derived(draft.recipe?.laser ?? doc.mode ?? 'fiber');
  const recipes = $derived(doc.library.recipes.filter((r) => r.laser === laser && isEngraving(r))
    .sort((a, b) => Number(sameMaterial(b.name, draft.recipe?.name)) - Number(sameMaterial(a.name, draft.recipe?.name))));
  const may = $derived(available(doc.files.capabilities, laser));
  /** What can be set for the crosses, in the order it matters for a fine line. */
  const VALUES = $derived<[string, string][]>([
    ...(laser === 'fiber' && may.height ? [['CutHeight', 'Height'] as [string, string]] : []),
    [laser === 'fiber' ? 'CutPower' : 'CutDuty', 'Duty Cycle'],
    ...(may.peak ? [['CutPeakCurrent', 'Peak Current'] as [string, string]] : []),
    ['CutFreq', 'Frequency'],
    ['CutSpeed', 'Speed'],
    ...(may.gas ? [['CutAirPressure', 'Pressure'] as [string, string]] : []),
  ]);
  function type(key: string, label: string): void {
    osk.number(t(label), Number(s?.mark?.attributes[key] ?? 0), field(key).unit ?? '', (value) => {
      const wrong = refused(key, value);
      if (wrong) ui.say(wrong, true);
      else void change({ kind: 'values', values: { [key]: num(value) } });
    });
  }

  // A later section is shown to look at it; what is cut next is shown again afterwards.
  onDestroy(() => {
    ui.crossPicking = null;
    const now = server.doc?.draft?.sections;
    if (now && !now.started && now.active !== now.done) api.changeSections({ kind: 'show', section: now.done }).catch(() => undefined);
  });
</script>

<div class="feat-head">
  <h2 class="feat-title"><i class="ic ic-tool-sections"></i>{t("Large format")}</h2>
  <button class="btn btn-ghost" onclick={() => (ui.setupPanel = null)}>{t("Close")}</button>
</div>
<p class="feat-desc">{t("For work longer than the table: it is cut in sections, and you push the sheet on in between. Two engraved crosses show where the sheet lies.")}</p>
{#if size}
  <p class="sizes">
    <span>{t("Drawing")} <strong>{distance(size[0], 0)} × {distance(size[1], 0)}</strong> {unitLabel('mm')}</span>
    {#if table}<span>{t("Table")} <strong>{distance(table[0], 0)} × {distance(table[1], 0)}</strong> {unitLabel('mm')}</span>{/if}
  </p>
{/if}

{#if !s}
  {#if fit === 'fits'}
    <p class="note">{t("The drawing fits on the table. There is nothing to divide.")}</p>
  {:else if fit === 'turned'}
    <p class="note">{t("Turned by 90° the drawing fits on the table.")}</p>
    <button class="btn btn-primary lg block" disabled={busy || working} onclick={() => change({ kind: 'turn' })}><i class="ic ic-rotate"></i>{t("Turn 90°")}</button>
  {:else if fit === 'too-wide'}
    <p class="warn-box">{t("The drawing is larger than the table in both directions. Only its length can be divided: one side must be at most {0} mm.", table ? distance(table[0], 0) : '')}</p>
  {:else}
    {#if fit === 'turn-divide'}<p class="note">{t("The long side must lie along Y, front to back. The drawing is turned for that.")}</p>{/if}
    <button class="btn btn-primary lg block" disabled={busy || working} onclick={() => divide(fit === 'turn-divide')}>
      {fit === 'turn-divide' ? t("Turn and divide") : t("Divide into sections")}
    </button>
  {/if}
{:else}
  {#if problem}<p class="warn-box" role="alert">{serverText(problem)}</p>{/if}
  {#if s.started}
    <div class="way">
      <p><strong>{t("{0} of {1} sections are cut", s.done, list.length)}</strong><small>{t("The division stays as it is until you start a new sheet.")}</small></p>
      <button class="btn btn-primary block" onclick={() => (ui.tab = 'run')}>{t("Go to Run")}<i class="ic ic-arrow-right"></i></button>
      <button class="btn btn-ghost block" disabled={busy} onclick={newSheet}>{t("New sheet")}</button>
    </div>
  {/if}

  {#if list.length === 1}
    <p class="note">{draft.features.only_contours ? t("Only the selection is cut. It fits on the table and is not divided.") : t("The drawing fits on the table. There is nothing to divide.")}</p>
  {/if}
  {#if list.length > 1}
    <h3>{t("Sections")}</h3>
    <div class="section-list">
      {#each list as section, i}
        <button class="section" class:cut={i < s.done} aria-pressed={i === s.active} disabled={locked} title={t("Show this section with its leads")} onclick={() => change({ kind: 'show', section: i })}>
          <b>{i + 1}</b><span>{distance(section.to - section.from, 0)} {unitLabel('mm')}</span><small>{i < s.done ? t("Cut already") : section.cuts ? t("{0} contours", section.cuts) : i < list.length - 1 ? t("Crosses only") : t("Nothing to cut")}</small>
        </button>
      {/each}
    </div>

    <h3>{t("Boundaries")}</h3>
    <p class="hint-line">{t("Drag a line in the drawing up or down, or a whole section by its number. Here they are measured from the lower end.")}</p>
    {#each boundariesOf(list) as at, i}
      <Stepper label={t("Between {0} and {1}", i + 1, i + 2)} value={at} unit="mm" step={5} min={1} disabled={locked}
        apply={(v) => moveBoundary(i, v - at)} />
    {/each}
    {#if s.own_boundaries}<button class="btn btn-ghost block" disabled={locked} onclick={() => change({ kind: 'boundaries', at: null })}>{t("Place the boundaries automatically")}</button>{/if}

    <h3>{t("Crosses")}</h3>
    <p class="hint-line">{t("In the waste, both exactly on one line across the table. Tap Left or Right to put one elsewhere; the other one comes along.")}</p>
    {#each list.slice(0, -1) as section, i}
      <div class="cross-line">
        <span><strong>{t("Between {0} and {1}", i + 1, i + 2)}</strong><small class:warn={!section.marks}>{section.marks ? t("{0} mm apart", distance(section.marks[1][0] - section.marks[0][0], 0)) : t("No room in the waste")}</small></span>
        {#each [0, 1] as const as mark}
          <button class="btn btn-ghost" aria-pressed={picking(i, mark)} disabled={locked} onclick={() => pick(i, mark)}>{mark ? t("Right") : t("Left")}</button>
        {/each}
      </div>
    {/each}
    {#if list.slice(0, -1).some((section) => !section.marks)}<p class="hint-line warn">{t("Each cross needs a free strip of {0} mm beside the parts. When nesting, set the edge margin to that, or make the crosses smaller under More.", distance(crossRoom(s.mark_size)))}</p>{/if}
    {#if s.own_marks}<button class="btn btn-ghost block" disabled={locked} onclick={() => change({ kind: 'mark', at: null })}>{t("Place the crosses automatically")}</button>{/if}

    <h3>{t("Engraving the crosses")}</h3>
    {#if s.mark}
      <label class="recipe">{t("Recipe")}
        <select value={s.mark.id} disabled={busy} onchange={(e) => change({ kind: 'recipe', recipe: e.currentTarget.value })}>
          {#if !recipes.some((r) => r.id === s.mark!.id)}<option value={s.mark.id}>{t("From the cutting recipe")}</option>{/if}
          {#each recipes as r (r.id)}<option value={r.id}>{materialLabel(r.name)} · {r.attributes['CutSpeed'] ?? '?'} mm/s · {gasLabel(r.gas)}{andDetail(r, recipes, ['speed'])}</option>{/each}
        </select>
      </label>
      <div class="values">
        {#each VALUES as [key, label]}
          <button class="value" disabled={busy} onclick={() => type(key, label)}><span>{t(label)}</span><strong>{shown(key, s.mark.attributes[key] ?? '')}</strong></button>
        {/each}
      </div>
      <p class="hint-line">{t("Set here for the crosses of this job only; the recipe in the library stays as it is.")}</p>
    {:else}<p class="note">{t("Choose the material first.")}</p>{/if}
  {/if}

  <details>
    <summary>{t("More")}</summary>
    <Stepper label="Longest section" value={s.max_length} unit="mm" step={10} min={100} max={Math.floor(s.longest)} disabled={locked} apply={(v) => settings({ max_length: v })} />
    <Stepper label="Overlap at a boundary" value={s.overlap} unit="mm" step={0.5} min={0} max={10} disabled={locked} apply={(v) => settings({ overlap: v })} />
    <Stepper label="Free sheet around the drawing" value={s.edge} unit="mm" step={5} min={0} max={500} disabled={locked} apply={(v) => settings({ edge: v })} />
    <Stepper label="Size of the crosses" value={s.mark_size} unit="mm" step={1} min={2} max={40} disabled={locked} apply={(v) => settings({ mark_size: v })} />
    <button class="btn btn-ghost block" disabled={locked} onclick={() => change({ kind: 'turn' })}><i class="ic ic-rotate"></i>{t("Turn 90°")}</button>
  </details>
  {#if !s.started}<button class="btn btn-ghost block" disabled={busy} onclick={() => change({ kind: 'off' })}>{t("Do not divide")}</button>{/if}
{/if}

<style>
  .feat-title { display:flex; align-items:center; gap:10px; }
  .feat-title .ic { width:24px; height:24px; color:var(--accent-2); }
  h3 { margin:6px 0 0; font-size:var(--t-base); }
  .sizes { display:flex; flex-wrap:wrap; gap:4px 18px; margin:0; font-size:var(--t-sm); color:var(--ink-3); font-variant-numeric:tabular-nums; }
  .sizes strong { color:var(--ink); }
  .note, .hint-line { margin:0; color:var(--ink-2); font-size:var(--t-sm); line-height:1.45; }
  .hint-line { margin-top:-6px; color:var(--ink-3); }
  .warn-box { margin:0; padding:10px 12px; border-radius:10px; background:var(--warn-soft); color:var(--warn); font-size:var(--t-sm); }
  .way { display:grid; gap:8px; padding:12px; border:1px solid var(--accent); border-radius:12px; background:var(--panel-2); }
  .way p { margin:0; }
  .way small { display:block; margin-top:2px; color:var(--ink-3); font-size:var(--t-sm); }
  .section-list { display:grid; gap:6px; }
  .section { display:grid; grid-template-columns:32px 1fr auto; align-items:center; gap:10px; min-height:48px; padding:0 12px; border:1px solid var(--line); border-radius:10px; background:var(--panel-2); color:var(--ink); font:inherit; text-align:left; cursor:pointer; font-variant-numeric:tabular-nums; }
  .section b { display:grid; place-items:center; width:28px; height:28px; border-radius:50%; border:1px solid var(--accent); font-size:var(--t-sm); }
  .section small { color:var(--ink-3); font-size:var(--t-sm); }
  .section[aria-pressed="true"] { border-color:var(--accent); background:var(--accent-soft); }
  .section[aria-pressed="true"] b { background:var(--accent); color:var(--accent-ink); }
  .section.cut { opacity:.6; }
  .section:disabled { cursor:default; }
  .cross-line { display:grid; grid-template-columns:1fr auto auto; align-items:center; gap:6px; }
  .cross-line small { display:block; color:var(--ink-3); font-size:var(--t-sm); }
  .cross-line small.warn { color:var(--warn); }
  .cross-line .btn { min-height:44px; padding:0 12px; }
  .cross-line .btn[aria-pressed="true"] { border-color:var(--accent); background:var(--accent-soft); color:var(--accent-2); }
  .recipe { display:grid; gap:6px; font-size:var(--t-sm); color:var(--ink-2); }
  .recipe select { min-height:48px; width:100%; padding:0 10px; border:1px solid var(--line); border-radius:10px; background:var(--panel-2); color:var(--ink); font:inherit; }
  .values { display:grid; grid-template-columns:1fr 1fr; gap:6px; }
  .value { display:grid; gap:2px; min-height:56px; padding:6px 12px; border:1px solid var(--line); border-radius:10px; background:var(--panel-2); color:var(--ink); font:inherit; text-align:left; cursor:pointer; font-variant-numeric:tabular-nums; }
  .value span { color:var(--ink-3); font-size:var(--t-sm); }
  .value:disabled { opacity:.6; cursor:default; }
  details summary { font-weight:600; }
  details[open] { display:grid; gap:8px; }
</style>
