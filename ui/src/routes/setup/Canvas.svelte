<script lang="ts">
  import { distance, quantity, unitLabel } from '../../lib/units.svelte';
  // The part on the bed, shape by shape: an outline with what it encloses
  // is one shape. A tap takes the contour whose line is nearest, a shift-tap
  // one more, a marquee takes every part it touches, or every contour once
  // one was tapped, and a tap on nothing clears. A drag moves the
  // selection; turning and sizing go through the tools. The change is drawn
  // locally and posted once, on release, so the drawing follows the finger
  // and the toolpath catches up. Copies are pasted beside what was copied, a gap
  // apart and further each time; undo and redo are the server's. While a panel asks for places, a tap
  // snaps to a contour and the feature takes the spot.
  import { untrack } from 'svelte';
  import { keepPendingPicks } from '../../lib/pending-picks.svelte';
  import Stage from '../../components/Stage.svelte';
  import ToolBar, { type Tool } from './ToolBar.svelte';
  import LayerAssign from './LayerAssign.svelte';
  import PickBar from './PickBar.svelte';
  import { bendSession } from '../../lib/bend-session.svelte';
  import { bendSettings } from '../../sketch/bend-settings.svelte';
  import RepairDrawing from '../../components/RepairDrawing.svelte';
  import { drawnAsSketch, repairInJob } from '../../lib/part-repair';
  import { toSketch } from '../../lib/sketch-workflow';
  import SelectionHud from './SelectionHud.svelte';
  import { Viewport } from '../../lib/viewport.svelte';
  import { api } from '../../api/client';
  import { featureEdits } from '../../stores/feature-edits';
  import { LatestPick, orderGroups, selectContour } from '../../lib/picking';
  import { copiesOf, hasCopies, samePlaces, twinsOf, type Twins } from '../../lib/same-contours';
  import { copiedLeadOverrides, setLeadOverrides } from '../../lib/lead-overrides';
  import { cutDetail } from '../../lib/cut-detail';
  import { selectionView } from '../../lib/selection-machining';
  import { draggedLead, leadHandlesOf, type LeadHandle } from '../../lib/lead-handles';
  import { t } from '../../i18n/index';
  import { arrowAlong } from '../../lib/direction';
  import { hatchStride, thinFill } from '../../lib/engraving';
  import { cellGrid, shadedPicture } from '../../lib/image-shading';
  import { defaultImage } from '../../lib/images';
  import { copiedMachining, pasteBatch, pasteable, type CopiedShapes, type PasteSettings } from '../../lib/copy-paste';
  import { server } from '../../stores/server.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { osk } from '../../lib/osk.svelte';
  import { frameOf } from '../../lib/frame';
  import { originCandidates, snapOrigin, type SnapKind } from '../../lib/origin-snap';
  import { sheetOnBed } from '../../lib/sheet';
  import SectionsDrawing from '../../components/SectionsDrawing.svelte';
  import SectionsHandles from '../../components/SectionsHandles.svelte';
  import { boundariesBeside, crossZone, draggedBoundaries, otherSections, sameBoundaries, sectionsBox, sectionsOf, withBoundaries } from '../../lib/sections';
  import { explain, plural } from '../../lib/format';
  import { withBusy } from '../../lib/busy';
  import { HistorySteps } from '../../lib/history-steps';
  import { apply, centre, mirror, mirrorVertical, rotation, scaling, svgMatrix, translate, type Point } from '../../lib/transform';
  import { channelBand, snapBridge, bridgeOpening } from '../../lib/bridge-preview';
  import { issueSources } from '../../lib/geometry-issues';
  import { remedy, without, type RemedyTool } from '../../lib/remedy';
  import { drawingNotes } from '../../lib/drawing-notes';
  import { boxOf, pathOf, type Box } from '../../lib/svg';
  import { layerColor } from '../../lib/drawing-layers';
  import {
    drawingPath, contourPath, editableContours, fillAreas, pickArea, groupPath, boundsOfShapes, drawnBounds, drawnContours, nearestShape, marqueeContours, marqueeGroups, pickLine, unionBounds, axisAlignedBounds, transformedBounds, BoundsIndex, inverseBounds,
  } from '../../lib/viewer-geometry';
  import type { Features, Fill, PartView, PreviewContour, RasterView, Spot, Transform } from '../../api';

  let { engraveMode = 'area', twins, engravingAreas = $bindable([]), selectedContours = $bindable([]), picked = $bindable([]), clipboard = $bindable(null), pasting = $bindable(false), pasteSettings }: {
    engraveMode?: 'area' | 'contour'; engravingAreas?: Array<{ contour: number; holes: number[] }>; clipboard?: CopiedShapes | null; pasting?: boolean; pasteSettings: PasteSettings;
    /** The chosen contours, as whole parts or one by one, and those taken one by one. */
    selectedContours?: number[]; picked?: number[];
    /** The same contours on the other identical parts. */
    twins: Twins;
  } = $props();

  const doc = $derived(server.doc!);
  const draft = $derived(doc.draft);
  const scene = $derived(server.canvasDraft);
  const updating = $derived(draft?.error === 'preparing geometry');
  const layers = $derived(draft?.layers ?? []);
  const engravingPreview = $derived(ui.setupPanel === 'engrave' && ui.engravingPreview?.revision === draft?.revision ? ui.engravingPreview : null);
  const displayFeatures = $derived(engravingPreview?.features ?? draft?.features);
  /** Marked layers draw dashed: traced on the surface, not cut through. */
  const marked = $derived(new Set((displayFeatures?.layers ?? layers).filter((l) => l.mode === 'mark').map((l) => l.name)));
  /** Each layer's colour; none draws in the screen's cut colour. */
  const colors = $derived(new Map(layers.map((l) => [l.name, layerColor(layers, l.name)])));
  /** Marked layers with a scan fill, by name: their line spacing. */
  /** Each marked layer's fill: a picture on it is shown as it engraves. */
  const fills = $derived(new Map((displayFeatures?.layers ?? []).flatMap((l) => (l.mode === 'mark' && l.machining?.fill ? [[l.name, l.machining.fill] as const] : []))));
  /** Shows a picture as its fill engraves it: each cell as dark as its
   *  power. Without a fill on its layer, the picture as it is. */
  function engraved(node: SVGImageElement, args: { raster: RasterView; fill: Fill | undefined }) {
    let current = 0;
    const show = ({ raster, fill }: { raster: RasterView; fill: Fill | undefined }) => {
      const url = api.partImageUrl(raster.part);
      const token = ++current;
      if (!fill) { node.setAttribute('href', url); return; }
      const grid = cellGrid(Math.hypot(...raster.across), Math.hypot(...raster.down), fill.spacing);
      shadedPicture(url, fill.image ?? defaultImage(), grid)
        .then((data) => { if (token === current) node.setAttribute('href', data); })
        .catch(() => { if (token === current) node.setAttribute('href', url); });
    };
    show(args);
    return { update: show, destroy: () => { current++; } };
  }
  const filled = $derived(new Map((displayFeatures?.layers ?? []).flatMap((l) => (l.mode === 'mark' && l.machining?.fill ? [[l.name, l.machining.fill.spacing] as const] : []))));
  /** How many fill lines to step over so drawn lines stay apart on screen, by layer. */
  const strides = $derived(new Map([...filled].map(([name, spacing]) => [name, hatchStride(spacing, view.shownMmPerPixel)])));
  const thinnest = $derived(Math.max(1, ...strides.values()));
  /** A contour's paths as drawn: a fill thinned to what the screen can show. */
  function shownPaths(contour: PreviewContour): PreviewContour['paths'] {
    if (contour.closed && filled.has(contour.layer) && preview?.engraving_regions?.some(r => r.sources[0] === contour.sources[0] && r.layer === contour.layer)) return [];
    const spacing = filled.get(contour.layer);
    if (contour.closed || spacing === undefined) return contour.paths;
    return thinFill(contour.paths, spacing, strides.get(contour.layer) ?? 1);
  }
  const preview = $derived(engravingPreview?.preview ?? (!updating && ui.picking?.revision === draft?.revision ? (ui.picking?.preview ?? scene?.preview ?? null) : scene?.preview ?? null));
  const geometryError = $derived(engravingPreview?.error ?? draft?.error);
  const invalidSources = $derived(issueSources(geometryError));
  /** Every contour that cannot be cut as drawn: named by the error, or found faulty on its own. */
  const invalidContours = $derived((preview?.contours ?? []).filter(c => c.problem || c.sources.some(s => invalidSources.has(s))));
  const invalidNumber = (contour: PreviewContour) => (contour.sources.find(s => invalidSources.has(s)) ?? contour.sources[0]!) + 1;
  /** The tool an error is about, where switching it off gets past the error. */
  const culprit = $derived(engravingPreview ? null : remedy(geometryError)?.tool ?? null);
  const TOOL_OFF: Record<RemedyTool, () => string> = {
    fly: () => t('Switch off flying cut'), common: () => t('Switch off common edges'), joints: () => t('Switch off micro joints'),
    cooling: () => t('Switch off cooling points'), kerf: () => t('Switch off kerf'), seam: () => t('Switch off overcut and gap'),
    leads: () => t('Switch off leads'), bridges: () => t('Remove all bridges'), start: () => t('Reset start points'),
  };
  function switchOff(tool: RemedyTool): void {
    if (draft) void api.setFeatures(without($state.snapshot(draft.features) as typeof draft.features, tool), draft.revision).catch((e) => ui.say(explain(e), true));
  }
  /** The job's parts that hold a faulty contour: what the repair tool can be offered for. */
  const faultyParts = $derived((draft?.parts ?? []).filter(part => invalidContours.some(c => c.sources.some(s => s >= part.first && s < part.first + part.contours))));
  let repairing = $state<PartView | null>(null);
  /** What was drawn as a sketch is put right there, and comes back from there. */
  async function repair(id: string): Promise<void> {
    const part = doc.library.parts.find((p) => p.id === id);
    if (!drawnAsSketch(part)) { repairing = part ?? null; return; }
    await toSketch(id);
    if (ui.tab === 'sketch') ui.repair = 'setup';
  }
  const partName = (id: string) => doc.library.parts.find(p => p.id === id)?.name ?? id;
  async function swapRepaired(old: string, repaired: string): Promise<void> {
    if (draft) await api.replaceDraftPart(old, repaired, draft.revision);
  }
  function focusError(contour: PreviewContour) {
    const bounds = boxOf(contour.paths.map(p => p.points));
    if (!bounds) return;
    if (ui.drawingLayerHidden(contour.layer)) ui.toggleDrawingLayer(contour.layer);
    if(ui.setupPanel !== 'engrave') { picks = [...contour.sources]; selected = [...new Set(picks.flatMap(s => {const g=groupOf.get(s);return g===undefined?[]:[g];}))]; }
    view.fit({minX:bounds.minX+zero[0]-2,maxX:bounds.maxX+zero[0]+2,minY:bounds.minY+zero[1]-2,maxY:bounds.maxY+zero[1]+2});
  }
  const groups = $derived(scene?.groups ?? []);
  const stockOutline = $derived(ui.nestPreview ? ui.nestStock?.outline ?? scene?.stock_outline ?? [] : ui.nestLive?.stock_outline ?? scene?.stock_outline ?? []);
  const stockCutouts = $derived(ui.nestPreview ? ui.nestStock?.cutouts ?? [] : ui.nestLive?.stock_cutouts ?? scene?.stock_cutouts ?? []);
  const frame = $derived(frameOf({ ...doc, draft: scene }));

  /** What the machine adds to a drawing coordinate: the canvas is in machine coordinates. */
  const zero = $derived(frame.zero);
  /** A rectangular sheet where it lies on the bed. */
  const sheetBed = $derived(ui.nestPreview || ui.nestLive ? null : sheetOnBed(scene, zero));
  const toDrawing = (p: Point): Point => [p[0] - zero[0], p[1] - zero[1]];

  const view = new Viewport();
  /** How a large job is divided: the drawing holds the paths of one section only. */
  const sections = $derived(ui.nestShown ? null : sectionsOf(draft));
  /** Boundaries dragged elsewhere, shown there until the job is worked out with them. */
  /** Boundaries under the finger, and until the server has worked them out. */
  let sectionDrag = $state<{ moved: number[]; at: number[]; revision: number; sent: boolean } | null>(null);
  const sectionsShown = $derived(sections && sectionDrag ? withBoundaries(sections, sectionDrag.at) : sections);
  /** The Large format tool is open on a divided job: the drawing is there to divide it, its parts stay put. */
  const dividing = $derived(ui.setupPanel === 'sections' && !!sections && sections.sections.length > 1);
  /** The sheet and the parts on it, in drawing coordinates: what Fit frames. */
  const content = $derived.by(() => {
    // While nesting, the old layout is not on the sheet shown.
    const parts = ui.nestPreview ? ui.nestPreview.bounds : ui.nestLive ? null : preview?.bounds;
    const every = sections && sectionsBox(sections.sections);
    const points = [...stockOutline, ...(parts ? [[parts.min.x, parts.min.y], [parts.max.x, parts.max.y]] : []),
      ...(every ? [[every.minX, every.minY], [every.maxX, every.maxY]] : [])];
    if (!points.length) return null;
    const xs = points.map((p) => p[0]!), ys = points.map((p) => p[1]!);
    return { minX: Math.min(...xs), maxX: Math.max(...xs), minY: Math.min(...ys), maxY: Math.max(...ys) };
  });
  // Fit frames the sheet and its parts; the bed is only the fallback with nothing drawn.
  const fit = () => {
    view.setLimit(frame.bed);
    const b = content;
    if (b) view.fit({ minX: b.minX + zero[0], maxX: b.maxX + zero[0], minY: b.minY + zero[1], maxY: b.maxY + zero[1] });
    else if (frame.bed) view.home();
  };
  // A cross is placed looking at its strip; afterwards the view is as it was.
  const strip = $derived(ui.crossPicking && sections ? crossZone(sections.sections, ui.crossPicking.boundary) : null);
  const stripKey = $derived(strip ? ui.crossPicking!.boundary : null);
  $effect(() => {
    if (stripKey === null) return;
    return untrack(() => {
      const back = view.note(), at = strip!;
      view.fit({ minX: at.minX + zero[0], maxX: at.maxX + zero[0], minY: at.minY + zero[1], maxY: at.maxY + zero[1] }, 0.05);
      return () => untrack(back);
    });
  });
  let fitted = '';
  // Refit on a new job, when nesting shows a sheet of another size, when a job
  // is divided, which may have turned it, and when a job that follows the head
  // goes there on connecting.
  const sheetKey = $derived(content && (ui.nestPreview || ui.nestLive)
    ? [content.minX, content.minY, content.maxX, content.maxY].map((v) => Math.round(v)).join(',') : '');
  $effect(() => {
    const key = `${draft?.generation ?? ''}/${draft?.job ?? ''}/${frame.bed ? 'bed' : ''}/${content ? 'parts' : ''}/${sheetKey}/${sections ? 'divided' : ''}/${draft?.placement?.mode === 'head' && frame.head ? 'head' : ''}`;
    if (key !== fitted) { fitted = key; untrack(fit); }
  });
  $effect(() => () => { keepPendingPicks(); ui.originPicking = false; ui.crossPicking = null; });

  // Shapes: the preview contours of each group, by the drawing contour they came from.
  const groupOf = $derived(new Map(groups.flatMap((members, g) => members.map((c) => [c, g] as const))));
  const shapes = $derived.by(() => {
    const by = new Map<number, PreviewContour[]>();
    const paths = preview?.contours ?? [];
    const existing = new Set([...paths, ...(preview?.engraving_regions ?? [])].flatMap(c=>c.sources));
    const absent = (preview?.source_contours ?? []).filter(c=>!existing.has(c.sources[0]!));
    for (const contour of editableContours([...paths,...absent], preview?.engraving_regions ?? [])) {
      // A path made from several shapes, as a fill's lines, a flying cut's
      // passes or a shared edge, belongs to none of them alone: drawn apart,
      // so a tap on it does not take the first of its shapes.
      if (contour.sources.length > 1 && !contour.closed) continue;
      const g = groupOf.get(contour.sources[0] ?? -1);
      if (g === undefined) continue;
      const contours = by.get(g);
      if (contours) contours.push(contour); else by.set(g, [contour]);
    }
    return by;
  });
  /** Computed fills and joined paths are drawn apart from editable boundaries. */
  const shared = $derived((preview?.contours ?? []).filter((c) => (c.sources.length > 1 && !c.closed) || (!c.closed && filled.has(c.layer) && (preview?.engraving_regions ?? []).some(r => r.sources.some(s => c.sources.includes(s))))));
  const contoursOf = (gs: number[]) => gs.flatMap((g) => groups[g] ?? []);
  const pointsOf = (g: number): Point[][] => (shapes.get(g) ?? []).flatMap((c) => c.paths.map((p) => p.points as Point[]));
  const groupBounds = $derived(boundsOfShapes(shapes));
  /** Sizes and places are the drawing's own: a lead or a run-up is no part of them. */
  const sizes = $derived(drawnBounds(drawnContours(preview), groupOf));
  const boxOfGroups = (gs: number[], m: Transform | null): Box | null => {
    const box = unionBounds(gs.map(g => sizes.get(g) ?? groupBounds.get(g)));
    return m ? axisAlignedBounds(box, m) ?? transformedBounds(gs.flatMap(pointsOf), m) : box;
  };

  // The selection, and the transform drawn on it before the server has it.
  let selected = $state<number[]>([]);
  /** Shapes taken one by one, as drawing contours: a tap again on a selected
   *  part takes the one under the finger, such as a hole inside a part, then
   *  taps and a box take more, such as every letter of some text. Parts
   *  still move as a whole. */
  let picks = $state<number[]>([]);
  /** Half a fingertip, in pixels: how far outside every shape a tap still takes a line. */
  const HALO = 20;
  const selectedSet = $derived(new Set(selected));
  /** The size shown under the drawing: the selection's, else all parts'. */
  const sizeShown = $derived.by(() => {
    const chosen = new Set(selectedContours);
    const contours = drawnContours(preview).filter((c) => !chosen.size || c.sources.some((s) => chosen.has(s)));
    const box = boxOf(contours.flatMap((c) => c.paths.filter((p) => p.kind !== 'travel').map((p) => p.points)));
    return box && { x: box.maxX - box.minX, y: box.maxY - box.minY, selection: chosen.size > 0 };
  });
  const pickSet = $derived(new Set(picks));
  /** Where a change to the chosen contours goes as well, marked while they are taken one by one. */
  const twinSet = $derived(new Set(ui.same && picks.length ? twins.contours : []));
  /** Contours whose selection sets some machining itself; drawn with a dashed outline. */
  const ownMachining = $derived(new Set((draft?.features.contour_machining ?? []).flatMap((m) => m.contours)));
  /** The outline shows only while a panel that sets machining per selection is open. */
  const ownShown = $derived(['leads', 'leadout', 'joints', 'cooling', 'kerf', 'start'].includes(ui.setupPanel ?? ''));
  /** While the server works out a change, the drawing shown still has the
   *  job's contours, unless the change was to these. */
  const settled = $derived(!updating || (ui.setupPanel !== 'engrave' && samePlaces(draft?.placed, scene?.placed)));
  $effect(() => { selectedContours = !settled ? [] : picks.length ? picks : contoursOf(selected); });
  $effect(() => { picked = settled ? picks : []; });
  // A change goes to every identical part again once other contours are chosen.
  let before = new Set<number>();
  $effect(() => {
    const now = picks.length ? picks : contoursOf(selected);
    untrack(() => {
      if (!now.some((c) => before.has(c))) ui.same = true;
      if (!now.length) ui.pickMore = false;
      before = new Set(now);
    });
  });
  $effect(() => {
    const next = fillAreas([...shapes.values()].flat(), selectedContours);
    if (JSON.stringify(next) !== JSON.stringify(engravingAreas)) engravingAreas = next;
  });
  const opened = $derived(`${draft?.generation ?? ''}/${draft?.job ?? ''}`);
  $effect(() => { void opened; untrack(() => { selected = []; picks = []; local = null; }); });
  let engravingSession = -1;
  let engravingJob = '';
  let inEngrave = false;
  $effect(() => {
    const open = ui.setupPanel === 'engrave';
    if (open && (!inEngrave || engravingJob !== opened || engravingSession !== ui.engravingSession)) untrack(() => {
      const existing = [...shapes.values()].flat().filter(c => c.layer === ui.engravingLayer && c.sources.length >= 1);
      const definitions = draft?.features.fill_regions ?? [];
      const owners = new Set(definitions.map(r => r.contour));
      const holes = new Set(fillAreas(existing, existing.map(c => c.sources[0]!)).flatMap(r => r.holes));
      picks = existing.filter(c => !filled.has(c.layer) || owners.has(c.sources[0]!) || !holes.has(c.sources[0]!)).flatMap(c => c.sources);
      selected = [...new Set(picks.flatMap(c => { const g = groupOf.get(c); return g === undefined ? [] : [g]; }))];
    });
    engravingSession = ui.engravingSession;
    engravingJob = opened;
    inEngrave = open;
  });
  let local = $state<{ groups: number[]; m: Transform } | null>(null);
  const movingSet = $derived(new Set(local?.groups ?? []));
  const movingAll = $derived(!!local && movingSet.size === groups.length);
  /** A drag moves its shapes on a layer of their own until the server has them. */
  let lifting = $state(false);
  $effect(() => { if (!local) lifting = false; });
  const boundsIndex = $derived(new BoundsIndex(groupBounds));
  let lastVisible: number[] = [];
  const visibleGroups = $derived.by(() => {
    // Overscan keeps marks and hit strokes visible at the boundary and avoids
    // repeatedly mounting shapes while the pointer moves by a few pixels.
    // The view as drawn: a zoom or pan redraws only when it settles.
    const shown = view.shown;
    const padding = view.shownMmPerPixel * 80;
    const camera = { minX: shown.x - zero[0] - padding, maxX: shown.x + shown.w - zero[0] + padding,
      minY: -shown.y - shown.h - zero[1] - padding, maxY: -shown.y - zero[1] + padding };
    const visible = movingAll && !lifting ? [] : boundsIndex.query(camera).filter(g => !movingSet.has(g));
    if (local && !lifting) {
      const original = inverseBounds(camera, local.m);
      visible.push(...(original ? boundsIndex.query(original).filter(g => movingSet.has(g)) : local.groups));
    }
    visible.sort((a, b) => a - b);
    if (visible.length === lastVisible.length && visible.every((g, i) => g === lastVisible[i])) return lastVisible;
    lastVisible = visible;
    return visible;
  });
  // Another part or job starts unselected; the selection survives every
  // other document update.

  let known = '';
  $effect.pre(() => {
    // Keep the release position until the replacement geometry is drawn,
    // then remove the local transform before updating the SVG.
    const now = JSON.stringify(scene?.placed ?? []);
    if (now !== known) { known = now; untrack(() => { local = null; }); }
  });
  const selectionBase = $derived(boxOfGroups(selected, null));
  const selection = $derived(local ? axisAlignedBounds(selectionBase, local.m) ?? transformedBounds(selected.flatMap(pointsOf), local.m) : selectionBase);
  const fail = (error: unknown) => ui.say(explain(error), true);
  /** Picking or nesting has the canvas: shapes stay put and taps go there. */
  /** The points the origin can snap to, while it is being picked. */
  const originSnaps = $derived.by(() => {
    if (!ui.originPicking) return [];
    const sources = preview?.source_contours?.length ? preview.source_contours : preview?.contours ?? [];
    return originCandidates(sources.filter((c) => !hidden(c.layer)), preview?.bounds ?? null);
  });
  const SNAP_NAMES: Record<SnapKind | 'free', string> = {
    corner: 'a corner', end: 'a line end', middle: 'an edge middle', centre: 'a circle or arc centre',
    shape: 'a shape centre', part: 'a point of the part outline', crossing: 'a crossing', free: 'the tapped point',
  };
  /** The bend panel takes the taps. */
  const bendOpen = $derived(ui.setupPanel === 'bend');
  const canvasTaken = $derived(!!ui.picking || ui.nestShown || ui.nestPicking || ui.originPicking || !!ui.crossPicking || bendOpen);
  /** Nothing on the canvas can be moved or edited. */
  const canvasBusy = $derived(updating || canvasTaken);
  /** The selection cannot be edited: there is none, or the canvas is busy. */
  const selectionLocked = $derived(canvasBusy || !selection);
  /** The selection box and its HUD are drawn. */
  const selectionShown = $derived(!!selection && !canvasTaken);
  /** One part of several shapes is selected whole, so a tap can take one of them. */
  const wholePart = $derived(!picks.length && selected.length === 1 && (groups[selected[0]!]?.length ?? 0) > 1);
  /** Moving, turning and sizing take whole parts, not one shape of a part. */
  const transformLocked = $derived(selectionLocked || picks.length > 0);

  // The clipboard snapshots the selection; one add request pastes a whole batch.
  let pending = $state<number[] | null>(null);
  export function removeEngraving(source: number): void {
    const joined=[...shapes.values()].flat().find(c=>c.closed && c.sources.includes(source))?.sources ?? [source];
    picks = picks.filter(c => !joined.includes(c));
    selected = [...new Set(picks.flatMap(c => { const g=groupOf.get(c); return g === undefined ? [] : [g]; }))];
  }
  export function focusContour(source: number): void {
    const contour=[...shapes.values()].flat().find(c=>c.sources.includes(source));
    if(contour) focusError(contour);
  }
  export function clearSelection(): void {
    selected = []; picks = []; local = null;
  }
  /** From single contours to the parts they belong to, to move or turn these. */
  export function selectWhole(): void {
    picks = []; ui.pickMore = false;
  }
  export function selectAll(): void {
    if (!updating && !pasting && !ui.picking) {
      if(ui.setupPanel === 'engrave') {picks=[...new Set([...shapes.values()].flat().filter(selectable).flatMap(c=>c.sources))];selected=[...new Set(picks.flatMap(c=>{const g=groupOf.get(c);return g===undefined?[]:[g];}))];}
      else {picks=[];selected=groups.map((_,g)=>g);}
    }
  }
  /** Selects every shape drawn from the part whose contours are `first`
   *  to `first + count` in the job's drawing. */
  export function selectPart(first: number, count: number): void {
    if (updating || pasting || ui.picking || !draft) return;
    const mine = (i: number) => { const source = draft.placed[i]?.source ?? -1; return source >= first && source < first + count; };
    selected = groups.flatMap((members, g) => (members.some(mine) ? [g] : []));
  }
  function copy(): void {
    if (pasting || selectionLocked || !draft || !selected.length || !selection) return;
    const indices = contoursOf(selected);
    const contours = indices.flatMap((i) => {
      const p = draft.placed[i];
      return p ? [{ source: p.source, transform: [...p.transform] as Transform }] : [];
    });
    const relative = new Map(indices.map((i, n) => [i, n]));
    const grouping = selected.map(g => (groups[g] ?? []).flatMap(i => relative.has(i) ? [relative.get(i)!] : []));
    clipboard = {
      parts: draft.parts.map((p) => p.id), contours, leads: copiedLeadOverrides(draft.features.leads, indices), grouping,
      machining: copiedMachining(draft.features.contour_machining, indices),
      width: selection.maxX - selection.minX, height: selection.maxY - selection.minY, offset: [0, 0],
    };
    ui.setupPanel = 'clipboard';
  }
  export async function paste(count = 1): Promise<void> {
    if (pasting || canvasBusy || !clipboard || !draft) return;
    if (!pasteable(clipboard, draft)) { ui.say('The copied shapes belong to another job. Copy shapes from this drawing before pasting.', true); return; }
    const copied = clipboard;
    const placed = draft.placed.length;
    await withBusy((b) => (pasting = b), async () => {
      const batch = pasteBatch(copied, { ...pasteSettings, count }, placed);
      const { contours, draft: saved } = await api.add(batch.contours, batch.lead_overrides, batch.grouping, batch.contour_machining);
      copied.offset = batch.offset;
      if (saved?.revision === server.doc?.draft?.revision) pending = contours;
      ui.say(t('Pasted {0}.', plural(count, 'copy', 'copies')));
    });
  }

  // The drawing bar's tools; ToolBar lays them out and orders them, as it does the machining bar.
  const hasGroup = () => selected.some(g => (groups[g]?.length ?? 0) > 1);
  const DRAW_TOOLS: Record<string, Tool> = {
    fit: { label: 'Fit', title: 'Frame the parts', when: 'idle', icon: 'ic-fit', disabled: () => false, run: () => fit() },
    layer: {
      label: 'Layer', title: 'Move the selection to a layer', when: 'selected', icon: 'ic-layers',
      disabled: () => selectionLocked, run: () => { assigning = picks.length ? [...picks] : contoursOf(selected); },
    },
    snap: {
      label: 'Snap', when: 'idle', text: () => (ui.snap ? 'On' : 'Off'), on: () => ui.snap,
      disabled: () => false, run: () => ui.toggleSnap(),
    },
    origin: {
      label: 'Origin', title: 'Tap a corner, a hole or any point of the drawing: the origin stands for it',
      when: 'always', icon: 'ic-pin', on: () => ui.originPicking, set: () => !!draft?.origin_point,
      detail: () => (draft?.origin_point ? 'In the drawing' : 'Corner'),
      disabled: () => !draft || canvasBusy, run: () => { ui.originPicking = !ui.originPicking;  },
    },
    grid: { label: 'Grid', when: 'idle', text: () => quantity(ui.grid, 'mm'), disabled: () => false, run: () => gridSize() },
    'mirror-x': {
      label: 'Mirror X', title: 'Mirror horizontally', when: 'selected', icon: 'ic-mirror',
      disabled: () => transformLocked, run: () => act('mirror'),
    },
    'mirror-y': {
      label: 'Mirror Y', title: 'Mirror vertically', when: 'selected', icon: 'ic-mirror vertical',
      disabled: () => transformLocked, run: () => act('vertical'),
    },
    turn: {
      label: '90°', title: 'Turn the selection a quarter turn', when: 'selected', icon: 'ic-rotate',
      disabled: () => transformLocked, run: () => act('turn'),
    },
    center: {
      label: 'Center', title: 'Center on the bed', when: 'selected', icon: 'ic-target',
      disabled: () => transformLocked || !frame.bed, run: () => centerOnBed(),
    },
    reset: {
      label: 'Reset', title: 'Put the selection back where the drawing has it', when: 'selected', icon: 'ic-reset',
      disabled: () => transformLocked, run: () => act('reset'),
    },
    group: {
      label: 'Group', title: 'Group the selected shapes', when: 'selected', absent: () => selected.length < 2,
      disabled: () => transformLocked || selected.length < 2, run: () => groupSelection(true),
    },
    ungroup: {
      label: 'Ungroup', title: 'Ungroup the selected shapes', when: 'selected', absent: () => !hasGroup(),
      disabled: () => selectionLocked || !hasGroup(), run: () => groupSelection(false),
    },
    copy: {
      label: 'Copy', title: 'Copy the selection', when: 'selected', icon: 'ic-copy', on: () => ui.setupPanel === 'clipboard',
      disabled: () => pasting || transformLocked, run: () => copy(),
    },
    paste: {
      label: 'Paste', title: 'Paste one copy', when: 'always', icon: 'ic-paste', absent: () => !clipboard,
      disabled: () => pasting || canvasBusy || !pasteable(clipboard, draft), run: () => { void paste(); },
    },
    delete: {
      label: 'Delete', title: 'Take the selection off the sheet', when: 'selected', icon: 'ic-trash',
      disabled: () => selectionLocked, run: () => remove(),
    },
    // With single contours chosen, the menu beside the drawing closes and widens the selection.
    deselect: {
      label: 'Deselect', title: 'Clear the selection', when: 'selected', icon: 'ic-x', absent: () => !!picks.length && !ui.setupPanel,
      disabled: () => !selectionShown, run: clearSelection,
    },
    undo: { label: 'Undo', title: 'Undo the last edit', when: 'always', icon: 'ic-undo', disabled: () => !draft?.past, run: () => history(true) },
    redo: { label: 'Redo', title: 'Do the edit undone again', when: 'always', icon: 'ic-redo', disabled: () => !draft?.future, run: () => history(false) },
  };
  function groupSelection(together: boolean): void {
    if (selectionLocked) return;
    api.group(contoursOf(selected), together).catch(fail);
  }
  function remove(): void {
    if (updating || !selected.length) return;
    if (draft && (picks.length ? picks : contoursOf(selected)).length === draft.placed.length) { void clearSheet(draft.revision); return; }
    api.remove(picks.length ? [...picks] : contoursOf(selected)).then(() => { selected = []; }).catch(fail);
  }
  /** Deleting everything starts over with an empty sheet. */
  async function clearSheet(revision: number): Promise<void> {
    const s = draft?.sections;
    const begun = s?.started && s.done < s.sections.length;
    const body = begun ? t('{0} of {1} sections of this sheet are cut. Where it got to is forgotten. Saved parts, jobs and sketches stay.', s.done, s.sections.length)
      : t('Nothing is open afterwards. Saved parts, jobs and sketches stay.');
    const sure = await ui.confirm({ title: t('Clear the sheet?'), body, confirm: t('Clear the sheet'), danger: begun });
    if (sure) await api.closeDraft(revision).catch(fail);
  }
  const steps = new HistorySteps(async (back, count) => {
    const left = Math.min(count, (back ? server.doc?.draft?.past : server.doc?.draft?.future) ?? 0);
    if (left) await (back ? api.undo(left) : api.redo(left));
  });
  const history = (back: boolean) => steps.press(back).catch(fail);
  let groupKeys: string[][] = [], placeKeys: string[] = [];
  function selectPending(): void {
    if (!pending) return;
    const added = new Set(pending);
    const taken = groups.flatMap((members, g) => members.some((i) => added.has(i)) ? [g] : []);
    if (taken.length) { selected = taken; pending = null; }
  }
  $effect(() => {
    void pending;
    const places = (scene?.placed ?? []).map((p) => `${p.source}:${p.copy}`);
    const keys = groups.map((members) => members.flatMap((i) => places[i] ?? []));
    untrack(() => {
      const chosen = new Set(selected.flatMap(g => groupKeys[g] ?? []));
      selected = keys.flatMap((members, g) => members.some(key => chosen.has(key)) ? [g] : []);
      groupKeys = keys;
      // Contours taken one by one stay the ones they are, whatever number
      // they have after shapes were added or taken off.
      if (picks.some((c) => places[c] !== placeKeys[c])) {
        const at = new Map(places.map((key, i) => [key, i]));
        picks = picks.flatMap((c) => at.get(placeKeys[c] ?? '') ?? []);
      }
      placeKeys = places;
      selectPending();
    });
  });
  $effect(() => {
    const inside = new Set(contoursOf(selected));
    if (picks.some((c) => !inside.has(c))) picks = picks.filter((c) => inside.has(c));
  });

  function commit(gs: number[], m: Transform | null, revision = draft?.revision): void {
    if (updating) return;
    local = m ? { groups: gs, m } : null;
    api.transform(contoursOf(gs), m, revision).catch((error: unknown) => { fail(error); local = null; });
  }
  function resize(axis: 0 | 1 | 'scale'): void {
    if (updating || !selection) return;
    const box = selection;
    const length = axis === 0 ? box.maxX - box.minX : box.maxY - box.minY;
    const chosen = [...selected], revision = draft?.revision;
    const label = axis === 'scale' ? t('Scale selection') : axis === 0 ? t('Selection width (height linked)') : t('Selection height (width linked)');
    const scaled = axis === 'scale';
    osk.number(label, scaled ? 100 : length, scaled ? '%' : 'mm', v => {
      const scale = scaled ? v / 100 : v / length;
      if (!(scale > 0 && Number.isFinite(scale))) { ui.say('Use a positive size.', true); return; }
      commit(chosen, scaling(scale, centre(box)), revision);
    });
  }
  function centerOnBed(): void {
    if (!selection || !frame.bed) return;
    const at = centre(selection), target = centre(frame.bed);
    commit(selected, translate(target[0] - zero[0] - at[0], target[1] - zero[1] - at[1]));
  }
  function gridSize(): void {
    osk.number('Grid spacing', ui.grid, 'mm', v => {
      if (v > 0 && v <= 1000) ui.setGrid(v);
      else ui.say(t('Grid spacing must be above 0 and at most {0}.', quantity(1000, 'mm')), true);
    });
  }

  function act(what: 'mirror' | 'vertical' | 'turn' | 'reset'): void {
    if (!selected.length || !selection) return;
    if (what === 'reset') { commit(selected, null); return; }
    const at = centre(selection);
    commit(selected, what === 'mirror' ? mirror(at) : what === 'vertical' ? mirrorVertical(at) : rotation(90, at));
  }
  function typed(axis: 0 | 1): void {
    if (updating || !selection) return;
    const current = (axis ? selection.minY : selection.minX) + zero[axis];
    const chosen = [...selected];
    const revision = draft?.revision;
    const label = axis ? t('Selection Y, machine') : t('Selection X, machine');
    osk.number(label, current, 'mm', (v) => commit(chosen, translate(axis ? 0 : v - current, axis ? v - current : 0), revision));
  }
  function turnBy(): void {
    if (updating || !selection) return;
    const at = centre(selection);
    const chosen = [...selected];
    const revision = draft?.revision;
    osk.number('Rotate by', 0, '°', (v) => { if (v) commit(chosen, rotation(v, at), revision); });
  }

  // Gestures: a shape moves; turns and sizes change only through the tools
  // and typed values, never by a drag. While picking, the shapes stay put and taps go to the feature.
  const grab = (target: Element, at: Point): string | null => {
    if (canvasBusy) return null;

    const section = target.closest<SVGGElement>('[data-section-drag]')?.dataset['sectionDrag'];
    if (section !== undefined) return section;
    if (dividing) return null;
    const lead = target.closest<SVGGElement>('[data-lead]')?.dataset['lead'];
    if (lead !== undefined) return `lead:${lead}`;
    // Taking shapes one by one, a drag draws a box that takes more.
    if (picks.length || ui.setupPanel === 'engrave') return null;
    // Anywhere inside the selection's box moves it.
    if (target.closest('[data-selection]') && selected.length) return `move:${selected[0]}`;
    // A line within half a fingertip moves its part, found as a tap finds
    // it rather than by stroked hit areas the browser tests on every move.
    const near = nearestShape(shapes, boundsIndex, toDrawing(at), HALO * view.mmPerPixel, (c) => selectable(c));
    return near ? `move:${near.group}` : null;
  };
  let anchor: { revision: number; groups: number[]; box: Box } | null = null;
  let guides = $state<Array<[number, number, number, number]>>([]);
  let dragging = $state(false);

  function ondrag(kind: string, at: Point, towards: Point): void {
    if (updating) return;
    const from = toDrawing(at);
    const to = toDrawing(towards);
    const [held, index] = [kind.split(':')[0], Number(kind.split(':')[1])];
    if (held === 'boundary' || held === 'section') {
      if (!sections || !draft) return;
      const moved = held === 'boundary' ? [index] : boundariesBeside(sections.sections, index);
      // The drag before may still be worked out: this one starts from where that one left them.
      const revision = sectionDrag && !sectionDrag.sent ? sectionDrag.revision : draft.revision;
      sectionDrag = { moved, at: draggedBoundaries(sections.sections, sections.longest, moved, to[1] - from[1]), revision, sent: false };
      return;
    }
    if (kind.startsWith('lead:')) {
      if (leadDrag) { leadDrag.point = to; return; }
      const handle = leadHandles[Number(kind.slice(5))];
      if (handle && draft) {
        leadDrag = { handle, targets: leadTargets(handle), point: to, revision: draft.revision };
      }
      return;
    }
    if (!anchor) {
      // A drag on a shape outside the selection takes that shape alone.
      if (kind.startsWith('move:')) { const g = Number(kind.slice(5)); if (!selected.includes(g)) selected = [g]; }
      const box = boxOfGroups(selected, null);
      if (!box) return;
      if (!draft) return;
      anchor = { revision: draft.revision, groups: [...selected], box };
      dragging = true;
      lifting = true;
    }
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    guides = [];
    const { box } = anchor;
    if (ui.snap) {
      dx = Math.round((box.minX + zero[0] + dx) / ui.grid) * ui.grid - box.minX - zero[0];
      dy = Math.round((box.minY + zero[1] + dy) / ui.grid) * ui.grid - box.minY - zero[1];
    }
    const bed = frame.bed;
    if (bed && ui.snap) {
      // Edges snap to the bed's within a fingertip; the box is in drawing
      // coordinates and the bed in the machine's.
      const tolerance = 8 * view.mmPerPixel;
      const edges: Array<[number, number, boolean]> = [
        [box.minX + zero[0] + dx, bed.minX, true], [box.maxX + zero[0] + dx, bed.maxX, true],
        [box.minY + zero[1] + dy, bed.minY, false], [box.maxY + zero[1] + dy, bed.maxY, false],
      ];
      for (const [value, target, vertical] of edges) {
        if (Math.abs(value - target) < tolerance) {
          if (vertical) dx += target - value; else dy += target - value;
          guides.push(vertical ? [target, bed.minY, target, bed.maxY] : [bed.minX, target, bed.maxX, target]);
        }
      }
    }
    local = { groups: anchor.groups, m: translate(dx, dy) };
  }

  function ondragend(_kind: string, cancelled: boolean): void {
    if (sectionDrag && !sectionDrag.sent) {
      const { at, revision } = sectionDrag;
      if (cancelled || !sections || sameBoundaries(sections.sections, at)) { sectionDrag = null; return; }
      sectionDrag.sent = true;
      const mine = sectionDrag;
      api.changeSections({ kind: 'boundaries', at }, revision).catch(fail).finally(() => { if (sectionDrag === mine) sectionDrag = null; });
      return;
    }
    if (leadDrag) {
      const { handle, targets, point, revision } = leadDrag;
      leadDrag = null;
      if (cancelled || !draft || draft.revision !== revision) return;
      const f = structuredClone($state.snapshot(draft.features));
      if (!f.leads) return;
      setLeadOverrides(f.leads, targets, handle.which, draggedLead(handle, point));
      api.setFeatures(f, revision).catch(fail);
      return;
    }
    const done = local;
    const revision = anchor?.revision;
    anchor = null;
    guides = [];
    dragging = false;
    if (cancelled || updating || !draft || revision !== draft.revision) { local = null; return; }
    if (done) commit(done.groups, done.m, revision);
  }

  const selectable = (c:PreviewContour) => !hidden(c.layer) && (ui.setupPanel !== 'engrave' || !marked.has(c.layer) || c.layer === ui.engravingLayer);

  /** A line drawn in a part becomes a bend line, or two taps on opposite
   *  edges lay one. */
  function bendAt(at: Point): void {
    const job = draft;
    if (!job || bendSession.busy) return;
    api.pick(at, 12 * view.mmPerPixel, false, job.revision).then(async ({ pick }) => {
      if (ui.setupPanel !== 'bend') return;
      if (!pick) { ui.say(t('Tap a bend line drawn in the part, or the part edge where the bend line starts.'), true); return; }
      const message = await bendSession.tap(job, pick, 0.1);
      if (message) ui.say(t(message), true);
    }).catch(fail);
  }
  /** The slots the bend lines would cut, on every copy of the part, and
   *  the drawn bend lines they replace, which are not cut. */
  const bendPreview = $derived(bendOpen ? bendSession.preview(bendSettings.value) : null);
  const bendCopies = $derived.by(() => {
    const part = bendOpen && draft?.parts.find((p) => p.id === bendSession.part);
    if (!part || !draft) return [];
    const seen = new Map<number, Transform>();
    for (const p of draft.placed) if (p.source >= part.first && p.source < part.first + part.contours && !seen.has(p.copy)) seen.set(p.copy, p.transform);
    return [...seen.values()];
  });
  const bendHidden = $derived.by(() => {
    const sources = new Set(bendOpen ? bendSession.lines.flatMap((l) => (l.source === null ? [] : [l.source])) : []);
    return new Set(sources.size ? (draft?.placed ?? []).flatMap((p, i) => (sources.has(p.source) ? [i] : [])) : []);
  });

  function ontap(where: Point, target: Element, additive: boolean): void {
    if (updating) return;
    const at = toDrawing(where);
    const [held, index] = (target.closest<SVGGElement>('[data-section-drag]')?.dataset['sectionDrag'] ?? '').split(':');
    if (held) {
      if (held === 'section' && Number(index) !== sections?.active) api.changeSections({ kind: 'show', section: Number(index) }).catch(fail);
      return;
    }
    if (ui.nestPicking && draft) {
      const revision = draft.revision;
      api.pick(at, 10 * view.mmPerPixel, false, revision).then(async ({ pick }) => {
        if (!ui.nestPicking || !pick || server.doc?.draft?.revision !== revision) return;
        await api.setStock({ kind: 'outline', contour: pick.owner }, revision);
        ui.nestPicking = false; selected = []; ui.say('Outline set as the sheet · excluded from cutting');
      }).catch(fail);
      return;
    }
    if (ui.nestShown) return;
    if (ui.crossPicking) {
      // Refused too far from the boundary: the next tap tries again.
      const { boundary, mark } = ui.crossPicking;
      api.changeSections({ kind: 'mark', at: { boundary, mark, to: [at[0], at[1]] } }).then(() => { ui.crossPicking = null; }).catch(fail);
      return;
    }
    if (ui.originPicking && draft) {
      const snap = snapOrigin(at, originSnaps, 12 * view.mmPerPixel);
      ui.originPicking = false;
      api.setOriginPoint(snap?.at ?? at)
        .then(() => ui.say(t('Origin set at {0}: set it on the machine at the same point', t(SNAP_NAMES[snap?.kind ?? 'free']))))
        .catch(fail);
      return;
    }
    if (ui.picking) { pickAt(at); return; }
    if (bendOpen && draft) { bendAt(at); return; }
    if (dividing) return;
    // Each line has a halo: inside a shape it grows until it meets the next
    // line's, so the nearest line always wins and the middle of a hole takes
    // the hole; outside every shape it is a fingertip wide. A tap again on a
    // selected part takes the one shape under the finger; while shapes are
    // taken one by one, a tap adds or drops a shape, of any part.
    const hit = ui.setupPanel === 'engrave' && engraveMode === 'area'
      ? pickArea(shapes, at, c => selectable(c))
      : pickLine(shapes, boundsIndex, at, HALO * view.mmPerPixel, c => selectable(c));
    const adding = ui.setupPanel === 'engrave' || additive || ui.pickMore;
    if (!hit) { if (!adding) { selected = []; picks = []; } return; }
    picks = selectContour(picks, hit.contour.sources, adding);
    selected = [...new Set(picks.flatMap(c => { const g = groupOf.get(c); return g === undefined ? [] : [g]; }))];
  }

  function onmarquee(swept: Box, additive: boolean): void {
    if (canvasBusy || dividing) return;
    const box = { minX: swept.minX - zero[0], maxX: swept.maxX - zero[0], minY: swept.minY - zero[1], maxY: swept.maxY - zero[1] };
    if (picks.length || ui.setupPanel === 'engrave') {
      // Shapes one by one: the box takes every shape whose line it touches, of any part.
      const taken = marqueeContours(shapes, boundsIndex, box, (c) => selectable(c));
      if (!taken.length) return;
      picks = [...new Set([...(additive || ui.pickMore ? picks : []), ...taken.map((t) => t.source)])];
      selected = [...new Set(picks.flatMap(c => { const g = groupOf.get(c); return g === undefined ? [] : [g]; }))];
      return;
    }
    const inside = marqueeGroups(shapes, boundsIndex, box);
    selected = additive ? [...new Set([...selected, ...inside])] : inside;
  }

  // Escape clears, ⌘A takes everything, the arrows nudge by a millimetre;
  // ⌘C, ⌘V, ⌫, ⌘Z and ⇧⌘Z do what they do everywhere.
  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement | null)?.closest('input, textarea, [contenteditable]');
      if (typing || canvasTaken || ui.modal || osk.open) return;
      if (e.key === 'Escape') { clearSelection(); return; }
      const meta = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();
      if (meta && key === 'z') { e.preventDefault(); history(!e.shiftKey); return; }
      if (meta && key === 'y') { e.preventDefault(); history(false); return; }
      if (updating) return;
      if (meta && key === 'a') { e.preventDefault(); selectAll(); return; }
      if (meta && key === 'g') { e.preventDefault(); groupSelection(!e.shiftKey); return; }
      if (meta && key === 'c') { e.preventDefault(); copy(); return; }
      if (meta && key === 'v') { e.preventDefault(); paste(); return; }
      if ((e.key === 'Delete' || e.key === 'Backspace') && selected.length) { e.preventDefault(); remove(); return; }
      const step: Record<string, Point> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
      const d = step[e.key];
      if (d && selected.length) { e.preventDefault(); const k = e.shiftKey ? 10 : 1; commit(selected, translate(d[0] * k, d[1] * k)); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // Picking: a tap snaps to a contour and the feature takes the spot.
  const spotsOf = (placement: object): Spot[] => ('manual' in placement ? (placement as { manual: Spot[] }).manual : []);
  const candidates = $derived(orderGroups(preview?.contours ?? [], ui.hiddenDrawingLayers));
  /** The sheet holds a part more than once, so a place can go to each. */
  const copied = $derived(!!draft && hasCopies(draft.placed, draft.parts));
  const pickedCount = $derived(candidates.filter((group) => group.some((source) => ui.picking?.order.includes(source))).length);
  const latestPick = new LatestPick();

  let pickBusy = $state(false);
  async function pickAt(at: Point): Promise<void> {
    let picking = ui.picking;
    if (updating || !picking || !draft || pickBusy || picking.previewPending) return;
    if (featureEdits.busy) { ui.say('Wait for the feature edit to finish.'); return; }
    if (picking.revision !== draft.revision) {
      ui.say('The drawing changed. Start the picking session again.', true); ui.picking = null; return;
    }
    const ticket = latestPick.begin(draft.revision);
    pickBusy = true;
    try {
      const { pick } = await api.pick(at, 10 * view.mmPerPixel, picking.feature === 'bridges', ticket.revision, picking.features);
      if (!latestPick.accepts(ticket, server.doc?.draft?.revision) || ui.picking !== picking) return;
      if (!pick) { ui.say('No contour there.'); return; }
      const f = structuredClone($state.snapshot(picking.features)) as Features;
      // The same place on every copy of the part, unless it is for this one alone.
      const { placed, parts } = draft;
      const copies = ui.same ? copiesOf(placed, parts, pick.spot.contour) : [];
      const spots = [pick.spot, ...copies.map((contour) => ({ ...pick.spot, contour }))];
      const others = (list: Spot[]) => list.filter((s) => !spots.some((spot) => spot.contour === s.contour));
      switch (picking.feature) {
        case 'joints': if (f.joints) f.joints.placement = { manual: [...spotsOf(f.joints.placement), ...spots] }; break;
        case 'cooling': if (f.cooling) f.cooling.placement = { manual: [...spotsOf(f.cooling.placement), ...spots] }; break;
        case 'start': f.start.spots = [...others(f.start.spots), ...spots]; break;
        case 'bridges': {
          const end = { contour: pick.spot.contour, point: { x: pick.point[0], y: pick.point[1] } };
          if (!picking.first) { ui.picking = { ...picking, first: end, firstOwner: pick.owner }; return; }
          f.bridges?.connections.push({ first: picking.first, second: end });
          ui.picking = { ...picking, first: null };
          break;
        }
        case 'order': {
          if (picking.order.includes(pick.spot.contour)) return;
          const group = candidates.find((group) => group.includes(pick.spot.contour));
          if (!group) return;
          const order = [...new Set([...picking.order, ...group])];
          ui.picking = { ...picking, order };
          const all = [...new Set(preview?.contours.flatMap((c) => c.sources) ?? [])];
          f.order.strategy = { manual: [...order, ...all.filter((source) => !order.includes(source))] };
          break;
        }
      }
      const point = placed[pick.owner] ? apply(placed[pick.owner]!.transform, pick.point) : pick.point;
      const spread = ['joints', 'cooling', 'start'].includes(picking.feature)
        ? copies.flatMap((c) => (placed[c]!.source === placed[pick.owner]?.source ? [apply(placed[c]!.transform, pick.point)] : [])) : [];
      const staged = { ...(ui.picking ?? picking), features: f, marks: [...picking.marks, point, ...spread], preview: undefined, error: null, previewPending: true, bridgeReview: picking.feature === 'bridges' };
      ui.picking = staged;
      const reply = await api.previewFeatures(f, ticket.revision);
      if (ui.picking !== staged || server.doc?.draft?.revision !== ticket.revision) return;
      if (picking.feature === 'bridges') {
        if (reply.error) { ui.picking={...picking,error:reply.error,previewPending:false}; ui.say(reply.error,true); return; }
        await api.setFeatures(f,ticket.revision);
        const current=server.doc?.draft;
        if(ui.picking===staged && current)ui.picking={feature:'bridges',features:structuredClone(current.features),revision:current.revision,first:null,order:[],marks:[],previewPending:false,error:null};
      } else ui.picking = { ...staged, preview: reply.preview, error: reply.error, previewPending: false };
    } catch (error) {
      if(ui.picking?.previewPending)ui.picking={...picking,previewPending:false,error:explain(error)};
      ui.say(explain(error), true);
    } finally { pickBusy = false; }
  }
  async function finishPicks(): Promise<void> {
    const picking = ui.picking;
    if (updating || !picking || pickBusy || picking.previewPending) return;
    if (picking.feature === 'bridges' && (!picking.bridgeReview || !picking.preview || picking.first || picking.error)) return;
    if (picking.error && picking.error !== draft?.error) { ui.say(explain(picking.error), true); return; }
    if (picking.first) { ui.say('Complete or cancel the pending bridge end first.', true); return; }
    await withBusy((b) => (pickBusy = b), async () => {
      await api.setFeatures(picking.features, picking.revision);
      if (ui.picking === picking) ui.picking = null;
    });
  }

  $effect(() => {
    const picking=ui.picking;
    if(picking?.feature === 'bridges' && draft && !updating && !pickBusy && !picking.previewPending && picking.revision!==draft.revision)
      ui.picking={feature:'bridges',features:structuredClone(draft.features),revision:draft.revision,first:null,order:[],marks:[]};
  });
  let bridgeCursor = $state<Point | null>(null);
  let bridgeSnapped = $state(false);
  const bridgeContours = $derived((preview?.contours ?? []).filter(c=>!hidden(c.layer)));
  function bridgeHover(point: Point | null) {
    if(ui.picking?.feature !== 'bridges' || !ui.picking.first || !point){bridgeCursor=null;bridgeSnapped=false;return;}
    const at=toDrawing(point), snapped=snapBridge(bridgeContours,at,12*view.mmPerPixel);
    bridgeCursor=snapped?.point ?? at;bridgeSnapped=!!snapped;
  }
  const firstOpening = $derived.by(() => firstEnd ? bridgeOpening(bridgeContours,firstEnd,ui.picking?.features.bridges?.width ?? 0) : '');
  const bridgeBand = $derived.by(() => firstEnd && bridgeCursor && ui.picking?.feature === 'bridges' ? channelBand(firstEnd,bridgeCursor,ui.picking.features.bridges?.width ?? 0) : '');
  /** The first end of a bridge being placed, where its contour now lies. */
  const firstEnd = $derived.by((): Point | null => {
    const first = ui.picking?.first;
    const picking = ui.picking;
    if (!first || !draft || picking?.revision !== draft.revision || picking.firstOwner === undefined) return null;
    const m = draft.placed[picking.firstOwner]?.transform;
    const p: Point = [first.point.x, first.point.y];
    return m ? apply(m, p) : null;
  });

  /** Each drawing contour's place in the cut: as tapped while an order is
   *  picked, else as the prepared preview runs, whatever the strategy. */
  const ranks = $derived.by(() => {
    if (!updating && ui.picking?.feature === 'order') return new Map(ui.picking.order.map((contour, i) => [contour, i + 1]));
    const out = new Map<number, number>();
    for (const contour of preview?.contours ?? []) {
      const source = contour.sources.length === 1 ? contour.sources[0]! : null;
      if (source !== null && !out.has(source)) out.set(source, out.size + 1);
    }
    return out;
  });
  /** The numbers show while the order is open or picked, and once one is picked by hand. */
  const ranksShown = $derived(ui.setupPanel === 'order' || ui.picking?.feature === 'order'
    || typeof scene?.features.order.strategy === 'object');

  const leadHandles = $derived.by((): LeadHandle[] => {
    if (updating || featureEdits.busy || ui.setupPanel !== 'leads' || ui.picking || local) return [];
    return draft ? leadHandlesOf(preview?.contours ?? [], new Set(picks.length ? picks : contoursOf(selected)), draft.features) : [];
  });
  /** The leads a dragged one stands for: the same one on the identical
   *  parts, or only on those of them that are chosen. */
  function leadTargets(handle: LeadHandle): Spot[] {
    const contours = preview?.contours ?? [], own = handle.target.contour;
    const chosen = new Set(selectedContours);
    const same = new Set([own, ...twinsOf(draft?.placed ?? [], contours, [own]).contours.filter((c) => ui.same || chosen.has(c))]);
    return contours.flatMap((c) => (c.lead_target && same.has(c.lead_target.contour) ? [c.lead_target] : []));
  }
  let leadDrag = $state<{ handle: LeadHandle; targets: Spot[]; point: Point; revision: number } | null>(null);

  /** Shapes on their way to a layer, while their layer is chosen. */
  let assigning = $state<number[] | null>(null);
  const hidden = (layer: string) => ui.drawingLayerHidden(layer);
  const hiddenKey = $derived([...ui.hiddenDrawingLayers].join('\n'));

  /** A mark size in millimetres that keeps its screen size. */
  /** The stretch each contour cuts twice: on the first pass it would not show. */
  const overcuts = $derived.by((): Map<PreviewContour, string> => {
    const out = new Map<PreviewContour, string>();
    if (!draft || !ownShown) return out;
    for (const c of preview?.contours ?? []) {
      if (!c.closed || marked.has(c.layer)) continue;
      const seam = cutDetail(c, selectionView(draft.features, c.sources[0] ?? -1, c.layer)).seam;
      if (seam?.kind === 'overcut') out.set(c, pathOf(seam.points, false));
    }
    return out;
  });
  const mark = $derived(Math.min(view.shown.w, view.shown.h) / 120);
  /** The same for the numbers of a large job's sections, still to be read on a phone. */
  const sectionMark = $derived(Math.max(mark, 5 * view.shownMmPerPixel));
  /** The longest stretch a contour is cut along, for its direction arrow. */
  function longestCut(contour: PreviewContour): number[][] {
    let best: number[][] = [];
    let most = 0;
    for (const path of contour.paths) {
      if (path.kind !== 'cut') continue;
      let length = 0;
      for (let i = 1; i < path.points.length; i++) length += Math.hypot(path.points[i]![0] - path.points[i - 1]![0], path.points[i]![1] - path.points[i - 1]![1]);
      if (length > most) { most = length; best = path.points; }
    }
    return best;
  }
  // Non-scaling round strokes keep the same dot size without rewriting a
  // radius on every contour during zoom. Recompute only with canvas size.
  const markPixels = $derived(Math.min(view.pixelWidth, Math.round(view.shown.h / view.shownMmPerPixel)) / 120);
  $effect(() => { void ui.selectionEpoch; untrack(clearSelection); });
</script>

{#snippet shape(g: number, moved: string)}
  {@const on = selectedSet.has(g)}
  {@const bounds = groupBounds.get(g)}
  {@const details = on || !!bounds && Math.max(bounds.maxX - bounds.minX, bounds.maxY - bounds.minY) >= 24 * view.shownMmPerPixel}
  <g class="shape" class:selected={on} class:drilled={on && picks.length > 0} class:dragging={dragging && on} data-group={g}
    transform={moved}>
    <!-- The selection's halo: the whole part softly, one shape taken alone strongly. -->
    {#if on && !picks.length}<path class="halo" d={groupPath(shapes.get(g) ?? [], hiddenKey, (c) => selectable(c))} vector-effect="non-scaling-stroke"/>{/if}
    {#each [...filled.keys()] as layer}
      {#if !hidden(layer)}
        <!-- One compound path preserves letter counters with the evenodd fill rule. -->
        <path class="engrave-area" d={(preview?.engraving_regions ?? (shapes.get(g) ?? [])).filter(c => c.closed && c.layer === layer && groupOf.get(c.sources[0] ?? -1) === g).map(c => contourPath(c) + 'Z').join(' ')} style:fill={colors.get(layer)} />
      {/if}
    {/each}
    {#each shapes.get(g) ?? [] as contour}
      {#if !hidden(contour.layer)}
        {@const taken = contour.sources.every(s=>pickSet.has(s))}
        <g class="contour" class:picked={taken} class:bend-hidden={contour.sources.length > 0 && contour.sources.every((s) => bendHidden.has(s))}>
        {#if taken}<path class="halo strong" d={contourPath(contour)} vector-effect="non-scaling-stroke"/>
        {:else if contour.sources.some((s) => twinSet.has(s))}<path class="halo" d={contourPath(contour)} vector-effect="non-scaling-stroke"/>{/if}
        {#if ownShown && contour.sources.some((s) => ownMachining.has(s))}<path class="own-machining" d={contourPath(contour)} vector-effect="non-scaling-stroke"/>{/if}
        {#if filled.has(contour.layer) && preview?.engraving_regions?.some(r => r.sources[0] === contour.sources[0] && r.layer === contour.layer)}
          <path class="engrave-boundary" d={contourPath(contour)} style:stroke={colors.get(contour.layer)} vector-effect="non-scaling-stroke" />
        {/if}
        {#if overcuts.has(contour)}<path class="overcut" d={overcuts.get(contour)} vector-effect="non-scaling-stroke" />{/if}
        {#each shownPaths(contour) as path}
          {#if (path.kind === 'cut' && ui.setupPanel === 'engrave' && filled.has(contour.layer)) || ui.layerShown(path.kind)}<path class="path {path.kind}" class:mark={marked.has(contour.layer)} class:fill-line={!contour.closed && filled.has(contour.layer)}
            style:stroke={path.kind === 'cut' ? colors.get(contour.layer) : null} d={drawingPath(path.points)} vector-effect="non-scaling-stroke"/>{/if}
        {/each}
        {#if details && ui.layerShown('cut') && (contour.closed || !marked.has(contour.layer))}
          <!-- Which way the contour is cut, as Mlaser shows it; small ones show it once zoomed in or chosen. -->
          {@const arrow = arrowAlong(longestCut(contour), mark * 2.4, taken)}
          {#if arrow}<path class="dir-arrow" d={arrow} style:fill={colors.get(contour.layer)} />{/if}
        {/if}
        {#if details && (ui.setupPanel !== 'nest' || on)}
          {#if ui.layerShown('cooling')}
            {#each contour.cooling as [x, y]}
              <path class="mark cooling" d="M{x} {y}h0" stroke="#d04c79" stroke-width={markPixels * 2}
                stroke-linecap="round" vector-effect="non-scaling-stroke"/>
            {/each}
          {/if}
          <path class="mark start" d="M{contour.start[0]} {contour.start[1]}h0" stroke="var(--accent)"
            stroke-width={Math.min(markPixels * 1.4, 4)} stroke-linecap="round" vector-effect="non-scaling-stroke"/>
        {/if}
        {#if ranksShown && contour.sources.length === 1 && ranks.has(contour.sources[0]!)}
          <text class="order-label" transform="translate({contour.start[0] + 1.5 * mark} {contour.start[1] + 1.5 * mark}) scale(1 -1)"
            font-size={mark * 3}>{ranks.get(contour.sources[0]!)}</text>
        {/if}
        </g>
      {/if}
    {/each}
  </g>
{/snippet}

{#snippet gizmo(box: Box)}
  <g class="gizmo">
    <rect class="sel-grab" data-selection x={box.minX - 2 * mark} y={box.minY - 2 * mark}
      width={box.maxX - box.minX + 4 * mark} height={box.maxY - box.minY + 4 * mark}/>
    <rect class="sel-box" x={box.minX - 2 * mark} y={box.minY - 2 * mark}
      width={box.maxX - box.minX + 4 * mark} height={box.maxY - box.minY + 4 * mark} vector-effect="non-scaling-stroke"/>
  </g>
{/snippet}

<!-- A dragged selection, drawn once on a layer of its own that the drag
     slides, so the rest of the drawing is not drawn again every frame. -->
{#snippet liftedShapes()}
  <g transform="translate({zero[0]} {zero[1]})">
    {#each local?.groups ?? [] as g (g)}{@render shape(g, '')}{/each}
    {#if selectionBase && selectionShown && !picks.length}{@render gizmo(selectionBase)}{/if}
  </g>
{/snippet}

<div class="canvas-wrap size-anchor">

  <Stage {view} bed={frame.bed} head={frame.head} origin={ui.nestShown ? null : frame.origin ?? (draft?.dock ? [draft.dock[0] + zero[0], draft.dock[1] + zero[1]] : null)} onhover={bridgeHover} {grab} {ondrag} {ondragend} {ontap} {onmarquee}
    lift={lifting && local ? [local.m[4], local.m[5]] : null} lifted={liftedShapes}>
    {#if sheetBed}
      <path d={pathOf(sheetBed, false) + 'Z'} fill="var(--accent)" fill-opacity="0.06" stroke="var(--accent)"
        stroke-width="2" vector-effect="non-scaling-stroke" pointer-events="none" />
    {/if}
    <g transform="translate({zero[0]} {zero[1]})">
    {#if stockOutline.length && !sheetBed}
      <path d={pathOf(stockOutline, false) + 'Z'} fill="var(--accent)" fill-opacity="0.035" stroke="var(--accent)"
        stroke-dasharray="8 5" stroke-width="1.5" vector-effect="non-scaling-stroke" pointer-events="none" />
    {/if}
    {#each stockCutouts as cutout}
      <path d={pathOf(cutout, false) + 'Z'} fill="var(--ink-3)" fill-opacity="0.16" stroke="var(--ink-3)"
        stroke-dasharray="3 3" stroke-width="1" vector-effect="non-scaling-stroke" pointer-events="none" />
    {/each}
    {#if sectionsShown}<SectionsDrawing sections={sectionsShown} mark={sectionMark} zone={ui.crossPicking?.boundary ?? null} lengths={dividing} moved={sectionDrag?.moved ?? []} />{/if}
    {#if ui.nestLive && !ui.nestPreview}
      <!-- A running search: each copy is a group of the drawing, moved. -->
      {#each ui.nestLive.copies as copy}
        <g transform={svgMatrix(copy.transform)}>
          {#each shapes.get(copy.group) ?? [] as contour}
            {#each contour.paths as path}
              {#if path.kind === 'cut'}
                <path class="path cut live" d={pathOf(path.points, false)} vector-effect="non-scaling-stroke" pointer-events="none" />
              {/if}
            {/each}
          {/each}
        </g>
      {/each}
    {/if}
    {#if ui.nestPreview}
      {#each ui.nestPreview.contours as contour}
        {#each contour.paths as path}<path class="path {path.kind}" d={pathOf(path.points, false)} vector-effect="non-scaling-stroke" pointer-events="none" />{/each}
      {/each}
    {/if}
    {#if preview && !ui.nestShown}
      <g transform={movingAll && local && !lifting ? svgMatrix(local.m) : ''}>
      <!-- Pictures to engrave, under their scan lines: the unit square mapped
           onto the picture's corner and its edges along the top and down. -->
      {#each preview.rasters ?? [] as raster (raster.contour)}
        {@const layer = [...preview.contours,...(preview.source_contours ?? [])].find((c) => c.sources.includes(raster.contour))?.layer}
        {#if !layer || !hidden(layer)}
          <image class="raster" href={api.partImageUrl(raster.part)} use:engraved={{ raster, fill: layer ? fills.get(layer) : undefined }} x="0" y="0" width="1" height="1" preserveAspectRatio="none"
            transform="matrix({raster.across[0]} {raster.across[1]} {raster.down[0]} {raster.down[1]} {raster.origin[0]} {raster.origin[1]})" />
        {/if}
      {/each}
      <g class="shared-paths" pointer-events="none">
        {#each shared as contour}
          {#if !hidden(contour.layer)}
            {#each shownPaths(contour) as path}
              {#if (path.kind === 'cut' && ui.setupPanel === 'engrave' && filled.has(contour.layer)) || ui.layerShown(path.kind)}<path class="path {path.kind}" class:mark={marked.has(contour.layer)} class:fill-line={filled.has(contour.layer)}
                style:stroke={path.kind === 'cut' ? colors.get(contour.layer) : null} d={drawingPath(path.points)} vector-effect="non-scaling-stroke"/>{/if}
            {/each}
          {/if}
        {/each}
      </g>
      {#each visibleGroups as g (g)}
        {@render shape(g, !lifting && !movingAll && local && movingSet.has(g) ? svgMatrix(local.m) : '')}
      {/each}
      </g>
      <!-- What this sheet has had cut already looks cut, over the parts. -->
      {#if sectionsShown?.done}<path class="path done over" d={otherSections(sectionsShown).done} vector-effect="non-scaling-stroke" pointer-events="none" />{/if}
      {#each ui.picking?.marks ?? [] as [x, y]}<circle class="mark bridge" cx={x} cy={y} r={mark} />{/each}
      {#if bendOpen && bendSession.first}<circle class="mark bridge" cx={bendSession.first.point[0]} cy={bendSession.first.point[1]} r={mark * 1.5} />{/if}
      {#if bendPreview}
        {#each bendCopies as transform}
          <g transform={svgMatrix(transform)} pointer-events="none">
            {#each bendPreview.lines as [a, b]}<path class="bend-line" d={pathOf([a, b], false)} vector-effect="non-scaling-stroke" />{/each}
            <path class="bend-slots" class:bend-error={!!bendPreview.error} d={bendPreview.slots.map((p) => pathOf(p, false)).join('')} vector-effect="non-scaling-stroke" />
          </g>
        {/each}
      {/if}
      {#each leadHandles as handle, i}
        <g data-lead={i} style="cursor:crosshair">
          <circle cx={handle.end[0]} cy={handle.end[1]} r={mark * 2} fill="var(--accent)" stroke="var(--bg)" vector-effect="non-scaling-stroke" />
        </g>
      {/each}
      {#if leadDrag}
        <path d="M{leadDrag.handle.anchor.join(' ')}L{leadDrag.point.join(' ')}" stroke="var(--accent)" stroke-width="2" vector-effect="non-scaling-stroke" />
      {/if}
      {#each invalidContours as contour}
        <path class="error-halo" d={contourPath(contour)} vector-effect="non-scaling-stroke" />
        <path class="error-outline" d={contourPath(contour)} vector-effect="non-scaling-stroke" />
        <circle class="error-location" cx={contour.start[0]} cy={contour.start[1]} r={mark*3} vector-effect="non-scaling-stroke" />
      {/each}
      {#if firstOpening}<path d={firstOpening} stroke="var(--panel)" stroke-width="6" stroke-linecap="butt" fill="none" vector-effect="non-scaling-stroke" />{/if}
      {#if bridgeSnapped && bridgeCursor}<circle cx={bridgeCursor[0]} cy={bridgeCursor[1]} r={mark*1.5} fill="var(--accent)" />{/if}
      {#if bridgeBand}<path d={bridgeBand} fill="var(--accent)" fill-opacity=".25" stroke="var(--accent)" vector-effect="non-scaling-stroke" />{/if}
      {#if firstEnd}<circle class="mark bridge" cx={firstEnd[0]} cy={firstEnd[1]} r={mark * 1.5} vector-effect="non-scaling-stroke"/>{/if}
      {#if selection && selectionShown && !picks.length && !lifting}{@render gizmo(selection)}{/if}
    {/if}
    {#each originSnaps as snap}
      <circle class="origin-snap {snap.kind}" cx={snap.at[0]} cy={snap.at[1]} r={mark * 1.2} vector-effect="non-scaling-stroke" />
    {/each}
    {#if dividing && sectionsShown && !sectionsShown.started && !canvasTaken}<SectionsHandles sections={sectionsShown} mark={sectionMark} pixel={view.shownMmPerPixel} />{/if}
    </g>
    <g class="guide">{#each guides as [x1, y1, x2, y2]}<line {x1} {y1} {x2} {y2} vector-effect="non-scaling-stroke"/>{/each}</g>
    {#snippet overlay()}
      {#if bendOpen}<div class="hint top">{bendSession.busy ? t('Cutting the bend reliefs…') : bendSession.first ? t('Now tap the other end of the bend line, on the opposite edge') : bendSession.lines.length ? t('Check the slots, change the values in the panel, then apply · or tap the next bend line') : t('Tap a bend line drawn in the part, or the part edge where the bend line starts.')}</div>{/if}
      {#if ui.crossPicking}<div class="hint top">{ui.crossPicking.mark ? t("Tap the place of the right cross, in the coloured strip") : t("Tap the place of the left cross, in the coloured strip")} <button class="btn btn-ghost" onclick={() => (ui.crossPicking = null)}>{t("Cancel")}</button></div>{/if}
      {#if ui.originPicking}<div class="hint top">{t("Tap the point the origin stands for: dots snap, anywhere else takes the tapped point")} <button class="btn btn-ghost" onclick={() => (ui.originPicking = false)}>{t("Cancel")}</button></div>{/if}
      {#if ui.picking && ui.picking.feature !== 'bridges'}
        <PickBar picking={ui.picking} picked={pickedCount} total={candidates.length} busy={updating || pickBusy} {copied} onfinish={finishPicks} />
      {/if}
      {#if picks.length && selectionShown && ui.setupPanel === 'engrave'}<div class="hint top">{t("Selected contours: {0}. Click again to deselect.", picks.length)}</div>
      {:else if ui.pickMore}<div class="hint top">{t("Tap contours to add them, tap one again to drop it")}</div>
      {:else if wholePart && selectionShown}<div class="hint top">{t("Whole part · tap a shape to take it alone")}</div>{/if}
      <!-- One column, so a message, an error and the selection's values never cover each other. -->
      <div class="below">
        {#if preview?.warnings.length}<div class="hint notes">{#each drawingNotes(preview.warnings) as note}<span>{note}</span>{/each}</div>{:else if thinnest > 1}<div class="hint">{t("Engraving: every {0}th line shown; zoom in to see them all", thinnest)}</div>{/if}
        <!-- A layer without a recipe is the next step beside it, not an error of the drawing. -->
        {#if geometryError && geometryError !== 'preparing geometry' && !geometryError.startsWith('choose a recipe for the mark layer')}
          <div class="geometry-error" role="alert">{#each explain(geometryError).split('\n') as line, i}<span class:what={i === 0}>{line}</span>{/each}
            {#if invalidContours.length}<div class="error-chips">{#each invalidContours.slice(0, 7) as contour}{@const label = `${t("Show error · contour {0}", invalidNumber(contour))}${contour.problem ? ` · ${t(contour.problem)}` : ''}`}<button class="btn btn-ghost" title={label} aria-label={label} onclick={() => focusError(contour)}>{invalidNumber(contour)}</button>{/each}{#if invalidContours.length > 7}<span>{t("and {0} more, red in the drawing", invalidContours.length - 7)}</span>{/if}</div>{/if}
            {#each faultyParts as part}<button class="btn btn-primary" onclick={() => repair(part.id)}>{t("Repair drawing…")} · {partName(part.id)}</button>{/each}
            {#if culprit}<button class="btn" onclick={() => switchOff(culprit)}>{TOOL_OFF[culprit]()}</button>{/if}
          </div>
        {/if}
        {#if selection && selectionShown && !picks.length}
          <SelectionHud {selection} {zero} disabled={updating} onplace={typed} onturn={turnBy} onresize={resize} />
        {/if}
        {#if sizeShown && !(selection && selectionShown && !picks.length)}<div class="size-readout" aria-label={t("Size")}>{sizeShown.selection ? t("Selection") : t("Parts")} · X {distance(sizeShown.x)} × Y {distance(sizeShown.y)} {unitLabel('mm')}</div>{/if}
      </div>
    {/snippet}
  </Stage>
</div>
<ToolBar class="drawing-toolbar" label="Drawing tools" tools={DRAW_TOOLS} order={ui.drawBar} save={(order) => ui.setDrawBar(order)}
  bind:editing={ui.arranging} selected={!!selection} />
{#if assigning}<LayerAssign contours={assigning} {layers} onclose={() => (assigning = null)} />{/if}
{#if repairing}{@const part = repairing}<RepairDrawing open={() => repairInJob(part, (repaired) => swapRepaired(part.id, repaired))} onclose={() => (repairing = null)} />{/if}

<style>
  .size-anchor { position:relative; }
  .size-readout { padding:3px 8px; border-radius:8px; background:color-mix(in srgb, var(--panel) 85%, transparent); color:var(--ink-2); font-size:var(--t-sm); font-variant-numeric:tabular-nums; }
  .overcut { fill:none; stroke:#e3b505; stroke-width:8; stroke-linecap:butt; pointer-events:none; }
  .path.done.over { stroke-width:3.25; }
  .origin-snap { fill:var(--panel); stroke:var(--accent); stroke-width:1.5; pointer-events:none; }
  .origin-snap.centre, .origin-snap.shape, .origin-snap.part { fill:var(--accent); }
.below { position:absolute; left:12px; right:12px; bottom:12px; max-height:calc(100% - 72px); display:flex; flex-direction:column; align-items:flex-start; gap:8px; pointer-events:none; }
.below > :global(*) { position:static; flex:none; transform:none; max-width:100%; pointer-events:auto; }
.below > .hint, .below > .size-readout { pointer-events:none; }
.below > .hint { max-width:min(520px,100%); }
.geometry-error { display:grid; gap:6px; padding:10px; background:var(--bg); border:2px solid #ef4444; border-radius:10px; font-size:var(--t-sm); pointer-events:auto; }
.below > .geometry-error { flex:0 1 auto; min-height:0; max-width:min(440px,100%); overflow:auto; }
.geometry-error .btn { min-height:44px; }
.geometry-error .what { font-weight:600; }
.notes { display:grid; gap:2px; }
.error-chips { display:flex; flex-wrap:wrap; gap:6px; }
.error-chips .btn { min-width:44px; padding:0 10px; border:1px solid #ef4444; color:#ef4444; font-weight:700; }
.error-outline { fill:none; stroke:#ef4444; stroke-width:3; pointer-events:none; }
.raster { opacity:.85; pointer-events:none; }
.contour.bend-hidden { opacity:.18; }
.bend-line { fill:none; stroke:var(--accent); stroke-width:1; stroke-dasharray:6 4; }
.bend-slots { fill:none; stroke:#f97316; stroke-width:1.5; stroke-linejoin:round; }
.bend-slots.bend-error { stroke:#ef4444; }
.own-machining { fill:none; stroke:#a78bfa; stroke-width:5; stroke-opacity:.55; stroke-dasharray:6 6; stroke-linejoin:round; pointer-events:none; }
.error-halo { fill:none; stroke:#ef4444; stroke-width:12; stroke-opacity:.28; stroke-linejoin:round; pointer-events:none; }
.error-location { fill:none; stroke:#ef4444; stroke-width:2; pointer-events:none; }
</style>
