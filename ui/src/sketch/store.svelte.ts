// The open sketch, its undo history and the tool in hand. The sketch is
// kept in this browser between visits; sending it to Parts makes a library
// part the server keeps.
import { clone, emptySketch, isDimension, isSketch, remove, type Id, type Sketch } from './model';
import { createTool, type Tool, type ToolId } from './tools';
import { createAction, type Action, type ActionId } from './actions';
import { freedom, solveEdit, solve, solverReady } from './solver';

import { primaryRelations } from './primary-relations';
import { readDocuments, sameDocument, type SketchDocument, type SketchTarget } from './documents';
import { t } from '../i18n/index';
import { getRemote, listRemote, removeRemote, restoreRemote, saveRemote, type RemoteSummary } from './remote';
const ARCHIVE='ol-sketch-documents';
const REMOVED='ol-sketch-removed-documents';
const KEY = 'ol-sketch';
const LIMIT = 200;

function restored(): { name: string; sketch: Sketch; target: 'new' | 'add' } {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as { name?: unknown; sketch?: unknown; target?: unknown } | null;
    if (raw && isSketch(raw.sketch)) return { name: typeof raw.name === 'string' ? raw.name : 'Sketch', sketch: raw.sketch, target: raw.target === 'new' ? 'new' : 'add' };
  } catch { /* A fresh sketch needs no storage. */ }
  return { name: t('New sketch'), sketch: emptySketch(), target: 'add' };
}

const newId = (): string => 'sketch-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 8);
/** A sketch as opened; what the parametric sketcher drew has its relations there. */
const opened = (s: Sketch): Sketch => (s.cad ? s : primaryRelations(s));
const kept = (s: Sketch): Sketch => (s.cad ? s : clone(s));
const blank = (s: Sketch): boolean => !s.entities.length && !s.points.length && !s.texts?.length;

export class SketchStore {
  /** The sketch as shown; replaced, never mutated in place, so views follow it. */
  sketch = $state.raw<Sketch>(emptySketch());
  name = $state('Sketch');
  target = $state<SketchTarget>('add');
  documents = $state.raw<SketchDocument[]>([]);
  /** The library folder (project) the open sketch is filed in; null at the top. */
  folder = $state<string | null>(null);
  activeDocument = $state('');
  /** The part last cut from the open sketch. */
  sourcePart = $state<string | undefined>();
  /** The part of the parts lists it was opened from or saved as. */
  savedPart = $state<string | undefined>();
  jobKey = $state<string | undefined>();
  selection = $state.raw<ReadonlySet<Id>>(new Set());
  /** The drawing tool in hand, or null for selecting. */
  tool = $state.raw<Tool | null>(null);
  /** A modify, constraint or dimension tool in hand, instead of a drawing tool. */
  action = $state.raw<Action | null>(null);
  /** Bumped when the tool's own progress changes, so its ghost and hint redraw. */
  toolRevision = $state(0);
  gridSnap = $state(true);
  /** Grid spacing in millimetres, or null to follow the zoom. */
  gridStep = $state<number | null>(null);
  showConstraints = $state(true);
  showDimensions = $state(true);
  /** What can still move, for colouring defined geometry; null while unknown. */
  free = $state.raw<{ points: Set<Id>; circles: Set<Id> } | null>(null);
  /** Bumped when the solver becomes ready. */
  solverRevision = $state(0);
  /** Existing constraint IDs involved in the last rejected edit. */
  conflicts = $state<Set<Id>>(new Set());
  /** The canvas view, kept while other pages are open. */
  view: { cx: number; cy: number; s: number } | null = null;
  private past: Sketch[] = [];
  private future: Sketch[] = [];
  canUndo = $state(false);
  canRedo = $state(false);

  constructor() {
    const { name, sketch, target } = restored();
    this.target = target;
    this.name = name;
    this.sketch = opened(sketch);
    try {this.documents=readDocuments(localStorage.getItem(ARCHIVE));this.removedDocuments=readDocuments(localStorage.getItem(REMOVED));}catch{}
    const current=this.documents.at(-1);
    this.activeDocument=current?.id ?? newId();
    if(current){this.sketch=opened(current.sketch);this.name=current.name;this.target=current.target;this.sourcePart=current.sourcePart;this.savedPart=current.savedPart;this.jobKey=current.jobKey;}
    void this.sync();
  }

