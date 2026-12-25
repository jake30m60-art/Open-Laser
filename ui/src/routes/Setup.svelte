<script lang="ts">
  import { t as tl } from '../i18n/index';
  import ManualCut from '../components/ManualCut.svelte';
  import { t } from '../i18n/index';

  import SheetStrip from '../components/SheetStrip.svelte';
  import SketchSwitch from '../components/SketchSwitch.svelte';
  import Canvas from './setup/Canvas.svelte';
  import JobPanel from './setup/JobPanel.svelte';
  import FeaturePanel from './setup/FeaturePanel.svelte';
  import LayerSheet from './setup/LayerSheet.svelte';
  import ClipboardPanel from './setup/ClipboardPanel.svelte';
  import NestPanel from './setup/NestPanel.svelte';
  import BendPanel from './setup/BendPanel.svelte';
  import SheetPanel from './setup/SheetPanel.svelte';
  import SectionsPanel from './setup/SectionsPanel.svelte';
  import StartPanel from './setup/StartPanel.svelte';
  import EngravePanel from './setup/EngravePanel.svelte';
  import CreateText from '../components/CreateText.svelte';
  import { featureEdits } from '../stores/feature-edits';
  import { server } from '../stores/server.svelte';
  import { ui } from '../stores/ui.svelte';
  import { keepPendingPicks } from '../lib/pending-picks.svelte';
  import { explain } from '../lib/format';
  import { pasteable, type CopiedShapes, type PasteSettings } from '../lib/copy-paste';
  import { twinsOf } from '../lib/same-contours';
  import { editableContours, fillAreas } from '../lib/viewer-geometry';
  import { LEADOUT, TOOLS, toolbarOn, toolbarState, toggled } from '../lib/features';
  import ToolBar, { type Tool } from './setup/ToolBar.svelte';
  import { onDestroy } from 'svelte';

  let { compact = false }: { compact?: boolean } = $props();
  onDestroy(() => { ui.arranging = false; });
  let canvasPanel = $state<HTMLElement | null>(null);
  let settingsPanel = $state<HTMLElement | null>(null);
  const picking = $derived(!!ui.picking || ui.nestPicking || !!ui.crossPicking);
  $effect(() => {
    if (compact && ui.setupPanel) settingsPanel?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  });
  $effect(() => {
    if (compact && picking) canvasPanel?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  });
  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);

  /** The tools beside the machining features. */
  const EXTRA = [
    { id: 'sheet', short: t("Sheet"), icon: 'ic-frame' },
    { id: 'engrave', short: t("Engrave"), icon: 'ic-tool-engrave' },
    { id: 'nest', short: t("Nest parts"), icon: 'ic-tool-nest' },
    { id: 'sections', short: t("Large format"), icon: 'ic-tool-sections' },
    { id: 'bend', short: t("Bend relief"), icon: 'ic-tool-bend' },
  ];
  let texting = $state(false);
  let manualCutOpen=$state(false);
  let selectedContours = $state<number[]>([]);
  /** Those of them taken one by one, rather than as whole parts. */
  let picked = $state<number[]>([]);
  /** The same contours on the other identical parts of the sheet. */
  const twins = $derived(twinsOf(server.canvasDraft?.placed ?? [], server.canvasDraft?.preview?.contours ?? [], selectedContours));
  let engravingAreas = $state<Array<{ contour: number; holes: number[] }>>([]);
  let engraveMode = $state<'area' | 'contour'>('area');

  let canvas = $state<{ paste: (count?: number) => Promise<void>; selectAll: () => void; clearSelection: () => void; selectWhole: () => void; focusContour: (source:number) => void; removeEngraving: (source:number) => void; selectPart: (first: number, count: number) => void }>();
  let clipboard = $state<CopiedShapes | null>(null);
  let pasting = $state(false);
  let pasteSettings = $state<PasteSettings>({ count: 1, gap: 10, direction: 'right' });

  async function scopeOutput(only: boolean): Promise<void> {
    const ids = [...selectedContours];
    if (only && !ids.length) return;
    try {
      await featureEdits.change(features => {
        features.only_contours = only ? ids : undefined;
        if (only && draft?.preview) {
          const boundaries = editableContours(draft.preview.contours,draft.preview.engraving_regions);
          const filled = new Set(draft.layers.filter(l=>l.mode==='mark' && features.layers?.find(f=>f.name===l.name)?.machining?.fill).map(l=>l.name));
          const regions = fillAreas(boundaries,ids).filter(r=>boundaries.some(c=>c.sources[0]===r.contour && filled.has(c.layer)));
          features.fill_regions = [...new Map([...(features.fill_regions ?? []),...regions].map(r=>[r.contour,r])).values()];
        }
      });
    } catch (error) { ui.say(explain(error),true); }
  }

  function runTool(id: string): void {
    keepPendingPicks();
    if (id === 'engrave') {
      const names = new Set(draft?.layers.map(l=>l.name) ?? []);
      let number=1; while(names.has('Gravur '+number)) number++;
      ui.engravingLayer='Gravur '+number; ui.engravingSession++; ui.engravingPreview=null;
      ui.setupPanel='engrave'; return;
    }
    ui.setupPanel = ui.setupPanel === id ? null : (id as typeof ui.setupPanel);
    if ((id === 'leads' || id === 'leadout') && ui.setupPanel === id) {
      const names = new Set((draft?.preview?.contours ?? []).filter(c => c.sources.some(s => selectedContours.includes(s))).map(c => c.layer));
      ui.machiningLayer = names.size === 1 ? [...names][0]! : null;
      for (const kind of ['lead_in', 'lead_out']) if (!ui.layerShown(kind)) ui.toggleLayer(kind);
    }
  }

  async function toggle(id: string): Promise<void> {
    if (!draft) return;
    if (id === 'common' && !draft.features.common && selectedContours.length < 2) {
      ui.say('Select at least two adjacent contours on the drawing.', true);
      return;
    }
    if (id === 'fly' && !draft.features.fly && selectedContours.length < 1) {
      ui.say('Select the contours to cut flying on the drawing, such as a grid of square holes.', true);
      return;
    }
    try {
      await featureEdits.change((features) => Object.assign(features, toggled(features, id, selectedContours, true)));
    } catch (error) {
      ui.say(explain(error), true);
    }
  }

  /** The machining bar's tools, laid out and ordered by the same ToolBar as the drawing bar. */
  const BAR_TOOLS = $derived(Object.fromEntries([
    ...TOOLS.map((t): [string, Tool] => [t.id, {
      label: t.short, when: 'always', icon: `ic-tool-${t.id}`, detail: () => (draft ? toolbarState(featureEdits.value(draft), t.id, draft.layers.map(l=>l.name)) : ''),
      on: () => ui.setupPanel === t.id, set: () => !!draft && toolbarOn(featureEdits.value(draft), t.id), disabled: () => !draft, run: () => runTool(t.id),
    }]),
    ['leadout', {
      label: LEADOUT.short, when: 'always', icon: 'ic-tool-leads', detail: () => (draft ? toolbarState(featureEdits.value(draft), 'leadout', draft.layers.map(l=>l.name)) : ''),
      on: () => ui.setupPanel === 'leadout', set: () => !!draft && toolbarOn(featureEdits.value(draft), 'leadout'), disabled: () => !draft, run: () => runTool('leadout'),
    }] as [string, Tool],
    ...EXTRA.map((t): [string, Tool] => [t.id, {
      label: t.short, when: 'always', icon: t.icon, on: () => ui.setupPanel === t.id, set: () => t.id === 'sections' && !!draft?.sections, disabled: () => !draft, run: () => runTool(t.id),
    }]),
  ]));

