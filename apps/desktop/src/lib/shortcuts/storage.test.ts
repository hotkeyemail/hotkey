import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

let calls: string[] = [];
let saveFails = false;
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string) => {
    calls.push(command);
    if (command === "save_shortcuts" && saveFails) {
      throw { kind: "writeFailed" };
    }
    return null;
  },
}));
const { createQueryClient } = await import("../query");
const { defaults } = await import("./core");
const { saveShortcutsMutation, shortcutConfigQuery } = await import("./storage");

beforeEach(() => {
  calls = [];
  saveFails = false;
});

test("an acknowledged save becomes the cached configuration without another read", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);
  const next = { ...structuredClone(defaults), singleKeys: !defaults.singleKeys };

  await new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate(next);
  next.singleKeys = defaults.singleKeys;

  expect(calls).toEqual(["load_shortcuts", "save_shortcuts"]);
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)?.singleKeys).toBe(
    !defaults.singleKeys,
  );
});

test("a failed save leaves the active configuration unchanged", async () => {
  saveFails = true;
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);

  const save = new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate(
    structuredClone(defaults),
  );

  await expect(save).rejects.toThrow("Shortcut settings could not be saved.");
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)).toBeNull();
});
