import { expect, spyOn, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { ActionId } from "../../../lib/shortcuts";
import type { Action } from "../../shortcuts/helpers/command-runtime";
import * as shortcutActions from "../../shortcuts/hooks/use-shortcut-actions";
import { useDraftListNavigation } from "./use-draft-list-navigation";

type DraftNavigation = ReturnType<typeof useDraftListNavigation>;

type HarnessProps = {
  order: readonly string[];
  onNavigation: (navigation: DraftNavigation) => void;
};

function Harness({ order, onNavigation }: HarnessProps) {
  onNavigation(useDraftListNavigation(order, null, () => {}));
  return null;
}

function renderNavigation(
  order: readonly string[],
  onNavigation: (navigation: DraftNavigation) => void = () => {},
) {
  const actions = new Map<ActionId, Action>();
  const registration = spyOn(shortcutActions, "useShortcutActions").mockImplementation(
    (entries) => {
      for (const [id, action] of entries) {
        actions.set(id, action);
      }
    },
  );
  try {
    renderToStaticMarkup(<Harness order={order} onNavigation={onNavigation} />);
  } finally {
    registration.mockRestore();
  }
  return actions;
}

test("going to the top of Drafts focuses the first draft and scrolls the list up", () => {
  const originals = { css: globalThis.CSS, document: globalThis.document };
  const originalWindow = globalThis.window;
  const originalRequest = globalThis.requestAnimationFrame;
  const originalCancel = globalThis.cancelAnimationFrame;
  const frames: FrameRequestCallback[] = [];
  globalThis.requestAnimationFrame = (frame) => frames.push(frame);
  globalThis.cancelAnimationFrame = () => {};
  const queried: string[] = [];
  let focused = 0;
  const list = {
    scrollTop: 240,
    clientHeight: 300,
    getBoundingClientRect: () => ({ top: 0 }),
  };
  const row = {
    closest: () => list,
    focus: () => {
      focused += 1;
    },
    getBoundingClientRect: () => ({ top: -list.scrollTop, height: 30 }),
  };
  globalThis.CSS = { escape: (value: string) => value } as typeof CSS;
  globalThis.document = {
    documentElement: { dataset: {} },
    querySelector: (selector: string) => {
      queried.push(selector);
      return selector === ".inbox-list" ? list : row;
    },
  } as unknown as Document;
  globalThis.window = { matchMedia: () => ({ matches: false }) } as unknown as typeof window;

  try {
    const listTop = renderNavigation(["first", "second"]).get("listTop");
    expect(listTop?.unavailable).toBeUndefined();

    listTop?.run();

    expect(queried).toContain('[data-draft-id="first"]');
    expect(focused).toBe(1);
    expect(list.scrollTop).toBe(0);
    const positions: number[] = [];
    for (let frame = frames.shift(); frame; frame = frames.shift()) {
      frame(performance.now() + 50);
      positions.push(list.scrollTop);
    }
    expect(positions.every((position) => position <= 0)).toBe(true);
  } finally {
    globalThis.CSS = originals.css;
    globalThis.document = originals.document;
    globalThis.window = originalWindow;
    globalThis.requestAnimationFrame = originalRequest;
    globalThis.cancelAnimationFrame = originalCancel;
  }
});

test("choosing a draft with the pointer stops a keyboard scroll in progress", () => {
  const originalDocument = globalThis.document;
  const originalCss = globalThis.CSS;
  const originalWindow = globalThis.window;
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
  const list = { scrollTop: 0, clientHeight: 300, getBoundingClientRect: () => ({ top: 0 }) };
  const row = {
    closest: () => list,
    focus: () => {},
    getBoundingClientRect: () => ({ top: 330, height: 30 }),
  };
  globalThis.CSS = { escape: (value: string) => value } as typeof CSS;
  globalThis.document = {
    documentElement: { dataset: {} },
    querySelector: () => row,
  } as unknown as Document;
  globalThis.window = { matchMedia: () => ({ matches: false }) } as unknown as typeof window;

  try {
    const rendered: DraftNavigation[] = [];
    const actions = renderNavigation(["first", "second"], (navigation) => {
      rendered.push(navigation);
    });
    actions.get("next")?.run();
    expect(frames.size).toBe(1);

    rendered.at(-1)?.choose("first", { extend: false, toggle: false });

    expect(frames.size).toBe(0);
  } finally {
    globalThis.CSS = originalCss;
    globalThis.document = originalDocument;
    globalThis.window = originalWindow;
    globalThis.requestAnimationFrame = originalRequest;
    globalThis.cancelAnimationFrame = originalCancel;
  }
});

test("Drafts offers every list command and explains why an empty list cannot move", () => {
  const actions = renderNavigation([]);

  for (const id of [
    "listTop",
    "next",
    "previous",
    "first",
    "last",
    "extendNext",
    "extendPrevious",
    "toggleSelect",
    "selectAll",
  ] as const) {
    expect(actions.get(id)?.unavailable).toBe("There are no drafts.");
  }
  expect(actions.get("selectAll")?.title).toBe("Select all drafts");
});

type PendingDiscardProbe = {
  cursors: (string | undefined)[];
  clearRequestedBeforeMoving: () => void;
};

function PendingDiscard({ probe }: { probe: PendingDiscardProbe }) {
  const navigation = useDraftListNavigation(["first", "second"], null, () => {});
  const step = probe.cursors.push(navigation.cursor);
  if (step === 1) {
    probe.clearRequestedBeforeMoving = navigation.clear;
    navigation.focus("second");
  } else if (step === 2) {
    probe.clearRequestedBeforeMoving();
  }
  return null;
}

test("a discard that finishes after the cursor moved leaves the cursor on the new draft", () => {
  const probe: PendingDiscardProbe = { cursors: [], clearRequestedBeforeMoving: () => {} };
  const registration = spyOn(shortcutActions, "useShortcutActions").mockImplementation(() => {});

  try {
    renderToStaticMarkup(<PendingDiscard probe={probe} />);
  } finally {
    registration.mockRestore();
  }

  expect(probe.cursors).toEqual(["first", "second", "second"]);
});