</script>

<section class="panel main canvas-panel" class:corner={!compact} bind:this={canvasPanel}>
  <ToolBar class="setup-head" variant="names" label="Machining tools" tools={BAR_TOOLS} order={ui.bar} save={(order) => ui.setBar(order)}
    bind:editing={ui.arranging} corner={!compact} />

  <SheetStrip />
  <Canvas {engraveMode} {twins} bind:engravingAreas bind:this={canvas} bind:selectedContours bind:picked bind:clipboard bind:pasting {pasteSettings} />
</section>

<aside class="panel side setup-side" class:spread={ui.setupPanel === null} class:compact bind:this={settingsPanel}>
  <div class="setup-settings" class:spread={ui.setupPanel === null}>
  {#if !draft}
    <SketchSwitch />
    <StartPanel ontext={() => (texting = true)} />
  {:else if ui.setupPanel === 'clipboard'}
    <ClipboardPanel
      {clipboard} bind:settings={pasteSettings} {pasting}
      disabled={draft.error === 'preparing geometry' || !pasteable(clipboard, draft) || !!ui.picking || ui.nestShown || ui.nestPicking}
      onpaste={() => { void canvas?.paste(pasteSettings.count); }} />
  {:else if ui.setupPanel === 'engrave'}
    {#key ui.engravingSession}<EngravePanel {selectedContours} regions={engravingAreas} bind:pickMode={engraveMode} onclear={() => canvas?.clearSelection()} onfocus={source => canvas?.focusContour(source)} onremove={source => canvas?.removeEngraving(source)} />{/key}
  {:else if ui.setupPanel === 'sheet'}
    <SheetPanel />
  {:else if ui.setupPanel === 'sections'}
    <SectionsPanel />
  {:else if ui.setupPanel === 'bend'}
    <BendPanel />
  {:else if ui.setupPanel === 'nest'}
    <NestPanel {selectedContours} onselectall={() => canvas?.selectAll()} />
  {:else if ui.setupPanel}
    <FeaturePanel id={ui.setupPanel === 'leadout' ? 'leads' : ui.setupPanel} exit={ui.setupPanel === 'leadout'} {selectedContours} {twins} {compact} onfocus={source => canvas?.focusContour(source)} ontoggle={() => toggle(ui.setupPanel === 'leadout' ? 'leads' : ui.setupPanel!)} />
  {:else}
    <JobPanel selected={selectedContours} {picked} {twins} onmanualcut={() => (manualCutOpen = true)} onselectpart={(first, count) => canvas?.selectPart(first, count)}
      ontool={runTool} onlimit={scopeOutput} onclear={() => canvas?.clearSelection()} onwhole={() => canvas?.selectWhole()} />
  {/if}
  </div>
</aside>
{#if manualCutOpen}<ManualCut onclose={()=>manualCutOpen=false} />{/if}
{#if texting}<CreateText onclose={() => (texting = false)} />{/if}
{#if ui.layerSheet && draft}{#key ui.layerSheet}<LayerSheet name={ui.layerSheet} onclose={() => (ui.layerSheet = null)} />{/key}{/if}



<style>
  .panel.setup-side { overflow:hidden; gap:0; }
  .setup-settings { display:flex; flex-direction:column; gap:12px; flex:1; min-height:0; overflow:hidden auto; padding-bottom:12px; overscroll-behavior:contain; }
  .setup-settings.spread { justify-content:space-between; }
  .compact .setup-settings { flex:none; overflow:visible; }
  /* The machining bar runs along the top and down the left; the drawing bar spans the foot. */
  .canvas-panel.corner {
    display: grid; grid-template-columns: auto minmax(0, 1fr); grid-template-rows: auto auto minmax(0, 1fr) auto;
    grid-template-areas: 'top top' 'side strip' 'side canvas' 'bottom bottom';
  }
  .canvas-panel.corner > :global(.sheet-strip) { grid-area: strip; }
  .canvas-panel.corner > :global(.canvas-wrap) { grid-area: canvas; }
  .canvas-panel.corner > :global(.drawing-toolbar) { grid-area: bottom; }
</style>
