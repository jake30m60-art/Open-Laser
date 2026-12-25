// The typed fetch client and the event stream. Every physical action is a
// POST the server admits; the UI only asks.
import type {
  PostflightReview, ExecutionView, RecoveryChange, TableRequest, Preview, EditHistory, PendingDraft, MergeReview, PreflightConfirmation,
  PreflightIntent, PreflightPreferences, PreflightReview, JobPreflight, HistoryPage, HoldTimes, Document, DraftView, Lease, Features,
  LeadOverride, ItemChange, JogRequest, LaserMode, NewRecipe, RecipeImport, RecipePreview, OutputRequest, Anchor, PickView, RecipeChange,
  RouteChange, Transform,
} from './index';
import { server } from '../stores/server.svelte';
import type { SheetPage, SheetView, SaveRemnant, NestSheetPreview, CorrectionView, CorrectionChange, NestRequest, NestView, StockChoice } from './index';
import type { LayerChange, NewStock, SectionsChange, SheetSize, StockChange } from './index';
import type { Contour, PlacementChange, RepairView, ImportOptions, ImportReview, Move } from './index';
import type { Calibration, FlowEstimate, GasCosts, GasKind, Nozzle, RunRecord } from './index';
import type { ManualCut } from './bindings/ManualCut';
import type { CutCoupon } from './bindings/CutCoupon';
import type { CutCouponKind } from './bindings/CutCouponKind';
import type { CutRunView } from './bindings/CutRunView';
import type { CalibrationRunView } from './bindings/CalibrationRunView';
import type { ContourMachining } from './bindings/ContourMachining';
import type { ScanCoupon, ScanOffsetsChange, ScanOffsetsView } from './index';

/** A flow test: gas, gauge pressure, nozzle and seconds open. */
export type FlowTest = { gas: GasKind; pressure: number; nozzle: Nozzle; seconds: number };
import type { MachineSettings, XmlField } from '../lib/machine-settings';
import { deviceName, pageId } from '../lib/identity';

/** A refusal, with the server's reason. */
export class ApiError extends Error {
  constructor(readonly status: number, message: string) {
    super(message);
  }
}

/** The query of a reviewed import: every option that is set. */
export function importQuery(options: RecipeImport): string {
  return Object.entries(options).filter(([, v]) => v !== undefined && v !== null && v !== false).map(([k, v]) => `${k}=${encodeURIComponent(String(v))}`).join('&');
}

async function request<T>(method: 'GET' | 'POST' | 'DELETE', path: string, body?: unknown, raw?: BodyInit): Promise<T> {
  const headers: Record<string, string> = { 'x-openlaser-client': pageId, 'x-openlaser-name': deviceName() };
  const init: RequestInit = { method, headers };
  if (raw !== undefined) {
    init.body = raw;
  } else if (body !== undefined) {
    init.body = JSON.stringify(body);
    headers['content-type'] = 'application/json';
  }
  const response = await fetch(path, init);
  const text = await response.text();
  let json: unknown = null;
  try { json = text ? JSON.parse(text) : null; } catch { json = null; }
  if (!response.ok) {
    const reason = (json && typeof json === 'object' && 'error' in json) ? String((json as { error: unknown }).error) : response.statusText;
    throw new ApiError(response.status, reason);
  }
  return json as T;
}

const post = <T = { ok: true }>(path: string, body?: unknown) => request<T>('POST', path, body);
const del = (path: string) => request<{ ok: true }>('DELETE', path);

type DraftReply = { ok: true; draft: DraftView | null; draft_revision: number; edited?: boolean };
async function draftPost<T = object>(path: string, body?: unknown, revision = server.doc?.draft?.revision): Promise<DraftReply & T> {
  if (revision === undefined) throw new ApiError(409, 'Open a part first.');
  const reply = await post<DraftReply & T>(`${path}?revision=${revision}`, body);
  server.applyDraft(reply.draft, reply.draft_revision);
  return reply;
}

async function openDraft(path: string, body?: unknown): Promise<DraftReply> {
  const reply = await post<DraftReply>(path, body);
  server.applyDraft(reply.draft, reply.draft_revision);
  return reply;
}

