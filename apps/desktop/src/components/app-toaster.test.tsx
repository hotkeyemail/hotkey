import { expect, test } from "bun:test";
import { toastActionButton } from "@hotkey/ui";

function renderableChildren(label: string | undefined): unknown[] {
  const element = toastActionButton("Z")({ children: label });
  const { children } = element.props as { children: unknown[] };
  return children.filter(Boolean);
}

test("a toast without an action label gives its button nothing to render", () => {
  expect(renderableChildren(undefined)).toEqual([]);
});

test("a labeled action keeps its label and key hint", () => {
  expect(renderableChildren("Undo")).toHaveLength(2);
});
