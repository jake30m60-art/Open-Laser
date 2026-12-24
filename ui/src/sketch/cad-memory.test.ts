import { describe, expect, it, vi } from 'vitest';
import { freeOldBuffers } from './cad-memory';

const MB = 1024 * 1024;

/** A page with a graphics card, and what it was asked to do. */
function page(gc?: () => Promise<void>) {
  const made: number[] = [];
  class GPUDevice { createBuffer({ size }: { size: number }) { made.push(size); return { size }; } }
  const collect = gc && vi.fn(gc);
  return { frame: { GPUDevice, gc: collect } as unknown as Window, device: new GPUDevice(), made, collect };
}

describe('graphics buffers of the parametric sketcher', () => {
  it('has the old ones freed once enough have added up', async () => {
    let done = (): void => {};
    const { frame, device, made, collect } = page(() => new Promise((ready) => { done = ready; }));
    freeOldBuffers(frame);
    for (let i = 0; i < 16; i++) device.createBuffer({ size: 4 * MB });
    expect(collect).not.toHaveBeenCalled();
    expect(device.createBuffer({ size: 4 * MB })).toEqual({ size: 4 * MB });
    expect(collect).toHaveBeenCalledOnce();
    // One at a time, however much is drawn meanwhile.
    for (let i = 0; i < 40; i++) device.createBuffer({ size: 4 * MB });
    expect(collect).toHaveBeenCalledOnce();
    done();
    await new Promise((next) => setTimeout(next));
    device.createBuffer({ size: 4 * MB });
    expect(collect).toHaveBeenCalledTimes(2);
    expect(made).toHaveLength(58);
  });

  it('leaves a browser that takes no such wish as it is', () => {
    const { frame, device } = page();
    const { createBuffer } = device;
    freeOldBuffers(frame);
    expect(device.createBuffer).toBe(createBuffer);
  });
});