const partImportQuery = (name: string, options?: ImportOptions): string =>
  `name=${encodeURIComponent(name)}${options && (options.layers || options.scale) ? `&options=${encodeURIComponent(JSON.stringify(options))}` : ''}`;

const machineFileQuery = (name: string, expected?: string): string =>
  `name=${encodeURIComponent(name)}${expected === undefined ? '' : `&expected=${encodeURIComponent(expected)}`}`;

/** The machine actions the server accepts. */
export type MachineAction =
  | 'pulse' | 'gas-test' | 'gas-calibration' | 'table' | 'connect' | 'cancel' | 'disconnect' | 'home' | 'calibrate' | 'follow' | 'raise-head' | 'jog' | 'go-origin'
  | 'go-xy' | 'go-cross' | 'pointer' | 'frame' | 'release' | 'heartbeat' | 'outputs' | 'mode' | 'relieve' | 'run' | 'resume' | 'hold' | 'stop';

/** What a sheet measurement by its edges asks for. */
export type SheetShape = 'rectangle' | 'two_edges' | 'disc' | 'bore';
export interface MeasureRequest { shape: SheetShape; spacing_mm: number; search_mm: number; correction_mm: [number, number]; bore_mm?: number | null; bore_margin_mm?: number | null; four_points?: boolean }
/** What it found, in machine millimetres. */
export interface Measured {
  shape: SheetShape;
  points: [number, number][];
  corner: [number, number] | null;
  angle_deg: number | null;
  squareness_deg: number | null;
  center: [number, number] | null;
  diameter_mm: number | null;
}

/** What a machine action may carry. */
type MachineBody = {
  pulse?: { duration_ms: number; power: number };
  gas_test?: { selector: number; pressure: number; duration_ms: number };
  gas_calibration?: { selector: number; pressure: number };
  table?: TableRequest;
  preflight?: PreflightConfirmation;
  lease?: Lease;
  jog?: JogRequest;
  output?: OutputRequest;
  mode?: LaserMode;
  alarm?: number | null;
  xy?: [number, number];
  /** The cross of a large job to drive to: the left one, 0, or the right one, 1. */
  cross?: 0 | 1;
  /** How high the head follows the sheet, in mm; the job's cut height without one. */
  height?: number;
  /** The red pointer on to stay, or off. */
  on?: boolean;
  fast?: boolean;
};

export interface TextOptions {
  value: string;
  family: 'sans' | 'serif' | 'mono';
  size: number;
  bold: boolean;
  alignment: 'left' | 'center' | 'right';
  font?: string;
}
export interface FontFace { id: string; family: string; name: string; weight: number; style: string; stretch: string }
export interface TextPreview { outline: number[][][]; width: number; height: number; contours: number; warnings: string[] }

