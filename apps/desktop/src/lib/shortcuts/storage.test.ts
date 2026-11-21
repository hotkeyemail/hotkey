import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

let calls: string[] = [];
let saveFails = false;
let savedResponse: unknown = null;
let saveArgs: unknown = null;
const healthyFile = { problem: null, ignoredKeys: [] };
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: { config: unknown }) => {
    calls.push(command);
    if (command === "save_shortcuts") {
      saveArgs = args;
    }
    if (command === "save_shortcuts" && saveFails) {
      throw { kind: "writeFailed" };
    }
    if (command === "save_shortcuts") {
      return savedResponse ?? { config: structuredClone(args?.config), file: healthyFile };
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
  savedResponse = null;
});

test("an acknowledged save becomes the cached configuration without another read", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);
  const next = { ...structuredClone(defaults), singleKeys: !defaults.singleKeys };

  await new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate({
    config: next,
    baseline: structuredClone(defaults),
    removals: [],
  });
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

  const save = new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate({
    config: structuredClone(defaults),
    baseline: structuredClone(defaults),
    removals: [],
  });

  await expect(save).rejects.toThrow("Shortcut settings could not be saved.");
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)?.config).toEqual(defaults);
});

test("the cache uses the merged shortcut state returned by Rust", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);
  const submitted = { ...structuredClone(defaults), singleKeys: false };
  const merged = structuredClone(submitted);
  merged.overrides.gmail.reply = ["r"];
  savedResponse = { config: merged, file: healthyFile };
  await new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate({
    config: submitted,
    baseline: structuredClone(defaults),
    removals: [],
  });
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)?.config).toEqual(merged);
  expect(submitted.overrides.gmail.reply).toBeUndefined();
});

test("a save names the configuration the draft was edited from and the removals", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(shortcutConfigQuery);
  const baseline = structuredClone(defaults);
  const config = { ...structuredClone(defaults), singleKeys: false };
  const removals = [{ preset: "gmail", command: "reply" }] as const;

  await new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate({
    config,
    baseline,
    removals: [...removals],
  });

  expect(saveArgs).toEqual({ config, baseline, removals });
});