  /** Whether the server's list has been read: until then a removal or a
   *  restore only acts on this browser's copy. */
  synced = $state(false);
  private pending: ReturnType<typeof setTimeout> | null = null;
  /** The sketches the server has just as they are here. */
  private safe = new WeakSet<SketchDocument>();

  /** Takes in the server's sketches. What only this browser has, or has
   *  newer, goes up; ones another screen saved later replace this browser's
   *  copy, and the open one is reloaded when it has no unsaved steps here. */
  async sync(): Promise<void> {
    const remote = await listRemote();
    if (!remote) return;
    const byId = new Map(remote.map((r) => [r.id, r]));
    const local = new Map(this.documents.map((d) => [d.id, d]));
    for (const d of this.documents) {
      if (d.remote) continue;
      const there = byId.get(d.id)?.updated ?? -1, here = d.updated ?? 0;
      if (there < 0) void this.upload(d);
      else if (there < here || (there === here && d.unsent)) void this.bring(d);
      else if (there === here) this.safe.add(d);
    }
    const merged: SketchDocument[] = this.documents.map((d) => {
      const r = byId.get(d.id);
      return r && r.updated > (d.updated ?? 0) ? { ...summaryDocument(r), sketch: d.sketch } : d;
    });
    for (const r of [...remote].reverse()) if (!local.has(r.id)) merged.unshift(summaryDocument(r));
    this.documents = merged;
    this.synced = true;
    const active = merged.find((d) => d.id === this.activeDocument);
    if (active?.remote && !this.past.length) await this.load(active.id);
  }

  /** Sketch `id` in full, without opening it. */
  async full(id: string): Promise<SketchDocument | null> {
    const doc = this.documents.find((d) => d.id === id);
    return doc?.remote ? this.load(id) : doc ?? null;
  }

  /** Fetches a sketch only the server has in full. */
  private async load(id: string): Promise<SketchDocument | null> {
    const full = await getRemote(id);
    if (!full) return null;
    this.safe.add(full);
    this.documents = this.documents.map((d) => (d.id === id ? full : d));
    if (id === this.activeDocument && !this.past.length) {
      this.name = full.name; this.target = full.target; this.sourcePart = full.sourcePart; this.savedPart = full.savedPart; this.jobKey = full.jobKey; this.folder = full.folder ?? null;
      this.sketch = opened(full.sketch); this.refreshFreedom();
    }
    return full;
  }

  /** Whether the open sketch is in the list: a blank page is not, until something is drawn. */
  get kept(): boolean { return this.documents.some(d=>d.id===this.activeDocument); }

  /** Keeps the open sketch, over what was kept of it before. With `changed`
   *  false it was only opened: its time stays and the server has it already. */
  private save(changed = true): void {
    const before=this.documents.find(d=>d.id===this.activeDocument);
    if (!before && !this.sourcePart && blank(this.sketch)) return;
    const document:SketchDocument={id:this.activeDocument,name:this.name,sketch:kept(this.sketch),target:this.target,sourcePart:this.sourcePart,savedPart:this.savedPart,jobKey:this.jobKey,folder:this.folder,updated:!changed && before?.updated ? before.updated : Math.floor(Date.now()/1000)};
    this.documents=[...this.documents.filter(d=>d.id!==this.activeDocument),document];
    if (!changed && before && this.safe.has(before)) this.safe.add(document);
    this.keepHere();
    if (changed || !before) this.send(document);
  }

  /** This browser's copy, to open at once next time: the open sketch, and
   *  what the server does not have yet. A browser keeps a few megabytes, and
   *  a large drawing takes one: all else comes from the server. */
  private keepHere(): void {
    const keep = (key: string, value: unknown): void => {
      try { localStorage.setItem(key, JSON.stringify(value)); }
      // Full or private: rather no copy than an old one.
      catch { try { localStorage.removeItem(key); } catch { /* private */ } }
    };
    const here = this.documents.filter((d) => !d.remote && (d.id === this.activeDocument || !this.safe.has(d)));
    keep(ARCHIVE, here.map((d) => ({ ...d, unsent: !this.safe.has(d) })));
    keep(KEY, this.kept ? null : { name: this.name, sketch: this.sketch, target: this.target });
    keep(REMOVED, this.removedDocuments.slice(-3));
  }

  /** Sends up a sketch this browser has newer. Where only its time is, as of
   *  one merely looked at, the server's stands: nothing was changed. */
  private async bring(document: SketchDocument): Promise<void> {
    const there = await getRemote(document.id);
    if (!there || !sameDocument(there, document)) return this.upload(document);
    this.safe.add(there);
    this.documents = this.documents.map((d) => (d === document ? there : d));
    this.keepHere();
  }

