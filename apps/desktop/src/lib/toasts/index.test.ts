import { expect, test } from "bun:test";
import { appToasts } from "./index";

test("the dismiss command takes the newest toast it may close", () => {
  appToasts.add({ id: "undo", data: { isUndoOfferOpen: () => true } });
  appToasts.add({ id: "send", data: { icon: "info" } });
  appToasts.add({ id: "sequence", data: { keyHint: true } });

  expect(appToasts.keyTarget(true)).toBe("send");
  appToasts.close("send");
  expect(appToasts.keyTarget(true)).toBe("undo");
  expect(appToasts.keyTarget(false)).toBeUndefined();

  appToasts.close("undo");
  appToasts.close("sequence");
  expect(appToasts.keyTarget(true)).toBeUndefined();
});

test("updating an open toast keeps its place in the stack", () => {
  appToasts.add({ id: "first" });
  appToasts.add({ id: "second" });
  appToasts.add({ id: "first", title: "Updated" });

  expect(appToasts.keyTarget(true)).toBe("second");

  appToasts.close("first");
  appToasts.close("second");
});
