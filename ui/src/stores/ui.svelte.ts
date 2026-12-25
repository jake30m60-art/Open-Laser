// What the UI remembers for itself: the page, selections, and the bar.
import type { Features, NestLive, Pick, Preview } from '../api';
import { SETTINGS_PAGES } from '../lib/navigation';
import { t } from '../i18n/index';
import { logUi } from '../lib/ui-log';

export type Tab = 'parts' | 'setup' | 'run' | 'materials' | 'machine' | 'sketch';
/** A question before a destructive or machine-changing action (DESIGN.md, Touch rules). */
export type ConfirmRequest = {
  title: string;
  /** What will happen, in the operator's terms. */
  body: string;
  /** The confirming button's label: the consequence, such as "Delete part". */
  confirm: string;
  /** Loses work or changes the machine: shown in the danger colour. */
  danger?: boolean;
  /** A second way to go on, beside the confirming one. */
  other?: string;
};
type Answer = 'confirm' | 'other' | null;
type Confirmation = ConfirmRequest & { resolve: (answer: Answer) => void };

const FEATURE_IDS = ['leads', 'joints', 'cooling', 'kerf', 'bridges', 'order', 'start', 'common', 'fly'] as const;
export type FeatureId = (typeof FEATURE_IDS)[number];

/** What a tap on the drawing places while a panel asks for it. */
export interface Picking {
  error?: string | null;
  previewPending?: boolean;
  /** Two bridge endpoints have a preview to review before a canvas confirmation. */
  bridgeReview?: boolean;
  features: Features;
  preview?: Preview;
  marks: [number, number][];
  feature: 'joints' | 'cooling' | 'start' | 'bridges' | 'order';
  /** The first end of the bridge being placed. */
  first: Pick | null;
  /** The contours tapped so far, for a manual order. */
  order: number[];
  /** The geometry on which the pending picks were made. */
  revision: number;
  /** Local point owner for an evolving bridge contour. */
  firstOwner?: number;
}

/** The drawing bar's default order: view tools, then editing tools, then history. */
const DRAW_BAR = ['fit', 'snap', 'grid', 'origin', 'layer', 'mirror-x', 'mirror-y', 'turn', 'center', 'reset', 'group', 'ungroup', 'copy', 'paste', 'delete', 'deselect', 'undo', 'redo'];

/** The machining bar's default order: the sheet, every machining tool, then nesting, large format and bend lines. */
const MACHINING_BAR = ['sheet', ...FEATURE_IDS.flatMap((id) => (id === 'leads' ? ['leads', 'leadout'] : [id])), 'engrave', 'nest', 'sections', 'bend'];

/** A saved order keeps only known tools and gains tools added since it was saved. */
function withAll(order: string[], all: string[]): string[] {
  const known = order.filter((id, i) => all.includes(id) && order.indexOf(id) === i);
  // A tool new to a remembered bar goes in after the one it follows.
  const out = [...known];
  for (const [i, id] of all.entries()) if (!out.includes(id)) { const at = i ? out.indexOf(all[i - 1]!) : -1; out.splice(at + 1 || out.length, 0, id); }
  return out;
}

function remembered<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw === null ? fallback : (JSON.parse(raw) as T);
  } catch {
    return fallback;
  }
}

function remember(key: string, value: unknown): void {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* private mode */ }
}

function returningTab(): Tab {
  try {
    const tab = sessionStorage.getItem('ol-tab-return');
    sessionStorage.removeItem('ol-tab-return');
    if (tab === 'parts' || tab === 'setup' || tab === 'run' || tab === 'materials' || tab === 'machine' || tab === 'sketch') return tab;
  } catch { /* Opening a layout does not require browser storage. */ }
  return 'setup';
}

function returningSettingsPage(): number {
  try {
    const page = Number(sessionStorage.getItem('ol-settings-return'));
    sessionStorage.removeItem('ol-settings-return');
    if (SETTINGS_PAGES.some(item => item.id === page)) return page;
  } catch { /* The default settings section remains available. */ }
  return 0;
}

