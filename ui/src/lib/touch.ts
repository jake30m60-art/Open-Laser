// What a held finger may still do, and what two fingers do to a drawing.

const TEXT = 'input, textarea, [contenteditable]:not([contenteditable="false"])';

/** Whether the browser's right-click menu may open on `target`: in text
 *  fields, for paste, and nowhere else. */
export const keepsMenu = (target: EventTarget | null): boolean =>
  typeof (target as Element | null)?.closest === 'function' && !!(target as Element).closest(TEXT);

/** How much larger a turn of the wheel shows a drawing. Two fingers sliding on
 *  a touchpad turn it as well; two fingers spreading or closing arrive as small
 *  turns with the control key, and the drawing follows them. */
export const wheelZoom = (e: Pick<WheelEvent, 'deltaY' | 'ctrlKey'>): number => Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015));
