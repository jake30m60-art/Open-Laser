import { expect, test } from 'vitest';
import type { DraftView } from '../api';
import { cutLength } from './cut-length';

const draft = (passes: number | undefined, cut: number | null) => ({
  features: { passes }, preview: { length_mm: 1200 }, compiled: cut === null ? null : { usage: { cut } },
}) as unknown as DraftView;

test('one pass shows the length of the drawing', () => expect(cutLength(draft(undefined, 1199))).toBe(1200));
test('several passes show what the laser really cuts', () => expect(cutLength(draft(3, 3600))).toBe(3600));
test('the drawing stands in until the program is worked out', () => expect(cutLength(draft(3, null))).toBe(1200));