class Ui {
  tab = $state<Tab>(returningTab());
  search = $state('');
  folder = $state<string | null>(null);
  /** The selected library card: a part or a job id. */
  selected = $state<string | null>(null);
  /** Parts picked to set up as one job, in the order picked; null when
   *  the library is not picking. */
  partPicks = $state<string[] | null>(null);
  selectedRecipe = $state<string | null>(null);
  /** The calibration assistant's window is open. */
  calibrationOpen = $state(false);
  /** The recipe the calibration assistant starts from, before a run. */
  calibrationRecipe = $state<string | null>(null);
  /** A change to the contours chosen on the drawing also goes to the same
   *  ones on every identical part of the sheet. */
  same = $state(true);
  /** Each tap on the drawing takes one more contour. */
  pickMore = $state(false);
  setupPanel = $state<FeatureId | 'leadout' | 'clipboard' | 'nest' | 'bend' | 'engrave' | 'sheet' | 'sections' | null>(null);
  /** The layer the machining panels edit; none edits the job's own. */
  machiningLayer = $state<string | null>(null);
  /** The layer whose settings sheet is open. */
  layerSheet = $state<string | null>(null);
  nestPreview = $state<Preview | null>(null);
  nestStock = $state<{ outline: number[][]; cutouts: number[][][] } | null>(null);
  /** Where a running nesting search has the parts, for the canvas. */
  nestLive = $state<NestLive | null>(null);
  /** A nesting result or a running search is on the canvas instead of the
   *  drawing, which cannot be edited meanwhile. */
  get nestShown(): boolean { return !!this.nestPreview || !!this.nestLive; }
  nestPicking = $state(false);
  /** A tap on the drawing sets the point the origin stands for. */
  originPicking = $state(false);
  /** The cross of a large job the next tap on the drawing places. */
  crossPicking = $state<{ boundary: number; mark: 0 | 1 } | null>(null);
  selectionEpoch = $state(0);
  engravingLayer = $state<string | null>(null);
  engravingSession = $state(0);
  /** A special sheet is being sketched for the open job. */
  sheetSketch = $state(false);
  engravingPreview = $state.raw<{ preview: Preview; features: Features; error: string | null; revision: number } | null>(null);
  picking = $state.raw<Picking | null>(null);
  /** Drawing layers hidden on the canvas, for this session. */
  hiddenDrawingLayers = $state<string[]>([]);
  /** The machining bar's tools in the operator's order, every one shown. */
  bar = $state<string[]>(withAll(remembered('ol-bar', MACHINING_BAR), MACHINING_BAR));
  /** The tools of both bars are being dragged into another order. */
  arranging = $state(false);
  /** The drawing bar's tools in the operator's order; see Canvas.svelte. */
  drawBar = $state<string[]>(withAll(remembered('ol-draw-bar', DRAW_BAR), DRAW_BAR));
  /** The recipes chosen for a job, by key, the last one first. */
  usedRecipes = $state<string[]>(remembered('ol-used-recipes', []));
  recipeUsed(key: string): void {
    this.usedRecipes = [key, ...this.usedRecipes.filter((k) => k !== key)].slice(0, 20);
    remember('ol-used-recipes', this.usedRecipes);
  }
  jogFast = $state(false);
  /** A Start pressed on the pendant, waiting for the Run page to answer it. */
  pendantStart = $state(false);
  snap = $state(remembered('ol-snap', true));
  grid = $state(remembered('ol-grid', 1));
  /** Canvas layers the operator switched off. */
  hiddenLayers = $state<string[]>(remembered('ol-hidden-layers', []));
  /** Whether the run view shows every travel move or only the next one. */
  travelMode = $state<'next' | 'all'>(remembered('ol-travel', 'next'));
  machinePage = $state(returningSettingsPage());
  checklistEditor = $state<'defaults' | 'pause' | 'postflight' | null>(null);
  /** The settings search; while set, Settings lists every matching setting. */
  settingsQuery = $state('');
  theme = $state<'light' | 'dark'>(remembered('ol-theme', matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'));
  toast = $state<{ text: string; error: boolean; stay?: boolean; at: number; offer?: { label: string; run: () => void; meant?: () => boolean } } | null>(null);
  /** The repair window: over the open sketch, on the way from Setup and back,
   *  or for a part of the lists. */
  repair = $state<'sketch' | 'setup' | { part: string } | null>(null);
  /** The confirmation on screen, if one is asked. */
  confirmation = $state<Confirmation | null>(null);
  modal = $state<'pending' | 'merge' | 'alarms' | 'material' | 'recipe' | 'outputs' | null>(null);
  pendingJobName = $state<string | null>(null);

  editChecklist(scope: 'defaults' | 'pause' | 'postflight'): void {
    this.machinePage = 0;
    this.checklistEditor = scope;
    this.tab = 'machine';
  }

  previewTheme(theme: 'light' | 'dark'): void {
    this.theme = theme;
    document.documentElement.dataset['theme'] = theme;
  }

  applyTheme(theme: 'light' | 'dark'): void {
    this.previewTheme(theme);
    remember('ol-theme', theme);
  }

  setGrid(value: number): void { this.grid = value; remember('ol-grid', value); }
  setDrawBar(order: string[]): void { this.drawBar = withAll(order, DRAW_BAR); remember('ol-draw-bar', this.drawBar); }
  toggleSnap(): void { this.snap = !this.snap; remember('ol-snap', this.snap); }

  setBar(order: string[]): void {
    this.bar = withAll(order, MACHINING_BAR);
    remember('ol-bar', this.bar);
  }

  layerShown(layer: string): boolean {
    return !this.hiddenLayers.includes(layer);
  }

  /** Whether a drawing layer is hidden on the canvas; the job still cuts it. */
  drawingLayerHidden(layer: string): boolean {
    return this.hiddenDrawingLayers.includes(layer);
  }

  toggleDrawingLayer(layer: string): void {
    this.hiddenDrawingLayers = this.drawingLayerHidden(layer)
      ? this.hiddenDrawingLayers.filter((l) => l !== layer)
      : [...this.hiddenDrawingLayers, layer];
  }

  toggleLayer(layer: string): void {
    this.hiddenLayers = this.layerShown(layer) ? [...this.hiddenLayers, layer] : this.hiddenLayers.filter((l) => l !== layer);
    remember('ol-hidden-layers', this.hiddenLayers);
  }

  setTravelMode(mode: 'next' | 'all'): void {
    this.travelMode = mode;
    remember('ol-travel', mode);
  }

  private toastTimer: ReturnType<typeof setTimeout> | null = null;

  /** Shows a note; an error stays until dismissed or replaced. */
  say(text: string, error = false, stay = false): void {
    // Fixed messages are written in English and shown in the screen's language.
    this.toast = { text: t(text), error, stay, at: Date.now() };
    logUi(error ? 'error' : 'message', t(text));
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = error || stay ? null : setTimeout(() => { this.toast = null; }, 2600);
  }

  /** Shows a note with something to do about it; it stays until answered, or
   *  until `meant` says that what it is about is no longer in front. */
  offer(text: string, label: string, run: () => void, meant?: () => boolean): void {
    this.say(text, false, true);
    this.toast = { ...this.toast!, offer: { label, meant, run: () => { this.dismissToast(); run(); } } };
  }

  dismissToast(): void {
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toast = null;
  }

  /** Asks before something that loses work or changes the machine; true to go ahead. */
  async confirm(request: ConfirmRequest): Promise<boolean> {
    return await this.choose(request) === 'confirm';
  }

  /** Asks which of two ways to go; null for neither. */
  choose(request: ConfirmRequest): Promise<Answer> {
    this.answer(null);
    logUi('ask', `${request.title}: ${request.body}`);
    return new Promise((resolve) => { this.confirmation = { ...request, resolve }; });
  }

  answer(answer: Answer): void {
    const asked = this.confirmation;
    this.confirmation = null;
    if (asked) logUi('answer', `${asked.title}: ${answer === 'confirm' ? asked.confirm : answer === 'other' ? asked.other : 'abgebrochen'}`);
    asked?.resolve(answer);
  }
}

export const ui = new Ui();