  private async upload(document: SketchDocument): Promise<void> {
    if (await saveRemote(document) === null) return;
    this.safe.add(document);
    this.keepHere();
  }

  private waiting: SketchDocument | null = null;
  /** A burst of edits goes to the server once, shortly after the last. Edits
   *  of another sketch still waiting go at once, not lost to this one's. */
  private send(document: SketchDocument): void {
    if (this.pending) clearTimeout(this.pending);
    if (this.waiting && this.waiting.id !== document.id) void this.upload(this.waiting);
    this.waiting = document;
    this.pending = setTimeout(() => { this.pending = null; this.waiting = null; void this.upload(document); }, 600);
  }

  private history(): void {
    this.canUndo = this.past.length > 0;
    this.canRedo = this.future.length > 0;
  }

  /** Applies a change to a copy of the sketch as one undo step; the reason
   *  when the constraints cannot all hold. */
  change(edit: (draft: Sketch) => void): string | null {
    const draft = clone(this.sketch);
    edit(draft);
    return this.settle(draft, this.sketch);
  }

  /** Solves `next` and keeps it as one undo step, or says why it cannot hold. */
  settle(next: Sketch, previous: Sketch = this.sketch, strict = false): string | null {
    if (!solverReady()) { this.commit(next, previous); return null; }
    // The rest of the sketch keeps to where it was; should that not solve, solve plainly.
    let solved = solveEdit(previous, next);
    if (!solved.ok && !solved.reason) solved = solve(next);
    if (!solved.ok) {
      this.conflicts = new Set(solved.conflicting);
      return solved.reason ?? (solved.conflicting.length
        ? 'Over-constrained: that conflicts with constraints or dimensions already there.'
        : 'The constraints cannot all hold.');
    }
    if (strict && solved.redundant.length) {
      // Only what this edit says twice counts, not what the sketch already did.
      const before = new Set(solve(previous).redundant);
      if (solved.redundant.some((id) => !before.has(id))) {
        const known = new Set(previous.constraints.map((c) => c.id));
        const added = next.constraints.filter((c) => !known.has(c.id));
        if (!added.length || !added.every(isDimension)) {
          return 'Over-constrained: that is already fixed by the constraints and dimensions there.';
        }
        // As Fusion offers: keep the dimension as a driven one, which only shows.
        const driven = clone(next);
        for (const c of driven.constraints) if (!known.has(c.id) && isDimension(c)) c.driven = true;
        const kept = solve(driven);
        if (!kept.ok) return 'The constraints cannot all hold.';
        this.conflicts = new Set();
        this.commit(kept.sketch, previous);
        return 'That is already fixed by other constraints, so it was added as a driven dimension (in brackets).';
      }
    }
    this.conflicts = new Set();
    this.commit(solved.sketch, previous);
    return null;
  }

  private freeTimer: ReturnType<typeof setTimeout> | null = null;

  /** Works out, a moment after the sketch settles, what can still move. */
  refreshFreedom(): void {
    if (this.freeTimer) clearTimeout(this.freeTimer);
    this.freeTimer = setTimeout(() => {
      this.freeTimer = null;
      this.free = solverReady() ? freedom(this.sketch) : null;
    }, 60);
  }

  /** Keeps `next` as one undo step that `previous` returns to. */
  commit(next: Sketch, previous: Sketch = this.sketch): void {
    this.conflicts = new Set();
    this.past.push(previous);
    if (this.past.length > LIMIT) this.past.shift();
    this.future = [];
    // Changed here, it is no longer what the parametric sketcher drew.
    this.sketch = next.cad ? { ...next, cad: undefined } : next;
    this.prune();
    this.history();
    this.save();
    this.refreshFreedom();
  }

  /** Brings in what the parametric sketcher has drawn since it was last
   *  asked. Everything that reads the drawing waits for it first. */
  flush: () => Promise<void> = async () => {};

  /** Takes over what the parametric sketcher drew in sketch `id`, open here
   *  or left just now. It keeps its own undo steps. */
  take(next: Sketch, id: string): void {
    if (id === this.activeDocument) {
      this.past = []; this.future = [];
      this.conflicts = new Set(); this.selection = new Set();
      this.sketch = next;
      this.history();
      this.save();
      return;
    }
    const left = this.documents.find((d) => d.id === id);
    if (!left) return;
    const document = { ...left, sketch: next, updated: Math.floor(Date.now() / 1000) };
    this.documents = this.documents.map((d) => (d.id === id ? document : d));
    this.keepHere();
    void this.upload(document);
  }

