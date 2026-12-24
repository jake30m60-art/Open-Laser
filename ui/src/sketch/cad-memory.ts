// Whenever its view moves, the parametric sketcher draws from fresh graphics
// buffers and leaves the old ones to the browser. That frees them only when
// it next collects garbage, and as it does not see how large they are, it
// waits: moving a large drawing about fills gigabytes within a minute
// (tangency-labs/solidcraft#25996, open in 0.70). OpenLaser's window lets a
// page ask for the collection; a browser does not, and catches up by itself.

type Collect = (how: { type: 'major'; execution: 'async' }) => Promise<void>;
type Page = Window & { gc?: Collect; GPUDevice?: { prototype: { createBuffer(what: { size: number }): unknown } } };

/** So many bytes may lie about. Collecting takes some 10 ms. */
const ENOUGH = 64 * 1024 * 1024;

/** Has the buffers `frame` no longer draws from freed as they add up. */
export function freeOldBuffers(frame: Window): void {
  const page = frame as Page;
  const device = page.GPUDevice?.prototype;
  if (!device || !page.gc) return;
  const create = device.createBuffer;
  let made = 0, busy = false;
  device.createBuffer = function (what) {
    made += what.size;
    if (made > ENOUGH && !busy) {
      made = 0;
      busy = true;
      void Promise.resolve(page.gc!({ type: 'major', execution: 'async' })).finally(() => { busy = false; });
    }
    return create.call(this, what);
  };
}
