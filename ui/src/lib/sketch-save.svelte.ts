// What the sketch page does with the open sketch as a whole, whichever
// sketcher drew it: cut it, save it among the parts, download it.
import { t } from '../i18n/index';
import { ui } from '../stores/ui.svelte';
import { toDxf } from '../sketch/dxf';
import { sketchStore as store } from '../sketch/store.svelte';
import { explain } from './format';
import { osk } from './osk.svelte';
import { dxfName, freePartName, partNamed, savedPart, saveSketchAsPart } from './sketch-cut.svelte';
import type { PartView } from '../api';

class SketchSave {
  busy = $state(false);

  /** One at a time; what goes wrong is said. */
  async run(action: () => Promise<unknown>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try { await action(); } catch (reason) { ui.say(explain(reason), true); } finally { this.busy = false; }
  }

  /** Saves it among the parts: over the part it belongs to or as a copy; one
   *  still called "New sketch" is asked for its name. */
  asPart(): void {
    const saved = savedPart();
    if (saved) void this.over(saved);
    else if (store.name.startsWith(t('New sketch'))) this.ask(t('Name of the part'), store.name);
    else this.under(store.name);
  }

  private ask(title: string, suggested: string): void {
    osk.text(title, suggested, (name) => { if (name.trim()) this.under(name.trim()); });
  }

  private under(name: string): void {
    const taken = partNamed(name);
    if (taken) { void this.over(taken); return; }
    if (name !== store.name) store.rename(name);
    void this.run(() => saveSketchAsPart(name));
  }

  private async over(part: PartView): Promise<void> {
    const answer = await ui.choose({
      title: t('Overwrite the saved part?'),
      body: t('“{0}” is already saved. A copy leaves it as it is.', part.name),
      confirm: t('Overwrite'), other: t('Save as a copy'),
    });
    if (answer === 'confirm') void this.run(() => saveSketchAsPart(part.name, part));
    else if (answer === 'other') this.ask(t('Name of the copy'), freePartName(t('{0} copy', part.name)));
  }

  rename(): void { osk.text(t('Sketch name'), store.name, (v) => store.rename(v)); }

  async download(): Promise<void> {
    await store.flush();
    const url = URL.createObjectURL(new Blob([toDxf(store.sketch)], { type: 'application/dxf' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = dxfName(store.name);
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
}

export const sketchSave = new SketchSave();
