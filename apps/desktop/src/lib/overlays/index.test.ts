import { expect, test } from "bun:test";
import { createOverlays, dialogOf } from ".";

type TestPage = { kind: "choose" } | { kind: "name"; target: string };

const choose: TestPage = { kind: "choose" };
const name: TestPage = { kind: "name", target: "first" };

test("going back leaves one page at a time and closes from the first", () => {
  const overlays = createOverlays<TestPage>();
  overlays.open({ kind: "palette", pages: ["commands"] });
  overlays.addPage(choose);
  overlays.addPage(name);

  overlays.back();
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: ["commands", choose] });
  overlays.back();
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: ["commands"] });
  overlays.back();
  expect(overlays.snapshot()).toBeNull();
});

test("a page opened with no palette showing closes when going back", () => {
  const overlays = createOverlays<TestPage>();
  overlays.addPage(choose);
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [choose] });

  overlays.back();
  expect(overlays.snapshot()).toBeNull();
});

test("a page opened from the icon picker does not lead back to it or to the commands", () => {
  const overlays = createOverlays<TestPage>();
  overlays.open({ kind: "accountIcon", accountId: 1 });
  overlays.addPage(choose);
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [choose] });
});

test("finishing the page on top closes the palette with the pages below it", () => {
  const overlays = createOverlays<TestPage>();
  overlays.open({ kind: "palette", pages: ["commands"] });
  overlays.addPage(name);
  overlays.finish(name);
  expect(overlays.snapshot()).toBeNull();
});

test("a page that finishes late does not close the page or overlay showing by then", () => {
  const overlays = createOverlays<TestPage>();
  overlays.addPage(choose);
  overlays.addPage(name);
  overlays.back();
  overlays.finish(name);
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [choose] });

  overlays.addPage({ ...name });
  overlays.finish(name);
  expect(overlays.snapshot()).toMatchObject({ pages: [choose, name] });

  overlays.open({ kind: "shortcutHelp" });
  overlays.finish(name);
  expect(overlays.snapshot()).toEqual({ kind: "shortcutHelp" });
});

test("an icon picker that finishes late does not close the one opened after it", () => {
  const overlays = createOverlays<TestPage>();
  const first = { kind: "accountIcon", accountId: 1 } as const;
  const second = { kind: "accountIcon", accountId: 1 } as const;
  overlays.open(first);
  overlays.open(second);
  overlays.finish(first);
  expect(overlays.snapshot()).toBe(second);
  overlays.finish(second);
  expect(overlays.snapshot()).toBeNull();
});

test("nothing but its own finish closes an overlay while a change runs", async () => {
  const overlays = createOverlays<TestPage>();
  const change = Promise.withResolvers<void>();
  overlays.open({ kind: "palette", pages: ["commands"] });
  overlays.addPage(name);
  const showing = overlays.snapshot();
  const held = overlays.holdOpen(async () => {
    await change.promise;
    overlays.finish(name);
  });

  overlays.back();
  overlays.close();
  overlays.open({ kind: "shortcutHelp" });
  expect(overlays.snapshot()).toBe(showing);

  change.resolve();
  await held;
  expect(overlays.snapshot()).toBeNull();
});

test("no page covers a running change, and pages open again once it settles", async () => {
  const overlays = createOverlays<TestPage>();
  const change = Promise.withResolvers<void>();
  overlays.addPage(name);
  const held = overlays.holdOpen(() => change.promise);

  overlays.addPage(choose);
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [name] });

  change.resolve();
  await held;
  overlays.addPage(choose);
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [name, choose] });
});

test("closing works again after a change fails", async () => {
  const overlays = createOverlays<TestPage>();
  overlays.addPage(choose);
  const failed = overlays.holdOpen(() => Promise.reject(new Error("refused")));
  await expect(failed).rejects.toThrow("refused");
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [choose] });

  overlays.close();
  expect(overlays.snapshot()).toBeNull();
});

test("a second change during the first is not started", async () => {
  const overlays = createOverlays<TestPage>();
  const change = Promise.withResolvers<void>();
  const started: string[] = [];
  overlays.addPage(name);
  const first = overlays.holdOpen(() => {
    started.push("first");
    return change.promise;
  });
  await overlays.holdOpen(async () => {
    started.push("second");
  });
  overlays.close();
  expect(overlays.snapshot()).not.toBeNull();

  change.resolve();
  await first;
  expect(started).toEqual(["first"]);
});

test("the palette counts as open while the icon picker shows", () => {
  const overlays = createOverlays<TestPage>();
  expect(dialogOf(overlays.snapshot())).toBeNull();
  overlays.open({ kind: "accountIcon", accountId: 1 });
  expect(dialogOf(overlays.snapshot())).toBe("palette");
  overlays.open({ kind: "connectAccount" });
  expect(dialogOf(overlays.snapshot())).toBe("connectAccount");
});
