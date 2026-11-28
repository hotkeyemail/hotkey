import { expect, spyOn, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { ActionId } from "../../../lib/shortcuts";
import type { Action } from "../../shortcuts/context";
import * as shortcutActions from "../../shortcuts/hooks/use-shortcut-actions";
import { useDraftListNavigation } from "./use-draft-list-navigation";

type HarnessProps = { order: readonly string[]; list: HTMLUListElement };

function Harness({ order, list }: HarnessProps) {
  useDraftListNavigation(order, null, () => {}).listRef.current = list;
  return null;
}

function renderNavigation(order: readonly string[], list: HTMLUListElement) {
  const actions = new Map<ActionId, Action>();
  const registration = spyOn(shortcutActions, "useShortcutActions").mockImplementation(
    (entries) => {
      for (const [id, action] of entries) {
        actions.set(id, action);
      }
    },
  );
  try {
    renderToStaticMarkup(<Harness order={order} list={list} />);
  } finally {
    registration.mockRestore();
  }
  return actions;
}

test("going to the top of Drafts focuses the first draft and scrolls the list up", () => {
  const originalCss = globalThis.CSS;
  globalThis.CSS = { escape: (value: string) => value } as typeof CSS;
  const focused: string[] = [];
  const list = {
    scrollTop: 240,
    querySelector: (selector: string) => ({ focus: () => focused.push(selector) }),
  } as unknown as HTMLUListElement;

  try {
    const listTop = renderNavigation(["first", "second"], list).get("listTop");
    expect(listTop?.unavailable).toBeUndefined();

    listTop?.run();

    expect(focused).toEqual(['[data-draft-id="first"]']);
    expect(list.scrollTop).toBe(0);
  } finally {
    globalThis.CSS = originalCss;
  }
});

test("an empty Drafts list explains why it has no top to go to", () => {
  const actions = renderNavigation([], {} as HTMLUListElement);

  expect(actions.get("listTop")?.unavailable).toBe("There are no drafts.");
});
