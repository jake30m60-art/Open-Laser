<script lang="ts">
  import { t } from '../i18n/index';

  // The tool bar above the parametric sketcher: arranged like that of the
  // simple one, each button starting the sketcher's own command.
  import CreateText from './CreateText.svelte';
  import UndoRedo from './UndoRedo.svelte';
  import { explain } from '../lib/format';
  import { notice } from '../lib/notice';
  import { importedSketch } from '../lib/sketch-import';
  import { offerRepair } from '../lib/sketch-repair';
  import { sketchSave } from '../lib/sketch-save.svelte';
  import { cad, type Shown } from '../sketch/cad-session.svelte';
  import { AUTO_ICON, CHANGE, DIMENSION, DRAW, GUIDE_ICON, INSERT_ICON, PATTERN, RELATE, REPAIR_ICON, REPORT, SHOW_ICON, TEXT_ICON, VALUES, type CadFamily, type CadTool } from '../sketch/cad-tools';
  import { hasCut } from '../sketch/dxf';
  import { emptySketch, type SketchText } from '../sketch/model';
  import { sketchStore as store } from '../sketch/store.svelte';
  import { ui } from '../stores/ui.svelte';

  const draw = DRAW(), change = CHANGE(), pattern = PATTERN(), relate = RELATE(), dimension = DIMENSION(), values = VALUES();
  const SHOWS: { key: Shown; label: string }[] = [
    { key: 'snap', label: t('Snap to points and lines') },
    { key: 'show_dimensions', label: t('Show dimensions') },
    { key: 'show_constraints', label: t('Show constraints') },
    { key: 'show_points', label: t('Show points') },
  ];

  /** The tool of each kind used last: its button starts that one again. */
  let last = $state<Record<string, string>>({});
  let open = $state<string | null>(null);
  let bar = $state<HTMLElement | null>(null);
  let file = $state<HTMLInputElement | null>(null);
  let texting = $state(false);
  let busy = $state(false);

  $effect(() => {
    if (!open) return;
    const away = (e: Event) => { if (!(e.target instanceof Element && e.target.closest('.kind.open'))) open = null; };
    // A tap on the drawing goes to its frame and is only seen as a lost focus.
    const left = () => (open = null);
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape') { open = null; e.stopImmediatePropagation(); } };
    document.addEventListener('pointerdown', away, true);
    window.addEventListener('blur', left);
    window.addEventListener('keydown', escape, true);
    return () => { document.removeEventListener('pointerdown', away, true); window.removeEventListener('blur', left); window.removeEventListener('keydown', escape, true); };
  });

  const current = (kind: CadFamily): CadTool => kind.tools.find((x) => x.command === cad.tool) ?? kind.tools.find((x) => x.command === last[kind.label]) ?? kind.tools[0]!;
  const named = (tool: CadTool): string => (tool.key ? `${tool.label} (${tool.key})` : tool.label);
  function begin(tool: CadTool, kind?: CadFamily): void {
    if (kind) last[kind.label] = tool.command;
    open = null;
    void cad.begin(tool.command);
  }
  /** Opens to the side with room for it. */
  function unfold(key: string): void { open = open === key ? null : key; }
  function side(node: HTMLElement): void {
    const right = bar?.getBoundingClientRect().right ?? innerWidth;
    if (node.getBoundingClientRect().right > right) node.classList.add('left');
  }

  async function insert(work: () => Promise<void>): Promise<void> {
    busy = true;
    try { await work(); } catch (error) { ui.say(explain(error), true); } finally { busy = false; cad.focus(); }
  }
  async function importDrawing(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement, chosen = input.files?.[0];
    if (!chosen) return;
    await insert(async () => {
      const { sketch, warnings } = await importedSketch(chosen);
      await cad.insert(sketch);
      if (warnings.length) ui.say(warnings.map(notice).join(' · '));
      void offerRepair(sketch);
    });
    input.value = '';
  }
  const placeText = (text: Omit<SketchText, 'id' | 'x' | 'y'>): void => void insert(() => cad.insert({ ...emptySketch(), texts: [{ ...text, id: 1, x: 0, y: 0 }] }));
</script>

