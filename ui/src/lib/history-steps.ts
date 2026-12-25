/**
 * Undo and Redo pressed again while the press before is still worked out.
 *
 * The server takes one edit at a time and checks it against the revision the
 * page knows, so a third press in a row used to be refused; a job with large
 * engraved areas takes seconds for each. Presses made meanwhile wait, take
 * each other back, and go together as one request.
 */
export class HistorySteps {
  /** Not sent yet; below zero goes back. */
  private waiting = 0;
  private flight: Promise<void> | null = null;

  constructor(private send: (back: boolean, count: number) => Promise<unknown>) {}

  press(back: boolean): Promise<void> {
    this.waiting += back ? -1 : 1;
    this.flight ??= this.run().finally(() => { this.flight = null; });
    return this.flight;
  }

  private async run(): Promise<void> {
    while (this.waiting) {
      const steps = this.waiting;
      this.waiting = 0;
      try {
        await this.send(steps < 0, Math.abs(steps));
      } catch (error) {
        this.waiting = 0;
        throw error;
      }
    }
  }
}
