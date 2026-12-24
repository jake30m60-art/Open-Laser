import { describe, expect, it } from 'vitest';
import { keepsMenu, wheelZoom } from './touch';

/** An element inside a text field, or not. */
const element = (inText: boolean) => ({ closest: (selector: string) => (inText && selector.includes('input') ? {} : null) }) as unknown as EventTarget;

describe('held finger', () => {
  it('keeps the menu only in text fields', () => {
    expect(keepsMenu(element(false))).toBe(false);
    expect(keepsMenu(element(true))).toBe(true);
    expect(keepsMenu(null)).toBe(false);
    expect(keepsMenu({} as EventTarget)).toBe(false);
  });
});

describe('two fingers on a touchpad', () => {
  it('zoom by sliding, and follow the fingers by spreading', () => {
    const slide = (deltaY: number) => wheelZoom({ deltaY, ctrlKey: false }), spread = (deltaY: number) => wheelZoom({ deltaY, ctrlKey: true });
    expect(slide(-8)).toBeGreaterThan(1);
    expect(slide(8) * slide(-8)).toBeCloseTo(1);
    // The browser reports a spread by half as 100 times its logarithm.
    expect(spread(-100 * Math.log(1.5))).toBeCloseTo(1.5);
  });
});
