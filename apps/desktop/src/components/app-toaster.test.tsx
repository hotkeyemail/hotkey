import { expect, test } from "bun:test";
import { ToastCard, toastActionButton } from "@hotkey/ui";
import { renderToStaticMarkup } from "react-dom/server";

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

test("a configuration warning preserves its recovery action and full detail", () => {
  const detail = `Unknown setting: ${"long-setting-name".repeat(30)}`;
  const markup = renderToStaticMarkup(
    <ToastCard
      role="alert"
      tone="warning"
      title="Settings could not be loaded"
      actions={<button type="button">Reset to defaults</button>}
    >
      <p>{detail}</p>
      <p>/synthetic/config.toml</p>
    </ToastCard>,
  );
  expect(markup).toContain('role="alert"');
  expect(markup).toContain('data-tone="warning"');
  expect(markup).toContain(detail);
  expect(markup).toContain("/synthetic/config.toml");
  expect(markup).toContain("Reset to defaults");
});
