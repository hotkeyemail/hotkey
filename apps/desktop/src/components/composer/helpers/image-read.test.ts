import { expect, mock, test } from "bun:test";
import { ComposerImageRead } from "./image-read";

test("blocks a draft flush until its image read finishes", async () => {
  const tracker = new ComposerImageRead();
  const save = mock(async () => true);
  tracker.set(2, true);
  tracker.set(1, false);

  expect(await tracker.flush(2, save)).toBe(false);
  expect(save).not.toHaveBeenCalled();

  tracker.set(2, false);
  expect(await tracker.flush(2, save)).toBe(true);
  expect(save).toHaveBeenCalledTimes(1);
});

test("refuses readiness when a read starts while the draft is saving", async () => {
  const tracker = new ComposerImageRead();
  const save = Promise.withResolvers<boolean>();
  const ready = tracker.flush(2, () => save.promise);
  tracker.set(2, true);
  save.resolve(true);

  expect(await ready).toBe(false);
});
