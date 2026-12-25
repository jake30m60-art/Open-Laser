import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({
  pendingDrafts: vi.fn(), openRetained: vi.fn(), openParts: vi.fn(), openJob: vi.fn(), changeSections: vi.fn(),
}));
vi.mock('../api/client', () => ({ api }));
const ui = vi.hoisted(() => ({ choose: vi.fn(), say: vi.fn() }));
vi.mock('../stores/ui.svelte', () => ({ ui }));

import type { PendingDraft } from '../api';
import { openInSetup, sheetLeft } from './open-job';

const draft = (over: Partial<PendingDraft>): PendingDraft =>
  ({ key: 'draft-1', name: 'Panel', parts: ['a'], job: null, can_save: true, sheet: null, problem: null, updated: 1, ...over });

beforeEach(() => {
  for (const f of [...Object.values(api), ...Object.values(ui)]) f.mockReset();
  api.openJob.mockResolvedValue({ edited: false });
});

describe('opening a part or job in Setup', () => {
  it('finds the sheet under way of exactly these parts or this job', () => {
    const sheet = draft({ sheet: [1, 3] });
    expect(sheetLeft([draft({ key: 'draft-0' }), sheet], { parts: ['a'] })).toBe(sheet);
    expect(sheetLeft([sheet], { parts: ['a', 'b'] })).toBeUndefined();
    expect(sheetLeft([sheet], { job: 'a' })).toBeUndefined();
    const job = draft({ key: 'job-j', job: 'j', sheet: [1, 2] });
    expect(sheetLeft([job], { job: 'j' })).toBe(job);
    expect(sheetLeft([job], { parts: ['a'] })).toBeUndefined();
  });

  it('opens without a question when no sheet is under way', async () => {
    api.pendingDrafts.mockResolvedValue([draft({})]);
    expect(await openInSetup({ parts: ['a'] })).toBe(true);
    expect(api.openParts).toHaveBeenCalledWith(['a']);
    expect(ui.choose).not.toHaveBeenCalled();
  });

  it('goes on with a sheet cut in part, or begins a new one with its setup', async () => {
    api.pendingDrafts.mockResolvedValue([draft({ sheet: [1, 3] })]);
    ui.choose.mockResolvedValueOnce('confirm').mockResolvedValueOnce('other').mockResolvedValueOnce(null);
    expect(await openInSetup({ parts: ['a'] })).toBe(true);
    expect(api.openRetained).toHaveBeenLastCalledWith('draft-1');
    expect(api.changeSections).not.toHaveBeenCalled();
    expect(await openInSetup({ parts: ['a'] })).toBe(true);
    expect(api.changeSections).toHaveBeenCalledWith({ kind: 'restart' });
    expect(await openInSetup({ parts: ['a'] })).toBe(false);
    expect(api.openRetained).toHaveBeenCalledTimes(2);
    expect(api.openParts).not.toHaveBeenCalled();
  });

  it('opens a saved job as saved for a new sheet, and as left for the one under way', async () => {
    api.pendingDrafts.mockResolvedValue([draft({ key: 'job-j', job: 'j', sheet: [2, 3] })]);
    ui.choose.mockResolvedValueOnce('confirm').mockResolvedValueOnce('other');
    await openInSetup({ job: 'j' });
    expect(api.openJob).toHaveBeenLastCalledWith('j', true);
    api.openJob.mockResolvedValue({ edited: true });
    await openInSetup({ job: 'j' });
    expect(api.openJob).toHaveBeenLastCalledWith('j');
    expect(ui.say).toHaveBeenCalledOnce();
  });
});
