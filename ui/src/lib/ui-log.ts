/**
 * The operator log: which view was open, what was pressed, which messages
 * and questions the screen showed and how they were answered, and any
 * crash, sent every few seconds into the server log beside what the
 * machine did. Only names of buttons, views and fixed choices are kept,
 * never what was typed into a field. It never gets in the way: a report
 * that cannot be sent is dropped.
 */
import { deviceName, pageId } from './identity';

export type UiEvent = { at: number; kind: string; text: string };

const queue: UiEvent[] = [];
/** Kept at most while the server cannot be reached. */
const MAX_QUEUED = 300;
const PER_REPORT = 100;
let timer: ReturnType<typeof setTimeout> | null = null;
let last = '';

const oneLine = (text: string, limit = 120) => text.replace(/\s+/g, ' ').trim().slice(0, limit);

/** Notes one event; the same event twice in a row is kept once. */
export function logUi(kind: string, text: string): void {
  const line = oneLine(text, 300);
  if (!line || `${kind}|${line}` === last) return;
  last = `${kind}|${line}`;
  queue.push({ at: Math.round(performance.now()), kind, text: line });
  if (queue.length > MAX_QUEUED) queue.splice(0, queue.length - MAX_QUEUED);
  timer ??= setTimeout(() => { void flush(); }, 3000);
}

async function flush(keepalive = false): Promise<void> {
  timer = null;
  if (!queue.length) return;
  const events = queue.splice(0, PER_REPORT);
  try {
    await fetch('/api/ui-log', {
      method: 'POST',
      keepalive,
      headers: { 'content-type': 'application/json', 'x-openlaser-client': pageId, 'x-openlaser-name': deviceName() },
      body: JSON.stringify({ events }),
    });
  } catch {
    // Lost: the log must never stand in the way of using the machine.
  }
  if (queue.length) timer ??= setTimeout(() => { void flush(); }, 3000);
}

/** What a control is called on screen: its label, else its text. */
export function controlName(el: Element): string {
  const named = el.getAttribute('aria-label') || el.getAttribute('title');
  if (named) return oneLine(named);
  if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement) {
    const label = el.labels?.[0]?.textContent ?? el.closest('label, .field')?.querySelector('.lbl, span')?.textContent ?? el.name;
    return oneLine(label ?? '');
  }
  return oneLine(el.textContent ?? '');
}

/** The dialog or sheet a control is in, by its heading. */
function placeOf(el: Element): string {
  const box = el.closest('[role="dialog"], .modal, dialog');
  const heading = box?.querySelector('h1, h2, h3, header strong');
  return heading ? `${oneLine(heading.textContent ?? '', 60)}: ` : '';
}

const CONTROLS = 'button, [role="button"], a[href], summary, [role="tab"], [role="menuitem"]';

/** Starts listening; returns the function that stops it. */
export function startUiLog(): () => void {
  const press = (e: Event) => {
    const el = e.target instanceof Element ? e.target.closest(CONTROLS) : null;
    if (!el || (el as HTMLButtonElement).disabled) return;
    const name = controlName(el);
    if (name) logUi('press', placeOf(el) + name);
  };
  // Switches and lists say what they were set to; text fields say nothing.
  const change = (e: Event) => {
    const el = e.target;
    if (el instanceof HTMLInputElement && (el.type === 'checkbox' || el.type === 'radio')) {
      logUi('press', `${placeOf(el)}${controlName(el)}: ${el.checked ? 'an' : 'aus'}`);
    } else if (el instanceof HTMLSelectElement) {
      logUi('press', `${placeOf(el)}${controlName(el)}: ${oneLine(el.selectedOptions[0]?.textContent ?? '')}`);
    }
  };
  const crash = (e: ErrorEvent) => {
    // The browser's harmless layout notice, not a fault.
    if (e.message?.startsWith('ResizeObserver loop')) return;
    logUi('crash', `${e.message} (${e.filename?.split('/').pop() ?? ''}:${e.lineno})`);
  };
  const rejected = (e: PromiseRejectionEvent) => logUi('crash', e.reason instanceof Error ? e.reason.message : String(e.reason));
  const leave = () => { void flush(true); };
  document.addEventListener('click', press, true);
  document.addEventListener('change', change, true);
  window.addEventListener('error', crash);
  window.addEventListener('unhandledrejection', rejected);
  window.addEventListener('pagehide', leave);
  logUi('view', 'Seite geöffnet');
  return () => {
    document.removeEventListener('click', press, true);
    document.removeEventListener('change', change, true);
    window.removeEventListener('error', crash);
    window.removeEventListener('unhandledrejection', rejected);
    window.removeEventListener('pagehide', leave);
  };
}