  /** Shows a sketch during a drag without making an undo step. */
  preview(next: Sketch): void { this.sketch = next; this.conflicts = new Set(); }

  rename(name: string): void { this.name = name.trim() || t('New sketch'); this.save(); }

  /** `base`, numbered when another sketch already has that name. */
  freeName(base: string): string {
    const taken = new Set(this.documents.map((d) => d.name));
    for (let n = 1; ; n++) { const name = n === 1 ? base : `${base} ${n}`; if (!taken.has(name)) return name; }
  }

  /** Goes on with a copy of the open sketch; the sketch itself stays as it is. */
  duplicate(): void {
    if (blank(this.sketch)) return;
    this.begin(kept(this.sketch), this.freeName(t('{0} copy', this.name)), 'new', undefined, undefined, this.folder);
  }

  undo(): void {
    const previous = this.past.pop();
    if (!previous) return;
    this.future.push(this.sketch);
    this.sketch = previous; this.conflicts = new Set();
    this.prune();
    this.history();
    this.save();
    this.refreshFreedom();
  }

  redo(): void {
    const next = this.future.pop();
    if (!next) return;
    this.past.push(this.sketch);
    this.sketch = next; this.conflicts = new Set();
    this.prune();
    this.history();
    this.save();
    this.refreshFreedom();
  }

  /** Drops selected ids that no longer exist. */
  private prune(): void {
    const ids = new Set([...this.sketch.entities.map((e) => e.id), ...this.sketch.constraints.map((c) => c.id), ...(this.sketch.texts ?? []).map((t) => t.id)]);
    if ([...this.selection].some((id) => !ids.has(id))) this.selection = new Set([...this.selection].filter((id) => ids.has(id)));
  }

  select(ids: Iterable<Id>, mode: 'replace' | 'add' | 'toggle' = 'replace'): void {
    const next = new Set(mode === 'replace' ? [] : this.selection);
    for (const id of ids) {
      if (mode === 'toggle' && next.has(id)) next.delete(id);
      else next.add(id);
    }
    this.selection = next;
  }

  deleteSelection(): void {
    if (!this.selection.size) return;
    const ids = [...this.selection];
    // Deleting only removes: the rest always still holds.
    const next = clone(this.sketch);
    remove(next, ids);
    this.commit(next);
    this.selection = new Set();
  }

  toggleConstruction(): string | null {
    if (!this.selection.size) return null;
    const ids = this.selection;
    const all = this.sketch.entities.filter((e) => ids.has(e.id)).every((e) => e.construction);
    return this.change((s) => {
      for (const e of s.entities) {
        if (!ids.has(e.id)) continue;
        if (all) delete e.construction;
        else e.construction = true;
      }
    });
  }

  automaticConstraints = $state(false);
  use(id: ToolId | null): void {
    this.tool = id ? createTool(id, this.automaticConstraints) : null;
    this.action = null;
    this.toolRevision++;
    if (id) this.selection = new Set();
  }

  /** Takes up a modify, constraint or dimension tool; the selection stays
   *  for the tools that work on it. */
  act(id: ActionId | null): void {
    this.tool = null;
    this.action = id ? createAction(id) : null;
    this.toolRevision++;
  }

  /** Notes part `id` as cut from the open sketch, and the part it is saved as. */
  bindPart(id:string,saved:string|undefined=this.savedPart): void {this.sourcePart=id;this.savedPart=saved;this.save();}
  /** Files the open sketch in a library folder, or at the top level. */
  fileIn(folder:string|null): void {this.folder=folder;this.save();}
  /** Notes that the server filed sketch `id` elsewhere. */
  filed(id:string,folder:string|null): void {
    this.documents=this.documents.map(d=>{
      if(d.id!==id)return d;
      const moved={...d,folder};
      if(this.safe.has(d))this.safe.add(moved);
      return moved;
    });
    if(id===this.activeDocument)this.folder=folder;
  }

