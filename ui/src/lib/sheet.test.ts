import { describe, expect, it } from 'vitest';
import type { DraftView } from '../api';
import { sheetOnBed } from './sheet';

const draft = (over: Partial<DraftView>): DraftView => ({
  nesting: { stock: { kind: 'rectangle', bounds: { min: { x: -3, y: -3 }, max: { x: 997, y: 497 } } } },
  sheet_corner: null, sheet_angle_deg: null, ...over,
}) as unknown as DraftView;

describe('where the sheet lies', () => {
  it('moves with the job origin until it has its own, so the parts stay on it', () => {
    expect(sheetOnBed(draft({}), [500, 200])).toEqual([[497, 197], [1497, 197], [1497, 697], [497, 697]]);
    expect(sheetOnBed(draft({}), [0, 0])![0]).toEqual([-3, -3]);
  });
  it('stays at its own origin wherever the job starts', () => {
    expect(sheetOnBed(draft({ sheet_corner: [20, 30] }), [500, 200])![0]).toEqual([20, 30]);
  });
  it('is nothing without a rectangular sheet', () => {
    expect(sheetOnBed(null, [0, 0])).toBeNull();
  });
});
