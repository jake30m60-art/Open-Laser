// The parametric sketcher at work: SolidCraft's web build in a frame of the
// sketch page. It is optional; where it is not installed, and on the phone,
// the built-in sketcher draws. This keeps the open sketch and the sketcher's
// document the same: the sketch opens in it, and what is drawn there comes
// back a moment later.
import { untrack } from 'svelte';
import { t } from '../i18n/index';
import { explain } from '../lib/format';
import { toSetup } from '../lib/sketch-workflow';
import { ui } from '../stores/ui.svelte';
import { copiedFrom, copiesIn, fromCad, fromCadDxf, groupedCurves, keepLayers, offsetsIn, overConstruction, toCadDxf, toCadRelations, unmoved, withRelations, type CadCurve } from './cad';
import { freeOldBuffers } from './cad-memory';
import { cadTheme } from './cad-theme';
import { hasCut } from './dxf';
import { isDimension, type Id, type Sketch } from './model';
import { sketchStore as store } from './store.svelte';

/** The sketcher's own commands, as its page offers them. */
interface Api {
  execute(command: string, params?: object): Promise<any>;
  request(method: string, params?: object): Promise<any>;
}
interface Revision { document_id: string; revision: number }
/** What the operator can switch off on the drawing. */
export type Shown = 'snap' | 'show_dimensions' | 'show_constraints' | 'show_points';

const CHOICE = 'ol-sketcher';
/** Its tabs for solids, sheets and drawings: a laser cuts sketches. */
const OTHER_TABS = ['MODEL', 'SURFACE', 'ASSEMBLE', 'INSERT', 'INSPECT', 'ANNOTATE', 'MANAGE', 'VIEW', 'SHEET METAL', 'WELDMENTS'];
/** A laser looks straight down: nothing turns the view. It moves as on the
 *  other pages: the wheel and two fingers on a touchpad zoom, a drag with the
 *  right or the middle button shifts it. */
const FLAT = { nav: 'fusion', nav_button_map: { middle: 'pan', right: 'pan' }, trackpad_pan: false, trackpad_twist_rolls: false, browser_wheel_hint_dismissed: true };
/** What belongs to the program it comes from. */
const PLAIN = { ai_features: false, ai_toolbar_button: false, show_discord_button: false, show_donate_button: false, usage_statistics: false, check_updates: false };
/** It is built without a tool bar of its own: ours stands above it. */
const FRAMELESS = { layout: 'compact', toast_place: 'centre', sketch_keys_only: true, home_fit_size: 0.82 };
/** The keys it keeps: drawing and changing. All others lead to solids, to
 *  files or to a view from the side. */
const KEYS = /^(sketch|edit|select)\.|^view\.fit$/;
const OTHER_KEYS = /^sketch\.(brush_3d|erase_ink|project|create|finish|cancel)/;
/** The start of an empty sketch: what the drawing area shows, in mm. */
const HEIGHT = 200;
/** Its view shows this much of its distance from top to bottom. */
const FIELD = 0.7987;
const PERIOD = 400;
/** So many steps it can take back; its count stops there. */
const HISTORY = 200;
const START_LIMIT = 90_000;
const ANSWER_LIMIT = 60_000;
/** So long it may take to give a drawing its relations and dimensions. */
const RELATE_LIMIT = 15_000;

