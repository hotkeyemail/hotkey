import { expect, test } from "bun:test";
import { scrollRowIntoView } from "./scroll";

test("a visible selection cancels the previous keyboard scroll", () => {
  const originalRequest = globalThis.requestAnimationFrame;
  const originalCancel = globalThis.cancelAnimationFrame;
  const frames = new Map<number, FrameRequestCallback>();
  let nextFrame = 0;

  globalThis.requestAnimationFrame = (callback) => {
    frames.set(++nextFrame, callback);
    return nextFrame;
  };
  globalThis.cancelAnimationFrame = (frame) => {
    frames.delete(frame);
  };

  const list = {
    scrollTop: 0,
    clientHeight: 300,
    getBoundingClientRect: () => ({ top: 0 }),
  } as HTMLElement;
  const below = { getBoundingClientRect: () => ({ top: 330, height: 30 }) } as HTMLElement;
  const visible = { getBoundingClientRect: () => ({ top: 100, height: 30 }) } as HTMLElement;

  try {
    scrollRowIntoView(list, below, true);
    expect(frames.size).toBe(1);

    scrollRowIntoView(list, visible, true);
    expect(frames.size).toBe(0);
    expect(list.scrollTop).toBe(0);
  } finally {
    globalThis.requestAnimationFrame = originalRequest;
    globalThis.cancelAnimationFrame = originalCancel;
  }
});
