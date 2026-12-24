import { describe, expect, it } from 'vitest';
import { HeadHeight, sizeOf } from './head-height.svelte';

const head = (height_mm: number, command = 0, referenced = true) => ({ height_mm, command, referenced, status: 0 });

describe('the height of the head', () => {
  // A cut as an MCC100 reports it: from the top down to the sheet, along it, up and down again.
  it('is up on the way to the first cut, down while it cuts, and up in between', () => {
    const it = new HeadHeight();
    it.see(head(0), 0);
    expect(sizeOf(it.lift)).toBe(1);
    it.see(head(48.9), 600);
    it.see(head(49, 104), 1300);
    it.see(head(52, 104), 1400);
    it.see(head(52.2, 104), 1600);
    expect(it.lift).toBe(0);
    it.see(head(44, 109), 1700);
    expect(it.lift).toBeCloseTo(8.2);
    it.see(head(37.2), 1800);
    expect(it.lift).toBeCloseTo(15);
    expect(sizeOf(it.lift)).toBeGreaterThan(0.7);
    it.see(head(49.2), 2200);
    expect(sizeOf(it.lift)).toBeLessThan(0.3);
  });
  it('does not take a head on its way down for one at the sheet', () => {
    const it = new HeadHeight();
    it.see(head(50, 104), 0);
    it.see(head(50, 104), 200);
    it.see(head(0), 1000);
    it.see(head(10, 104), 2000);
    it.see(head(20, 104), 2100);
    expect(it.lift).toBeCloseTo(30);
  });
  it('stays small over an uneven sheet and without a reference', () => {
    const it = new HeadHeight();
    it.see(head(50, 104), 0);
    it.see(head(50, 104), 200);
    it.see(head(48.8, 104), 250);
    expect(sizeOf(it.lift)).toBe(0);
    it.see(head(0, 0, false), 300);
    expect(sizeOf(it.lift)).toBe(0);
    it.see(undefined, 400);
    expect(it.lift).toBe(0);
  });
});
