import { expect, spyOn, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { ActionId } from "../../../lib/shortcuts";
import type { Action } from "../../shortcuts/context";
import * as shortcutActions from "../../shortcuts/hooks/use-shortcut-actions";
import { useDraftListNavigation } from "./use-draft-list-navigation";

type HarnessProps = { order: readonly string[] };

function Harness({ order }: HarnessProps) {
  useDraftListNavigation(order, null, () => {});
  return null;
}

function renderNavigation(order: readonly string[]) {
  const actions = new Map<ActionId, Action>();
  const registration = spyOn(shortcutActions, "useShortcutActions").mockImplementation(
    (entries) => {
      for (const [id, action] of entries) {
        actions.set(id, action);
      }
    },
  );
  try {
    renderToStaticMarkup(<Harness order={order} />);
  } finally {
    registration.mockRestore();
  }
  return actions;
}

test("going to the top of Drafts focuses the first draft and scrolls the list up", () => {
  const originals = { css: globalThis.CSS, document: globalThis.document };
  const originalWindow = globalThis.window;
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
    getBoundingClientRect: () => ({ top: 100, height: 30 }),
  };
  globalThis.CSS = { escape: (value: string) => value } as typeof CSS;
  globalThis.document = {
    documentElement: { dataset: { motion: "off" } },
    querySelector: (selector: string) => {
      queried.push(selector);
      return selector === ".inbox-list" ? list : row;
    },
  } as unknown as Document;
  globalThis.window = { matchMedia: () => ({ matches: true }) } as unknown as typeof window;

  try {
    const listTop = renderNavigation(["first", "second"]).get("listTop");
    expect(listTop?.unavailable).toBeUndefined();

    listTop?.run();

    expect(queried[0]).toBe('[data-draft-id="first"]');
    expect(focused).toBe(1);
    expect(list.scrollTop).toBe(0);
  } finally {
    globalThis.CSS = originals.css;
    globalThis.document = originals.document;
    globalThis.window = originalWindow;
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