const wait = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));
function within<T>(work: Promise<T>, limit: number): Promise<T> {
  // It answers as it draws, and a window out of sight draws nothing: only
  // the time in which this page draws too counts.
  let left = limit, before = performance.now(), frame = 0;
  const late = new Promise<never>((_, fail) => {
    const tick = (now: number): void => {
      left -= Math.min(500, Math.max(0, now - before));
      before = now;
      if (left <= 0) fail(new Error(t('The sketcher does not answer.')));
      else frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
  });
  return Promise.race([work, late]).finally(() => cancelAnimationFrame(frame));
}

class CadSession {
  /** Whether its files are there; null until asked. */
  installed = $state<boolean | null>(null);
  /** Whether the operator draws with it. */
  chosen = $state(localStorage.getItem(CHOICE) !== 'simple');
  phase = $state<'off' | 'starting' | 'ready' | 'failed'>('off');
  problem = $state('');
  readonly active = $derived(this.installed === true && this.chosen);
  /** The running tool, by its command. */
  tool = $state<string | null>(null);
  /** Its open windows, such as the list of named values, by their commands. */
  windows = $state<string[]>([]);
  /** How much of the drawing can still move; null while there is none. */
  free = $state<number | null>(null);
  /** Whether its constraints contradict each other. */
  clash = $state(false);
  canUndo = $state(false);
  canRedo = $state(false);
  /** How many steps can be taken back. */
  private steps = 0;
  shows = $state<Record<Shown, boolean>>({ snap: true, show_dimensions: true, show_constraints: true, show_points: true });
  private frame: HTMLIFrameElement | null = null;

  private api: Api | null = null;
  /** The sketch in it: its document here, and the drawing as it last was. */
  private shown: { id: string; sketch: Sketch } | null = null;
  private at: Revision | null = null;
  /** The layer of every curve seen in it, by its own id: a curve that comes
   *  back has its layer still. */
  private layers: Record<string, string> = {};
  /** Every curve seen in it, as it last was, those there at the last look,
   *  and those selected last: what a copy may come from, which goes on the
   *  layer of its original. */
  private seen = new Map<string, CadCurve>();
  private present = new Set<string>();
  private picked: string[] = [];
  /** Steps that belong together, by how many can be taken back before and
   *  after them. */
  private bundles: { from: number; to: number }[] = [];
  private timer: ReturnType<typeof setInterval> | null = null;
  private queue: Promise<unknown> = Promise.resolve();
  private polling = false;

  async look(): Promise<void> {
    if (this.installed !== null) return;
    this.installed = await fetch('/solidcraft/build.json').then((r) => r.ok, () => false);
  }

  choose(parametric: boolean): void {
    this.chosen = parametric;
    localStorage.setItem(CHOICE, parametric ? 'parametric' : 'simple');
  }

  /** Waits for the frame's page to be up. Its commands come late: the
   *  program is large. */
  async start(frame: HTMLIFrameElement): Promise<void> {
    this.phase = 'starting';
    this.problem = '';
    this.shown = null; this.at = null; this.api = null;
    this.frame = frame;
    try {
      const from = performance.now();
      let api: Api | undefined;
      while (!(api = (frame.contentWindow as (Window & { solidcraft?: Api }) | null)?.solidcraft)) {
        if (!frame.isConnected) return;
        if (performance.now() - from > START_LIMIT) throw new Error(t('The sketcher does not start.'));
        await wait(150);
      }
      freeOldBuffers(frame.contentWindow!);
      await within(api.request('ui.prefs', {
        language: document.documentElement.lang === 'de' ? 'de' : 'en',
        keyboard_profile: 'fusion', hidden_toolbar_tabs: OTHER_TABS, history_in_browser: true, ...FLAT, ...PLAIN, ...FRAMELESS,
      }), ANSWER_LIMIT);
      await this.paint(api, untrack(() => ui.theme));
      await this.keepKeys(api);
      // It ends with an error of its page, and would only stay silent.
      frame.contentWindow?.addEventListener('error', (event) => {
        if (this.api === api && String(event.message).includes('unreachable')) this.fail(new Error(t('It ended by itself.')));
      });
      // Its own keys go back one step at a time; steps that belong together
      // go back together, as on our tool bar.
      frame.contentWindow?.addEventListener('keydown', (event) => {
        const key = event.key.toLowerCase();
        if (!(event.ctrlKey || event.metaKey) || event.altKey || (key !== 'z' && key !== 'y') || this.tool || this.windows.length) return;
        const back = key === 'z' && !event.shiftKey;
        if (!this.bundles.some((each) => (back ? each.to : each.from) === this.steps)) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        if (!event.repeat) void (back ? this.undo() : this.redo());
      }, true);
      await api.execute('view.browser', { visible: false });
      await api.execute('view.navigation_bar', { visible: false });
      this.api = api;
      store.flush = () => this.flush();
      await this.show();
      await this.showing(api);
      await this.frameAll(api);
      await this.lookAround();
      this.phase = 'ready';
      this.timer ??= setInterval(() => void this.poll(), PERIOD);
    } catch (error) { this.fail(error); }
  }

  /** The frame is gone: the sketch stays as it was last read. */
  stop(): void {
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
    this.api = null; this.shown = null; this.at = null; this.frame = null;
    this.tool = null; this.windows = []; this.free = null; this.clash = false;
    this.phase = 'off';
    store.flush = async () => {};
  }

  private fail(error: unknown): void {
    this.stop();
    this.phase = 'failed';
    this.problem = explain(error);
  }

  private inTurn<T>(work: () => Promise<T>): Promise<T> {
    const next = this.queue.then(() => within(work(), ANSWER_LIMIT));
    this.queue = next.catch(() => {});
    return next;
  }

  setTheme(theme: 'light' | 'dark'): void {
    if (this.api) void this.paint(this.api, theme).catch(() => {});
  }

  private async paint(api: Api, theme: 'light' | 'dark'): Promise<void> {
    const style = getComputedStyle(document.documentElement);
    await api.request('ui.prefs', { theme_import: cadTheme((name) => style.getPropertyValue(name), theme === 'dark') });
  }

  private async keepKeys(api: Api): Promise<void> {
    const commands: { id: string; shortcut: string | null }[] = await api.request('engine.commands');
    const others = commands.filter((c) => c.shortcut && (!KEYS.test(c.id) || OTHER_KEYS.test(c.id)));
    await Promise.all(others.map((c) => api.request('ui.shortcut', { command: c.id, key: '' }).catch(() => {})));
    await api.request('ui.shortcut', { command: 'view.fit', key: 'F' }).catch(() => {});
  }

  /** The keys belong to the drawing. */
  focus(): void {
    this.frame?.focus();
    this.frame?.contentDocument?.querySelector('canvas')?.focus();
  }

  /** Something the operator asked for on our tool bar. */
  private async ask(work: (api: Api) => Promise<unknown>): Promise<void> {
    if (this.phase !== 'ready') return;
    this.focus();
    try {
      await this.inTurn(async () => {
        if (!this.api) return;
        await work(this.api);
        await this.lookAround();
      });
    } catch (error) { ui.say(explain(error), true); }
  }

  /** Starts a tool, just as the sketcher's own button does. */
  begin(command: string): Promise<void> {
    return this.ask(async (api) => {
      const { status, tool, dialog } = await api.request('ui.start', { command });
      if (status?.error && !tool && !dialog) ui.say(status.text, true);
    });
  }
  key(key: string): Promise<void> { return this.ask((api) => api.request('ui.key', { key })); }
  /** With nothing left to take back, its Undo would close the sketch. */
  undo(): Promise<void> { return this.ask(async (api) => { if (this.canUndo) await this.step(api, 'undo'); }); }
  redo(): Promise<void> { return this.ask((api) => this.step(api, 'redo')); }
  private async step(api: Api, way: 'undo' | 'redo'): Promise<void> {
    await this.lookAround();
    const bundle = this.bundles.find((each) => (way === 'undo' ? each.to : each.from) === this.steps);
    for (let left = bundle ? bundle.to - bundle.from : 1; left > 0; left--) await api.execute(`edit.${way}`);
  }
  fit(): Promise<void> { return this.ask((api) => this.frameAll(api)); }

  /** The whole drawing, or the origin while there is none, in the middle of
   *  the part of the frame that can be seen. */
  private async frameAll(api: Api): Promise<void> {
    const state = await api.request('document.inspect', { timeline: false, bodies: false });
    if (state.sketches.some((each: { curves: number }) => each.curves > 0)) { await api.execute('view.fit'); return; }
    await api.request('ui.camera', { target: [0, 0, 0], distance: HEIGHT / FIELD });
  }
  toggle(what: Shown): Promise<void> { return this.ask((api) => this.showing(api, { [what]: !this.shows[what] })); }
  private async showing(api: Api, change: Partial<Record<Shown, boolean>> = {}): Promise<void> {
    this.shows = (await api.execute('sketch.options', change)).options;
  }

  /** Finds the constraints a drawing shows and dimensions the rest. */
  dimensionAll(): Promise<void> {
    return this.inTurn(async () => {
      await this.api!.execute('sketch.auto_constrain', {});
      await this.lookAround();
    });
  }

  /** The curves of the open sketch that get cut, the sketcher's own id of
   *  each, and whether anything holds them. Texts stay out of it. */
  lines(): Promise<{ sketch: Sketch; ids: Map<Id, string>; held: boolean }> {
    return this.inTurn(async () => {
      await this.read();
      const api = this.api!;
      const { curves, constraints } = await api.execute('sketch.inspect', {}) as { curves: CadCurve[]; constraints: unknown[] };
      const grouped = groupedCurves((await api.request('document.export')).text);
      const { sketch, ids } = fromCad(curves.filter((c) => !c.construction && !grouped.has(c.id) && fromCad([c])))!;
      Object.assign(this.layers, keepLayers(sketch, ids, this.shown!.sketch, this.layers));
      return { sketch, ids, held: constraints.length > 0 };
    });
  }

  /** Puts `added` in the place of the curves `gone`, as one step to take back. */
  swap(gone: string[], added: Sketch): Promise<void> {
    return this.inTurn(async () => {
      const api = this.api!;
      const { undo: from } = await this.lookAround();
      const { curves } = toCadDxf(added);
      const reply = await api.request('engine.batch', { commands: [
        ...(gone.length ? [{ command: 'sketch.delete', params: { entities: gone } }] : []),
        ...(curves ? [{ command: 'sketch.insert_dxf', params: { text: curves } }] : []),
      ] });
      if (reply.failed) throw new Error(reply.failed.error);
      if (curves) {
        const created = reply.results.at(-1).created as { curves: string[]; points: string[] };
        await this.adopt(api, created.curves, added);
        // What met the lines that went meets the new ones.
        const points = new Set(created.points);
        const untied = (await api.execute('sketch.loose_ends', {})).untied.map((each: { point: string }) => each.point).filter((id: string) => points.has(id));
        if (untied.length) await api.execute('sketch.loose_ends.tie', { points: untied });
      }
      await this.read();
      const { undo: to } = await this.lookAround();
      if (to < HISTORY) this.bundles.push({ from, to });
    });
  }

  /** Deletes the curves `which` finds in the open sketch, as one step to take
   *  back. False when there are none, or when others would go with them, as
   *  the copies of a pattern do. */
  drop(which: (sketch: Sketch) => Id[]): Promise<boolean> {
    return this.inTurn(async () => {
      const api = this.api;
      if (!api) return false;
      await this.read();
      const inspect = async (): Promise<CadCurve[]> => (await api.execute('sketch.inspect', {})).curves;
      const before = await inspect();
      const drawn = fromCad(before.filter((c) => !c.construction && fromCad([c])))!;
      const gone = which(drawn.sketch).map((id) => drawn.ids.get(id)!);
      if (!gone.length) return false;
      const off = new Set(gone), rest = before.filter((c) => !off.has(c.id));
      let kept = true;
      try {
        await api.execute('sketch.delete', { entities: gone });
        const after = await inspect();
        kept = unmoved(rest, after) && !after.some((c) => off.has(c.id));
        if (!kept) await api.execute('edit.undo');
      } catch { kept = false; }
      if (!kept) ui.say(t('What was deleted in Setup belongs to a pattern or a text and stays in the sketch.'));
      await this.read();
      await this.lookAround();
      return kept;
    });
  }

  /** Adds a drawing or a text to the open sketch. */
  insert(sketch: Sketch): Promise<void> {
    return this.inTurn(async () => {
      if (!this.api) return;
      await this.draw(this.api, sketch);
      await this.frameAll(this.api);
      await this.lookAround();
    });
  }

  /** What our tool bar shows of its state. Returns whether the sketch is open. */
  private async lookAround(): Promise<{ open: boolean; undo: number }> {
    const api = this.api!;
    const [screen, state] = await Promise.all([api.request('ui.inspect'), api.request('document.inspect', { timeline: false, bodies: false })]);
    this.tool = screen.tool ?? screen.dialog?.command ?? null;
    if (this.windows.join() !== screen.windows.join()) this.windows = screen.windows;
    if (this.layered) {
      const items: { type: string; id: string }[] = screen.dialog?.inputs?.[0]?.items ?? (await api.execute('selection.get', { detail: false })).items;
      const picked = items.filter((each) => each.type === 'sketch_curve').map((each) => each.id);
      if (picked.length) this.picked = picked;
    }
    const sketch = state.sketches.find((each: { id: number }) => each.id === state.active_sketch);
    this.free = sketch?.curves ? sketch.dof : null;
    this.clash = !!sketch && sketch.status !== 'solved';
    this.steps = state.undo;
    // Drawn on after it was taken back, a bundle is gone for good; so is
    // where one began once the count stands still.
    if (this.bundles.length) this.bundles = this.steps >= HISTORY ? [] : this.bundles.filter((each) => each.to <= this.steps || state.redo > 0);
    this.canUndo = state.undo > 0;
    this.canRedo = state.redo > 0;
    return { open: state.active_sketch !== null, undo: state.undo };
  }

  /** Puts the open sketch in front of the operator, ready to draw on. */
  show(): Promise<void> {
    return this.inTurn(async () => {
      if (!this.api) return;
      if (this.shown && this.shown.id !== store.activeDocument) await this.read();
      const id = store.activeDocument, sketch = store.sketch;
      // A copy goes on in the document that is open already.
      const same = !!sketch.cad && sketch.cad === this.shown?.sketch.cad;
      if (this.shown?.sketch !== sketch && !same) await this.load(sketch);
      this.shown = { id, sketch };
      await this.edit();
    });
  }

  private async load(sketch: Sketch): Promise<void> {
    const api = this.api!;
    this.layers = { ...sketch.cad?.layers };
    this.seen.clear();
    this.present.clear();
    this.picked = [];
    this.bundles = [];
    let text = sketch.cad?.text;
    if (!text) {
      await api.execute('file.new', { name: store.name });
      await api.execute('sketch.create', { plane: 'XY' });
      const drawn = await this.draw(api, sketch);
      text = await this.relate(api, sketch, drawn, (await api.request('document.export')).text);
    }
    // Opened as a file, so its Undo ends where the drawing begins.
    await api.request('document.import', { text, name: store.name });
    await this.edit();
    this.remember((await api.execute('sketch.inspect', {})).curves);
    for (const { id } of (await api.execute('tab.view.list', {})).views) await api.execute('view.set_compass', { view: id, on: false });
    await api.execute('view.top');
    await this.frameAll(api);
    this.at = await api.request('document.revision');
  }

  /** Draws `sketch` over. Returns its curves there, one after the other. */
  private async draw(api: Api, sketch: Sketch): Promise<CadCurve[]> {
    const { curves, texts } = toCadDxf(sketch);
    const made = curves ? await this.adopt(api, (await api.execute('sketch.insert_dxf', { text: curves })).created.curves, sketch) : [];
    const drawn = fromCad(made);
    const guides = drawn ? overConstruction(drawn.sketch, sketch).map((id) => drawn.ids.get(id)!) : [];
    if (guides.length) await api.execute('sketch.construction', { curves: guides, value: true });
    // Each text moves as one.
    for (const each of texts) await api.execute('sketch.insert_dxf', { text: each, group: true });
    return made;
  }

  /** The curves `ids`, just drawn over from `sketch`, on the layers they have there. */
  private async adopt(api: Api, ids: string[], sketch: Sketch): Promise<CadCurve[]> {
    const fresh = new Set(ids);
    const curves = ((await api.execute('sketch.inspect', {})).curves as CadCurve[]).filter((c) => fresh.has(c.id));
    const drawn = fromCad(curves);
    for (const id of ids) delete this.layers[id];
    if (drawn) Object.assign(this.layers, keepLayers(drawn.sketch, drawn.ids, sketch, {}));
    this.remember(curves);
    return curves;
  }

  private remember(curves: CadCurve[]): void {
    for (const c of curves) { this.seen.set(c.id, c); this.present.add(c.id); }
  }

  /** Undo gives the id of a curve it took away to the next one drawn: only
   *  one that lies where it did has come back. */
  private forget(curves: CadCurve[]): void {
    for (const c of curves) {
      const before = this.seen.get(c.id);
      if (!before || this.present.has(c.id) || unmoved([before], [c])) continue;
      this.seen.delete(c.id);
      delete this.layers[c.id];
    }
    this.present.clear();
  }

  /** Whether curves of the sketch lie on layers of their own. */
  private get layered(): boolean { return Object.keys(this.layers).length > 0; }

  /** Gives the curves `drawn` over from `sketch` its relations and
   *  dimensions. Returns the document with them; `bare`, the one without,
   *  should they not hold it just as it was. */
  private async relate(api: Api, sketch: Sketch, drawn: CadCurve[], bare: string): Promise<string> {
    const { relations, commands, lost } = toCadRelations(sketch, drawn);
    let missing = lost, text = bare;
    if (relations.length) {
      await api.request('document.import', { text: withRelations(bare, relations), name: store.name });
      await this.edit();
    }
    const until = performance.now() + RELATE_LIMIT;
    for (let at = 0; at < commands.length;) {
      const next = performance.now() < until ? commands.slice(at, at + 25) : [];
      const { failed } = next.length ? await api.request('engine.batch', { commands: next, rollback: false }) : { failed: null };
      const done = failed ? failed.index : next.length;
      // A relation the others imply already is no loss.
      if (commands[at + done]?.command === 'sketch.dimension' && done < next.length) missing++;
      at += done + (failed ? 1 : 0);
      if (!next.length) { missing += commands.slice(at).filter((c) => c.command === 'sketch.dimension').length; break; }
    }
    if (relations.length || commands.length) {
      const now = await api.execute('sketch.inspect', {});
      if (now.status === 'solved' && unmoved(drawn, now.curves)) text = (await api.request('document.export')).text;
      else missing = sketch.constraints.filter(isDimension).length;
    }
    if (missing) ui.say(missing === 1 ? t('1 dimension could not be brought along.') : t('{0} dimensions could not be brought along.', missing), true);
    return text;
  }

  /** The curve each new one is a copy of, as far as that matters. */
  private async copies(api: Api, curves: CadCurve[], text: string): Promise<Map<string, string>> {
    this.forget(curves);
    const fresh = curves.filter((c) => !this.seen.has(c.id));
    const sources = [...this.picked.flatMap((id) => this.seen.get(id) ?? []), ...this.seen.values()];
    this.remember(curves);
    if (!fresh.length || !this.layered) return new Map();
    const copies = new Map([...offsetsIn(text, curves), ...copiesIn(text)]), rest = fresh.filter((c) => !copies.has(c.id));
    // What a tool draws is new; what comes without one was copied.
    const { tool, dialog } = await api.request('ui.inspect');
    const copied = [this.tool, tool ?? dialog?.command ?? null].every((each) => each === null || each === 'sketch.move');
    return copied ? new Map([...copies, ...copiedFrom(rest, sources)]) : copies;
  }

  /** Back into the sketch, should it have been closed. */
  private async edit(): Promise<void> {
    const state = await this.api!.request('document.inspect', { timeline: false, bodies: false });
    if (state.active_sketch === null) await this.api!.execute('sketch.edit', { sketch: state.sketches[0].id });
  }

  /** Takes over what was drawn since the last time. */
  private async read(): Promise<void> {
    const api = this.api, shown = this.shown;
    if (!api || !shown) return;
    // Replaced from outside since: that is what counts now.
    if (store.activeDocument === shown.id && store.sketch !== shown.sketch) return;
    const now: Revision = await api.request('document.revision');
    if (now.document_id !== this.at?.document_id) {
      // Another file was opened inside it; the sketch comes back.
      ui.say(t('The sketcher only works on the open sketch.'), true);
      this.shown = null;
      await this.load(shown.sketch);
      this.shown = shown;
      return;
    }
    if (now.revision === this.at.revision) return;
    const state = await api.request('document.inspect', { timeline: false, bodies: false });
    const sketch = state.active_sketch ?? state.sketches[0]?.id;
    if (sketch === undefined) return;
    const curves = (await api.execute('sketch.inspect', { sketch })).curves as CadCurve[];
    const { text } = await api.request('document.export');
    this.at = now;
    if (text === shown.sketch.cad?.text) return;
    const drawn = fromCad(curves) ?? { sketch: fromCadDxf((await api.execute('sketch.export_dxf', { sketch })).dxf), ids: new Map<number, string>() };
    const layers = keepLayers(drawn.sketch, drawn.ids, shown.sketch, this.layers, await this.copies(api, curves, text));
    Object.assign(this.layers, layers);
    const next: Sketch = { ...drawn.sketch, cad: { text, ...(Object.keys(layers).length ? { layers } : {}) } };
    if (store.activeDocument === shown.id && store.sketch !== shown.sketch) return;
    this.shown = { id: shown.id, sketch: next };
    store.take(next, shown.id);
  }

  async flush(): Promise<void> {
    if (this.phase === 'ready') await this.inTurn(() => this.read());
  }

  private async poll(): Promise<void> {
    if (this.polling || this.phase !== 'ready' || ui.tab !== 'sketch' || !this.active || document.hidden) return;
    this.polling = true;
    try {
      const { open, undo } = await this.inTurn(async () => {
        await this.read();
        return this.lookAround();
      });
      // One Undo too many closes it as well; that is no wish to go on.
      if (!open && undo > 0) await this.leave();
      else if (!open) await this.inTurn(() => this.edit());
    } catch (error) { this.fail(error); } finally { this.polling = false; }
  }

  /** "Finish sketch" in the sketcher is the way on to Setup; with nothing to
   *  cut yet, or while a sheet is drawn, it stays open. */
  private async leave(): Promise<void> {
    if (!ui.sheetSketch && hasCut(store.sketch)) {
      try { await toSetup(); return; } catch (error) { ui.say(explain(error), true); }
    }
    await this.inTurn(() => this.edit());
  }
}

export const cad = new CadSession();