  removedDocuments = $state<SketchDocument[]>([]);
  removeDocument(): void {
    this.save();
    const removed = this.documents.find(d=>d.id===this.activeDocument);
    if (!removed) return;
    this.removedDocuments = [...this.removedDocuments, structuredClone($state.snapshot(removed))];
    this.documents = this.documents.filter(d=>d.id!==removed.id);
    if (this.pending) { clearTimeout(this.pending); this.pending = null; this.waiting = null; }
    void saveRemote(removed).then(() => removeRemote(removed.id));
    const next = this.documents.at(-1);
    this.activeDocument = next?.id ?? newId();
    this.name=next?.name ?? t('New sketch'); this.target=next?.target ?? 'new'; this.sourcePart=next?.sourcePart; this.savedPart=next?.savedPart; this.jobKey=next?.jobKey; this.folder=next?.folder ?? null;
    this.sketch=next ? kept(next.sketch) : emptySketch();
    this.use(null);this.past=[];this.future=[];this.history();this.selection=new Set();this.view=null;
    // With the last one removed, the blank page that follows is not kept:
    // it would come back as a "New sketch" after every removal.
    this.keepHere();
    // One only the server has in full is fetched, never saved over as it stands here.
    if (next?.remote) void this.load(next.id);
    this.refreshFreedom();
  }
  /** Removes a sketch from the list, open or not; it stays restorable. */
  removeById(id: string): void {
    if (id === this.activeDocument) { this.removeDocument(); return; }
    const removed = this.documents.find(d=>d.id===id);
    if (removed) this.removedDocuments = [...this.removedDocuments, structuredClone($state.snapshot(removed))];
    this.documents = this.documents.filter(d=>d.id!==id);
    this.keepHere();
    void removeRemote(id);
  }
  restoreDocument(): void {
    const removed=this.removedDocuments.at(-1);if(!removed)return;
    this.removedDocuments=this.removedDocuments.slice(0,-1);
    this.documents=[...this.documents.filter(d=>d.id!==removed.id),removed];
    void restoreRemote(removed.id);
    void this.openDocument(removed.id);
  }
  async openDocument(id:string): Promise<boolean> {
    const wanted=this.documents.find(d=>d.id===id);
    // Another screen's sketch comes from the server first.
    if(wanted?.remote){ const full = await this.load(id); if (!full) return false; }
    const doc=this.documents.find(d=>d.id===id); if(!doc)return false;
    this.activeDocument=doc.id;this.name=doc.name;this.target=doc.target;this.sourcePart=doc.sourcePart;this.savedPart=doc.savedPart;this.jobKey=doc.jobKey;this.folder=doc.folder ?? null;
    this.use(null);this.sketch=opened(doc.sketch);this.past=[];this.future=[];this.history();this.selection=new Set();this.view=null;this.save(false);this.refreshFreedom();
    return true;
  }

  /** The sketch library part `part` was made from or is edited in. */
  documentOf(part: string): SketchDocument | undefined {
    const latest = [...this.documents].reverse();
    return latest.find(d=>d.sourcePart===part) ?? latest.find(d=>d.savedPart===part);
  }

  /** Starts on `sketch`: a new one, or one opened from part `sourcePart`,
   *  which `saved` says is among the parts. */
  begin(sketch: Sketch, name: string, target: SketchTarget, sourcePart?:string, jobKey?:string, folder:string|null=null, saved=false): void {
    this.folder = folder;
    // One part has one sketch: opened again, the part is drawn over it, and
    // Undo brings back what it was.
    const same = sourcePart ? this.documentOf(sourcePart) : undefined;
    this.activeDocument=same?.id ?? newId();
    this.sourcePart=sourcePart; this.savedPart=saved ? sourcePart : undefined; this.jobKey=jobKey;
    this.past=same && !same.remote ? [opened(same.sketch)] : [];this.future=[];this.history();
    this.target = target;
    this.name = name;
    this.use(null);
    this.view = null;
    this.sketch=opened(sketch);this.save();this.refreshFreedom();
    this.selection = new Set();
  }

  clear(): void {
    if (!this.sketch.entities.length) return;
    this.commit(emptySketch());
    this.selection = new Set();
  }
}

/** A server sketch in the list until it is opened. */
function summaryDocument(r: RemoteSummary): SketchDocument {
  return { id: r.id, name: r.name, sketch: emptySketch(), target: r.target === 'add' || r.target === 'replace' ? r.target : 'new', sourcePart: r.source_part, savedPart: r.saved_part, folder: r.folder ?? null, updated: r.updated, remote: true };
}

export const sketchStore = new SketchStore();