export const api = {
  remnantMaterial: (id: string) => request<import('../sketch/from-drawing').SourceDrawing>('GET', '/api/remnants/'+encodeURIComponent(id)+'/material'),
  alignmentRemnant: (id: string) => request<import('../lib/workpiece-alignment').Template>('GET', '/api/alignment/remnant/'+encodeURIComponent(id)),
  alignmentStock: () => request<import('../lib/workpiece-alignment').Template>('GET', '/api/alignment/stock'),
  alignmentSketch: (dxf: string) => post<import('../sketch/from-drawing').SourceDrawing>('/api/alignment/sketch', {dxf}),
  saveSketchRemnant: (body: {id: string|null; revision: number|null; name: string; material: string; thickness_mm: number; mode: LaserMode; drawing: import('../sketch/from-drawing').SourceDrawing; inspected: boolean}) => post<{id: string}>('/api/remnants/sketch',body),
  alignment: () => request<import('../lib/workpiece-alignment').AlignmentView>('GET', '/api/alignment'),
  saveAlignment: (body: {revision: number; enabled: boolean; template: import('../lib/workpiece-alignment').Template}) => post<import('../lib/workpiece-alignment').AlignmentView>('/api/alignment', body),
  alignmentPlan: (body: import('../lib/workpiece-alignment').Template) => post<import('../lib/workpiece-alignment').Plan>('/api/alignment/plan', body),
  alignmentReference: () => request<import('../sketch/from-drawing').SourceDrawing>('GET', '/api/alignment/reference'),
  associateAlignment: (revision: number, drawing_point: [number,number]) => post<import('../lib/workpiece-alignment').AlignmentView>('/api/alignment/associate', {revision,drawing_point}),
  simulateAlignment: (body: {revision: number; delta: [number,number]; angle_deg: number; fault: string}) => post<import('../lib/workpiece-alignment').SimulationReply>('/api/alignment/simulate', body),
  cancelAlignment: () => post<import('../lib/workpiece-alignment').AlignmentView>('/api/alignment/cancel'),
  placement: (change: PlacementChange) => draftPost('/api/draft/placement', change),
  preparePlacement: () => draftPost('/api/draft/placement/prepare'),
  sheets: (query: { remnants?: boolean; before?: string } = {}) => request<SheetPage>('GET', `/api/sheets?remnants=${query.remnants ?? false}${query.before ? `&before=${encodeURIComponent(query.before)}` : ''}`),
  sheet: (id: string) => request<SheetView>('GET', `/api/sheets/${encodeURIComponent(id)}`),
  saveRemnant: (id: string, change: SaveRemnant) => post(`/api/sheets/${encodeURIComponent(id)}`, change),
  /** Keeps a remnant in a library folder, or the root. */
  remnantFolder: (id: string, folder: string | null) => post(`/api/sheets/${encodeURIComponent(id)}/folder`, { folder }),
  /** Adds sheets to the rack: to the entry of the same material, size and folder, or a new one. */
  addStock: (stock: NewStock) => post<{ id: string }>('/api/stock', stock),
  changeStock: (id: string, change: StockChange) => post(`/api/stock/${encodeURIComponent(id)}`, change),
  removeStock: (id: string) => del(`/api/stock/${encodeURIComponent(id)}`),
  reportCutSheet: (id: string) => post<{ id: string }>(`/api/jobs/${encodeURIComponent(id)}/cut-sheet`),
  selectSheet: (index: number) => draftPost(`/api/draft/sheet/${index}`),
  nestSheet: (id: number, index: number) => request<NestSheetPreview>('GET', `/api/draft/nest/${id}/sheet/${index}`),
  correction: (mode: LaserMode) => request<CorrectionView>('GET', `/api/machine/correction?mode=${mode}`),
  saveCorrection: (change: CorrectionChange) => post('/api/machine/correction', change),
  scanOffsets: (mode: LaserMode) => request<ScanOffsetsView>('GET', `/api/machine/scan-offsets?mode=${mode}`),
  saveScanOffsets: (change: ScanOffsetsChange) => post('/api/machine/scan-offsets', change),
  manualCut: async (cut: ManualCut) => {
    const reply = await post<DraftReply>('/api/draft/manual-cut', cut);
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  scanCoupon: async (coupon: ScanCoupon) => {
    const reply = await post<DraftReply>('/api/machine/scan-offsets/coupon', coupon);
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  cutRun: () => request<CutRunView | null>('GET', '/api/machine/cut-coupon'),
  calibration: () => request<CalibrationRunView | null>('GET', '/api/calibration'),
  /** The tests a calibration run can take `recipe` through, in order. */
  calibrationChoices: (recipe: string) => request<CutCouponKind[]>('GET', `/api/calibration/steps/${encodeURIComponent(recipe)}`),
  startCalibration: async (recipe: string, steps?: CutCouponKind[]) => {
    const reply = await post<DraftReply>('/api/calibration/start', { recipe, steps });
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  nextCalibration: async (changes: Record<string, string>) => {
    const reply = await post<DraftReply & { more: boolean }>('/api/calibration/next', { changes });
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  /** Takes `changes` into the calibration copy and loads the same test again around them. */
  repeatCalibration: async (changes: Record<string, string>) => {
    const reply = await post<DraftReply>('/api/calibration/repeat', { changes });
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  cancelCalibration: () => post('/api/calibration/cancel'),
  cutCoupon: async (coupon: CutCoupon) => {
    const reply = await post<DraftReply>('/api/machine/cut-coupon', coupon);
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  correctionCoupon: async (mode: LaserMode) => {
    const reply = await post<DraftReply>('/api/machine/correction/coupon', { mode });
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  machineSettings: () => request<MachineSettings>('GET', '/api/machine/settings'),
  saveMachineSettings: (expected: string, edits: XmlField[]) => post('/api/machine/settings', { expected, edits }),
  readMachineSettings: () => post('/api/machine/settings/read'),
  writeMachineSettings: (expected: string) => post('/api/machine/settings/write', { expected }),
  setStock: (choice: StockChoice, revision?: number) => draftPost('/api/draft/stock', choice, revision),
  nest: (choice: NestRequest, revision: number) => post<NestView>(`/api/draft/nest?revision=${revision}`, choice),
  /** `since` leaves out a live arrangement the caller already has. */
  nestStatus: (id: number, since?: number) => request<NestView>('GET', `/api/draft/nest/${id}${since === undefined ? '' : `?since=${since}`}`),
  cancelNest: (id: number) => del(`/api/draft/nest/${id}`),
  applyNest: async (id: number) => {
    const reply = await post<DraftReply>(`/api/draft/nest/${id}/apply`);
    server.applyDraft(reply.draft, reply.draft_revision);
    return reply;
  },
  /** The compiled draft's moves, which the pushed draft leaves out. */
  draftMoves: (revision: number) => request<{ moves: Move[] }>('GET', `/api/draft/moves?revision=${revision}`),
  recoveryProgram: () => request<{ execution: ExecutionView }>('GET', '/api/recovery/program'),
  recoveryChange: (change: RecoveryChange, revision: number) => post(`/api/recovery?revision=${revision}`, change),
  prepareRecovery: (revision: number, clearance: boolean) => post(`/api/recovery/prepare?revision=${revision}`, { clearance }),
  moveRestart: (revision: number) => post(`/api/recovery/move?revision=${revision}`),
  editHistory: () => request<EditHistory>('GET', '/api/library/history'),
  undoSaved: (back: boolean, revision: number) => post(`/api/library/history/${back ? 'undo' : 'redo'}`, { revision }),
  pendingDrafts: () => request<PendingDraft[]>('GET', '/api/drafts'),
  openRetained: (key: string) => openDraft(`/api/drafts/${encodeURIComponent(key)}`),
  discardDraft: (key: string) => del(`/api/drafts/${encodeURIComponent(key)}`),
  mergeReview: (name?: string) => request<MergeReview>('GET', `/api/draft/merge${name === undefined ? '' : `?name=${encodeURIComponent(name)}`}`),
  resolveMerge: (token: string, choices: Record<string, boolean>, name?: string) => draftPost<{ name: string }>('/api/draft/merge', { token, choices, name }),
  duplicateJob: (id: string) => post<{ ok: true; id: string }>(`/api/jobs/${id}/duplicate`),
  state: () => request<Document>('GET', '/api/state'),
  alarmHistory: (before?: string) => request<HistoryPage>('GET', `/api/alarms/history${before ? `?before=${encodeURIComponent(before)}` : ''}`),
  postflight: () => request<PostflightReview | null>('GET', '/api/postflight'),
  postflightAction: (token: string, step: number) => post('/api/postflight/action', { token, step }),
  dismissPostflight: (token: string) => post('/api/postflight/dismiss', { token }),
  preflight: (intent: PreflightIntent) => request<PreflightReview>('GET', `/api/preflight?intent=${intent}`),
  preflightPreferences: () => request<PreflightPreferences>('GET', '/api/preflight/preferences'),
  savePreflightPreferences: (preferences: PreflightPreferences) => post('/api/preflight/preferences', preferences),
  /** Hold times for every screen, refused if they changed since `expected` was read. */
  saveHoldTimes: (hold: HoldTimes, expected: HoldTimes) => post('/api/touch', { hold, expected }),
  /** The saved sheet sizes for every screen, refused if they changed since `expected` was read. */
  saveSheetSizes: (sizes: SheetSize[], expected: SheetSize[]) => post('/api/sheet-sizes', { sizes, expected }),
  saveGasCosts: (costs: GasCosts, expected: GasCosts) => post('/api/gas/costs', { costs, expected }),
  gasFlow: (test: FlowTest) => post<FlowEstimate>('/api/gas/flow', test),
  calibrateGas: (test: FlowTest & { measured: number }) => post<Calibration>('/api/gas/calibrate', test),
  gasRuns: (key: string, job: string | null) => request<RunRecord[]>('GET', `/api/gas/runs?key=${encodeURIComponent(key)}${job ? `&job=${encodeURIComponent(job)}` : ''}`),
  setPreflight: (policy: JobPreflight, revision?: number) => draftPost('/api/draft/preflight', policy, revision),
  preflightAction: (token: string, step: number) => post('/api/preflight/action', { token, step }),
  importSoft: (name: string, bytes: ArrayBuffer, expected?: string) => request<{ ok: true }>('POST', `/api/machine/soft?name=${encodeURIComponent(name)}${expected === undefined ? '' : `&expected=${encodeURIComponent(expected)}`}`, undefined, bytes),

  importPart: (name: string, bytes: ArrayBuffer, options?: ImportOptions) => request<{ ok: true; id: string; warnings?: string[] }>('POST', `/api/parts?${partImportQuery(name, options)}`, undefined, bytes),
  /** What importing a drawing would make, with its layers, scale, repairs and problems, without keeping it. */
  reviewPart: (name: string, bytes: ArrayBuffer, options?: ImportOptions) => request<ImportReview>('POST', `/api/parts/review?${partImportQuery(name, options)}`, undefined, bytes),
  previewText: (text: TextOptions) => post<TextPreview>('/api/text/preview', text),
  fonts: () => request<{ fonts: FontFace[] }>('GET', '/api/fonts'),
  /** The fonts installed on the computer OpenLaser runs on. */
  systemFonts: () => request<{ fonts: { file: string; families: string[] }[] }>('GET', '/api/fonts/system'),
  importSystemFont: (file: string) => post<{ ok: true; fonts: FontFace[]; existing: boolean }>('/api/fonts/system', { file }),
  importFont: (name: string, bytes: ArrayBuffer) => request<{ ok: true; fonts: FontFace[]; existing: boolean }>('POST', `/api/fonts?name=${encodeURIComponent(name)}`, undefined, bytes),
  createText: (name: string, text: TextOptions) => post<{ ok: true; id: string; warnings: string[] }>('/api/parts/text', { name, text }),
  updatePart: (id: string, change: ItemChange) => post(`/api/parts/${id}`, change),
  savePartSketch: (id:string,sketch:import('../sketch/model').Sketch)=>post('/api/parts/'+encodeURIComponent(id)+'/sketch',sketch),
  replaceDraftPart: (old:string,next:string,revision:number)=>draftPost('/api/draft/replace-part',{old,new:next},revision),
  /** The part with the open job's bridges cut into it; null when none lies on it alone. */
  bridgedPart: (id: string) => request<{ drawing: import('../sketch/from-drawing').SourceDrawing | null }>('GET', `/api/draft/part/${encodeURIComponent(id)}/bridged`),
  /** The part's curves as its DXF draws them, ellipses and splines kept; null when the part is not that file as imported. */
  partSketchSource: (id: string) => request<{ curves: import('../sketch/from-source').SourceCurve[] | null }>('GET', `/api/parts/${encodeURIComponent(id)}/sketch-source`),
  /** The part's drawing as a clean DXF text. */
  partDxf: (id: string) => request<{ name: string; dxf: string }>('GET', `/api/parts/${encodeURIComponent(id)}/dxf`),
  partDrawing: (id: string) => request<{ name: string; drawing: import('../sketch/from-drawing').SourceDrawing; sketch?: import('../sketch/model').Sketch }>('GET', `/api/parts/${encodeURIComponent(id)}/drawing`),
  duplicatePart: (id: string) => post<{ ok: true; id: string }>(`/api/parts/${id}/duplicate`),
  /** What repairing a part's drawing does; with a `name` the result is kept as a new part. */
  repairPart: (id: string, options: { smoothing?: number; wide?: boolean; name?: string }) => post<RepairView>(`/api/parts/${id}/repair`, options),
  /** The same for lines that are no part; those in `exact` are splines and the like, written as lines. */
  repairDrawing: (contours: Contour[], exact: number[], options: { smoothing?: number; wide?: boolean }) =>
    post<RepairView>('/api/drawings/repair', { contours, exact, ...options }),
  /** Imports a picture to engrave as its gray pixels, row by row from the top. */
  importImage: (name: string, size: { width: number; height: number; widthMm: number; heightMm: number }, pixels: Uint8Array) =>
    request<{ ok: true; id: string }>('POST', `/api/parts/image?name=${encodeURIComponent(name)}&width=${size.width}&height=${size.height}&width_mm=${size.widthMm}&height_mm=${size.heightMm}`, undefined, pixels.buffer as ArrayBuffer),
  partImageUrl: (id: string) => `/api/parts/${encodeURIComponent(id)}/image`,
  removePart: (id: string) => del(`/api/parts/${id}`),
  addFolder: (name: string, parent: string | null) => post<{ ok: true; id: string }>('/api/folders', { name, parent }),
  updateFolder: (id: string, change: ItemChange) => post(`/api/folders/${id}`, change),
  removeFolder: (id: string) => del(`/api/folders/${id}`),
  addRecipe: (recipe: NewRecipe) => post<{ ok: true; id: string }>('/api/recipes', recipe),
  /** A vendor recipe file; `existing` when the same file was imported before. */
  /** Saves a vendor recipe file as the operator reviewed it; `existing` when the same file was already there. */
  importRecipe: (options: RecipeImport, bytes: ArrayBuffer) => request<{ ok: true; id: string; existing: boolean }>('POST', `/api/recipes/import?${importQuery(options)}`, undefined, bytes),
  /** What a vendor recipe file would add; nothing is saved. */
  previewRecipe: (name: string, bytes: ArrayBuffer) => request<{ ok: true; preview: RecipePreview }>('POST', `/api/recipes/import/preview?name=${encodeURIComponent(name)}`, undefined, bytes).then((r) => r.preview),
  setPhoto: (id: string, bytes: ArrayBuffer) => request<{ ok: true }>('POST', `/api/recipes/${id}/photo`, undefined, bytes),
  photoUrl: (sha256: string) => `/api/photos/${sha256}`,
  /** `in_job`: the open job cuts with the change from now on. */
  updateRecipe: (id: string, change: RecipeChange) => post<{ ok: true; in_job: boolean }>(`/api/recipes/${id}`, change),
  /** A copy of the recipe at another thickness, with the same values. */
  duplicateRecipe: (id: string, thickness_mm: number) => post<{ ok: true; id: string }>(`/api/recipes/${id}/duplicate`, { thickness_mm }),
  removeRecipe: (id: string) => del(`/api/recipes/${id}`),
  /** The vendor's machine backup, 1390backup.xml; it replaces the last one. */
  importMachineFile: (name: string, bytes: ArrayBuffer, expected?: string) =>
    request<{ ok: true }>('POST', `/api/machine/files?${machineFileQuery(name, expected)}`, undefined, bytes),
  updateJob: (id: string, change: ItemChange) => post(`/api/jobs/${id}`, change),
  removeJob: (id: string) => del(`/api/jobs/${id}`),

  openPart: (id: string) => openDraft(`/api/draft/part/${id}`),
  /** A new job cutting these parts, side by side in this order. */
  openParts: (parts: string[]) => openDraft('/api/draft/parts', { parts }),
  /** Adds parts to the open job beside what is on the sheet; one undo step. */
  addParts: (parts: string[]) => draftPost('/api/draft/parts/add', { parts }),
  /** Opens a saved job as it was saved, or with `resume` with the edits not saved yet. */
  openJob: (id: string, resume = false) => openDraft(`/api/draft/job/${id}${resume ? '' : '?saved=true'}`),
  setRecipe: (id: string) => draftPost(`/api/draft/recipe/${id}`),
  setFeatures: (features: Features, revision?: number) => draftPost('/api/draft/features', features, revision),
  /** Removes one bridge, from 0; the others stay where they are. */
  removeBridge: (index: number) => draftPost<{ dropped: number }>('/api/draft/bridges/remove', { index }),
  /** Moves shapes between layers, names a layer, or chooses how a layer is cut; one undo step. */
  changeLayers: (change: LayerChange, revision?: number) => draftPost('/api/draft/layers', change, revision),
  /** Divides a job longer than the table into sections, or says how far the sheet under way has got. */
  changeSections: (change: SectionsChange, revision?: number) => draftPost('/api/draft/sections', change, revision),
  /** Moves, turns or mirrors placed contours by `matrix`, applied after what they have; `null` puts them back. */
  transform: (contours: number[], matrix: Transform | null, revision?: number) => draftPost('/api/draft/transform', { contours, matrix }, revision),
  /** Puts drawing contours on the sheet as one more copy; their indices. */
  add: (contours: Array<{ source: number; transform: Transform }>, lead_overrides: LeadOverride[] = [], grouping: number[][] = [], contour_machining: ContourMachining[] = []) => draftPost<{ contours: number[] }>('/api/draft/add', { contours, lead_overrides, grouping, contour_machining }),
  /** Takes placed contours off the sheet, with the features on them. */
  remove: (contours: number[]) => draftPost('/api/draft/remove', { contours }),
  /** Clears the sheet: nothing is open afterwards, saved jobs and parts stay. */
  closeDraft: (revision: number) => del(`/api/draft?revision=${revision}`),
  group: (contours: number[], together: boolean) => draftPost(together ? '/api/draft/group' : '/api/draft/ungroup', { contours }),
  undo: (steps = 1) => draftPost('/api/draft/undo', { steps }),
  redo: (steps = 1) => draftPost('/api/draft/redo', { steps }),
  /** A tap on the drawing snapped to a contour within `tolerance` millimetres, or `null`. */
  pick: (point: [number, number], tolerance: number, bridging: boolean, revision: number, features?: Features) =>
    post<{ ok: true; pick: PickView | null; revision: number }>(`/api/draft/pick?revision=${revision}`, { point, tolerance, bridging, features }),
  previewFeatures: (features: Features, revision: number) => post<{ preview: Preview; error: string | null; revision: number }>(`/api/draft/preview?revision=${revision}`, features),
  /** Which point of the part the origin stands for. */
  setAnchor: (anchor: Anchor) => draftPost('/api/draft/anchor', { anchor }),
  /** Lets the origin stand for a point picked in the drawing, or for the anchor again with `null`. */
  setOriginPoint: (point: [number, number] | null) => draftPost('/api/draft/origin-point', { point }),
  /** Forgets what was cut on the sheet now on the bed. */
  clearSheetCuts: () => post('/api/sheet-cuts/clear', {}),
  /** Puts the sheet's corner at the head (no argument), at machine XY, or back on the bed minimum. */
  setSheetOrigin: (at?: [number, number] | 'clear', angleDeg?: number) => draftPost('/api/draft/sheet-origin', at === 'clear' ? { clear: true } : { at, angle_deg: angleDeg ?? null }),
  /** Puts the part's anchor point at machine coordinates, or where the head is. */
  setOrigin: (origin: [number, number] | 'head', anchor?: Anchor) => draftPost('/api/draft/origin', origin === 'head' ? { anchor } : { origin, anchor }),
  compile: (dryRun: boolean) => draftPost('/api/draft/compile', { dry_run: dryRun }),
  /** Over the job it was opened from, as a new one (`copy`), or over another (`over`). */
  saveJob: (name: string, as: { copy?: boolean; over?: string } = {}) => draftPost<{ id: string }>('/api/draft/save', { name, ...as }),

  /** The adapter, controller address or computer address the next Connect uses. */
  setRoute: (change: RouteChange) => post('/api/machine/route', change),
  machine: (action: MachineAction, body: MachineBody = {}) => post(`/api/machine/${action}`, body),
  /** Measures the sheet by its edges from where the head stands. */
  measureSheet: (measure: MeasureRequest) => post<{ ok: true; measured: Measured }>('/api/machine/measure-sheet', { measure }),
};

/**
 * Subscribes to the event stream. Each event is the document with the
 * library, draft and bindings sections present only when they changed.
 */
export function subscribe(onEvent: (partial: Partial<Document>, first: boolean) => void, onLink: (up: boolean) => void): () => void {
  const source = new EventSource('/api/events');
  // The first event after the stream comes up is the whole document; the
  // server may have restarted and forgotten what the page still shows.
  let first = true;
  source.onmessage = (event: MessageEvent<string>) => {
    onLink(true);
    onEvent(JSON.parse(event.data) as Partial<Document>, first);
    first = false;
  };
  source.onerror = () => { onLink(false); first = true; };
  return () => source.close();
}
