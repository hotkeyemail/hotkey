import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

let calls: string[] = [];
let saveFails = false;
const healthyFile = { problem: null, ignoredKeys: [] };
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string) => {
    calls.push(command);
    if (command === "save_shortcuts" && saveFails) {
      throw { kind: "writeFailed" };
    }
    if (command === "load_shortcuts") {
      const { defaults } = await import("./core");
      return { config: structuredClone(defaults), file: healthyFile };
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
  const cached = queryClient.getQueryData(shortcutConfigQuery.queryKey);
  expect(cached?.config.singleKeys).toBe(!defaults.singleKeys);
  expect(cached?.file).toEqual(healthyFile);
});

test("a failed save leaves the active configuration unchanged", async () => {
  saveFails = true;
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);

  const save = new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate(
    structuredClone(defaults),
  );

  await expect(save).rejects.toThrow("Shortcut settings could not be saved.");
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)?.config).toEqual(defaults);
});