{#snippet symbol(markup: string)}<svg viewBox="0 0 32 32" aria-hidden="true">{@html markup}</svg>{/snippet}
{#snippet single(tool: CadTool)}
  <button class="tool" class:on={cad.tool === tool.command || cad.windows.includes(tool.command)} title={named(tool)} aria-label={tool.label} onclick={() => begin(tool)}>{@render symbol(tool.icon)}</button>
{/snippet}
{#snippet own(icon: string, label: string, run: () => void, disabled = false)}
  <button class="tool" title={label} aria-label={label} {disabled} onclick={run}>{@render symbol(icon)}</button>
{/snippet}
{#snippet kinds(list: CadFamily[])}
  {#each list as kind (kind.label)}
    {@const tool = current(kind)}
    <div class="kind" class:open={open === kind.label} class:on={cad.tool === tool.command}>
      <button class="tool" title={named(tool)} aria-label={tool.label} onclick={() => begin(tool, kind)}>{@render symbol(tool.icon)}</button>
      {#if kind.tools.length > 1}
        <button class="more" title={t('Other ways: {0}', kind.label)} aria-label={t('Other ways: {0}', kind.label)} aria-haspopup="menu" aria-expanded={open === kind.label} onclick={() => unfold(kind.label)}><i class="ic ic-chev-down"></i></button>
        {#if open === kind.label}
          <div class="ct-ways" role="menu" use:side>
            {#each kind.tools as each (each.command)}<button role="menuitem" class:on={cad.tool === each.command} onclick={() => begin(each, kind)}>{@render symbol(each.icon)}<span>{each.label}</span>{#if each.key}<kbd>{each.key}</kbd>{/if}</button>{/each}
          </div>
        {/if}
      {:else}<span class="more"></span>{/if}
    </div>
  {/each}
{/snippet}

{#if texting}<CreateText onclose={() => { texting = false; cad.focus(); }} onplace={placeText} />{/if}
<div class="cad-tools" class:waiting={cad.phase !== 'ready'} inert={cad.phase !== 'ready'} role="toolbar" aria-label={t("Sketch tools")} bind:this={bar}>
  <UndoRedo canUndo={cad.phase === 'ready' && cad.canUndo} canRedo={cad.phase === 'ready' && cad.canRedo} onundo={() => cad.undo()} onredo={() => cad.redo()} />
  <div class="ct-box">
    <span class="ct-name">{t("Create")}</span>
    <div class="ct-keys">
      {@render kinds(draw)}
      {@render own(TEXT_ICON, t("Text with fonts"), () => (texting = true), busy)}
      {@render own(INSERT_ICON, t("Import DXF / SVG"), () => file?.click(), busy)}
      <input bind:this={file} type="file" accept=".dxf,.svg" hidden onchange={importDrawing} />
    </div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("Modify")}</span>
    <div class="ct-keys">
      {@render kinds(change)}
      {@render own(GUIDE_ICON, t("Selection as guide lines (X)"), () => void cad.begin('sketch.construction'))}
      <button class="tool" title={t("Delete (Del)")} aria-label={t("Delete")} onclick={() => void cad.key('Delete')}><i class="ic ic-trash"></i></button>
    </div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("Pattern")}</span>
    <div class="ct-keys">{#each pattern as tool (tool.command)}{@render single(tool)}{/each}</div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("Constraints")}</span>
    <div class="ct-keys">
      {@render single(dimension)}
      {@render own(AUTO_ICON, t("Dimension everything by itself"), () => void insert(() => cad.dimensionAll()), busy)}
      {#each relate as tool (tool.command)}{@render single(tool)}{/each}
    </div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("Check")}</span>
    <div class="ct-keys">
      <button class="tool named" title={t("Repair drawing")} disabled={busy || !hasCut(store.sketch)} onclick={() => (ui.repair = 'sketch')}>{@render symbol(REPAIR_ICON)}<span>{t("Repair")}</span></button>
      {@render single(REPORT())}
    </div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("Parameters")}</span>
    <div class="ct-keys">
      {#each values as tool (tool.command)}{@render single(tool)}{/each}
    </div>
  </div>
  <div class="ct-box">
    <span class="ct-name">{t("View")}</span>
    <div class="ct-keys">
      <button class="tool" title={t("Fit (F)")} aria-label={t("Fit")} onclick={() => void cad.fit()}><i class="ic ic-fit"></i></button>
      <div class="kind" class:open={open === 'shows'}>
        <button class="tool" title={t("What is shown")} aria-label={t("What is shown")} aria-haspopup="menu" aria-expanded={open === 'shows'} onclick={() => unfold('shows')}>{@render symbol(SHOW_ICON)}</button>
        {#if open === 'shows'}
          <div class="ct-ways" role="menu" use:side>
            {#each SHOWS as each (each.key)}<button role="menuitemcheckbox" aria-checked={cad.shows[each.key]} onclick={() => void cad.toggle(each.key)}><i class="ic ic-check" class:blank={!cad.shows[each.key]}></i><span>{each.label}</span></button>{/each}
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .cad-tools { flex: none; display: flex; flex-wrap: wrap; gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--line); background: var(--panel-2); --tool: 48px; --more: 20px; --row: 46px; }
  .ct-box { display: flex; flex-direction: column; gap: 4px; padding: 6px 8px 8px; border: 1px solid var(--line); border-radius: 10px; background: var(--panel); }
  .ct-name { font-size: var(--t-sm); line-height: 18px; font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--ink-3); padding-left: 4px; }
  .ct-keys { display: grid; grid-template-rows: repeat(2, var(--row)); grid-auto-flow: column; grid-auto-columns: max-content; gap: 3px; }
  .waiting .ct-keys { opacity: .35; }
  .tool, .more { height: var(--row); padding: 0; border: 1px solid transparent; border-radius: 9px; background: transparent; color: var(--ink-2); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; }
  .tool { width: var(--tool); }
  /* What puts a drawing right is looked for by name. */
  .named { grid-row: span 2; width: auto; height: auto; padding: 0 10px; flex-direction: column; gap: 6px; font-size: var(--t-sm); font-weight: 600; }
  .kind { position: relative; display: flex; border-radius: 9px; }
  .kind .more { width: var(--more); border-radius: 0 9px 9px 0; color: var(--ink-3); }
  span.more { cursor: default; }
  .more .ic { width: 13px; height: 13px; }
  .tool:hover:not(:disabled), button.more:hover, .kind.open .more { background: var(--panel-2); border-color: var(--line); }
  .tool.on, .kind.on .tool, .ct-ways button.on { background: var(--accent-soft); color: var(--ink); }
  .tool:disabled { opacity: .35; cursor: not-allowed; }
  svg { width: 32px; height: 32px; flex: none; fill: none; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  svg :global(.g) { stroke: currentColor; }
  svg :global(.n) { stroke: var(--sketch); stroke-width: 2.1; }
  svg :global(.d) { stroke: var(--ink-3); stroke-width: 1.2; stroke-dasharray: 2.4 2.6; }
  svg :global(.r) { stroke: var(--stop); stroke-width: 2.1; stroke-dasharray: 3 3; }
  svg :global(.c) { stroke: var(--sketch); stroke-width: 2.1; stroke-dasharray: 4.5 3.5; }
  svg :global(.x) { stroke: var(--sketch); stroke-width: 2.1; stroke-dasharray: 6.5 3 .01 3; }
  svg :global(.f) { fill: var(--sketch-soft); stroke: none; }
  svg :global(.e) { fill: currentColor; stroke: none; opacity: .13; }
  svg :global(.p) { fill: var(--sketch); stroke: var(--panel); stroke-width: 1.2; }
  .ct-ways { position: absolute; top: calc(100% + 4px); left: 0; z-index: 30; min-width: 280px; padding: 6px; display: flex; flex-direction: column; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; box-shadow: var(--shadow); }
  .ct-ways:global(.left) { left: auto; right: 0; }
  .ct-ways button { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 0 12px; border: 0; border-radius: 10px; background: transparent; color: var(--ink); text-align: left; cursor: pointer; }
  .ct-ways button:hover { background: var(--panel-2); }
  .ct-ways span { flex: 1; }
  .ct-ways kbd { padding: 1px 7px; border: 1px solid var(--line-2); border-radius: 6px; color: var(--ink-3); font-size: var(--t-sm); }
  .ct-ways .blank { visibility: hidden; }
  @media (max-width: 1500px) { .cad-tools { gap: 6px; padding: 6px; --tool: 42px; --more: 16px; --row: 42px; } .ct-box { padding: 4px 5px 5px; } svg { width: 29px; height: 29px; } }
</style>
