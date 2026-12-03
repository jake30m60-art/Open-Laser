// The bend relief values, shared by the Prepare panel and the sketch tool and
// kept between sessions: what is set in one is offered in the other.
import { bendDefaults, type BendOptions } from './bend-relief';

const KEY = 'ol-bend';

function load(): BendOptions {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const saved = JSON.parse(raw) as Partial<BendOptions>;
      const base = bendDefaults(typeof saved.thickness === 'number' ? saved.thickness : 2);
      return { ...base, ...Object.fromEntries(Object.entries(saved).filter(([k, v]) => k in base && typeof v === typeof base[k as keyof BendOptions])) };
    }
  } catch { /* no storage, or an old value: start from the defaults */ }
  return bendDefaults(2);
}

class BendSettings {
  value = $state<BendOptions>(load());
  /** Keeps new values; a changed thickness brings the webs, hooks and length that suit it. */
  set(change: Partial<BendOptions>): void {
    const next = change.thickness !== undefined && change.thickness !== this.value.thickness
      ? { ...bendDefaults(change.thickness), margin: this.value.margin, slot: this.value.slot, hookAngle: this.value.hookAngle, truss: this.value.truss, ...change }
      : { ...this.value, ...change };
    this.value = next;
    try { localStorage.setItem(KEY, JSON.stringify(next)); } catch { /* private mode */ }
  }
  reset(): void { this.set(bendDefaults(this.value.thickness)); }
}

export const bendSettings = new BendSettings();
