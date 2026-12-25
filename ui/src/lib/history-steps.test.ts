import { describe, expect, it } from 'vitest';
import { HistorySteps } from './history-steps';

/** A server that answers each request only when told to. */
function slow() {
  const asked: [string, number][] = [];
  const answers: { ok: () => void; no: (why: string) => void }[] = [];
  const steps = new HistorySteps((back, count) => new Promise<void>((resolve, reject) => {
    asked.push([back ? 'undo' : 'redo', count]);
    answers.push({ ok: resolve, no: (why) => reject(new Error(why)) });
  }));
  const settle = async () => { for (let i = 0; i < 5; i += 1) await Promise.resolve(); };
  return { asked, answers, steps, settle };
}

describe('HistorySteps', () => {
  it('sends a single press at once', async () => {
    const { asked, answers, steps } = slow();
    const done = steps.press(true);
    expect(asked).toEqual([['undo', 1]]);
    answers[0]!.ok();
    await done;
    expect(asked).toHaveLength(1);
  });

  it('sends the presses made meanwhile together', async () => {
    const { asked, answers, steps, settle } = slow();
    const done = steps.press(true);
    void steps.press(true);
    void steps.press(true);
    void steps.press(true);
    expect(asked).toEqual([['undo', 1]]);
    answers[0]!.ok();
    await settle();
    expect(asked).toEqual([['undo', 1], ['undo', 3]]);
    answers[1]!.ok();
    await done;
  });

  it('drops presses that take each other back', async () => {
    const { asked, answers, steps } = slow();
    const done = steps.press(true);
    void steps.press(true);
    void steps.press(false);
    answers[0]!.ok();
    await done;
    expect(asked).toEqual([['undo', 1]]);
  });

  it('goes the way the presses add up to', async () => {
    const { asked, answers, steps, settle } = slow();
    const done = steps.press(true);
    void steps.press(false);
    void steps.press(false);
    void steps.press(true);
    void steps.press(false);
    answers[0]!.ok();
    await settle();
    expect(asked).toEqual([['undo', 1], ['redo', 2]]);
    answers[1]!.ok();
    await done;
  });

  it('forgets what waited behind a refusal and works again afterwards', async () => {
    const { asked, answers, steps } = slow();
    const refused = steps.press(true);
    void steps.press(true).catch(() => undefined);
    answers[0]!.no('a section of this sheet is already cut');
    await expect(refused).rejects.toThrow('already cut');
    expect(asked).toHaveLength(1);
    const again = steps.press(false);
    expect(asked).toEqual([['undo', 1], ['redo', 1]]);
    answers[1]!.ok();
    await again;
  });
});
