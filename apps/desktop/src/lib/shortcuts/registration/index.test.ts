import { expect, test } from "bun:test";
import { metadataChanged } from "./index";

test("a new title or fallback key is a change", () => {
  expect(metadataChanged({ title: "Mark as read" }, { title: "Mark as unread" })).toBe(true);
  expect(metadataChanged({ title: "Star" }, {})).toBe(true);
  expect(
    metadataChanged(
      { title: "Mark as read", fallbackShortcut: "markRead" },
      { title: "Mark as read", fallbackShortcut: "markUnread" },
    ),
  ).toBe(true);
});

test("registering again with the same metadata is not a change", () => {
  const metadata = { title: "Mark as read", fallbackShortcut: "markRead" } as const;
  expect(metadataChanged(metadata, { ...metadata })).toBe(false);
  expect(metadataChanged(undefined, {})).toBe(false);
});

test("a first registration with a title is a change", () => {
  expect(metadataChanged(undefined, { title: "Star" })).toBe(true);
});
