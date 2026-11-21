import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";
import type { ConfigFileStatus_Serialize as ConfigFileStatus } from "../tauri/generated/bindings";

let calls: string[] = [];
let saveResult: unknown = null;
let reloadResult: unknown = { preferences: null, shortcuts: null };
mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string) => {
    calls.push(command);
    if (command === "reload_config") {
      return reloadResult;
    }
    if (command === "save_shortcuts") {
      return saveResult;
    }
    return null;
  },
}));
const { createQueryClient } = await import("../query");
const { preferencesQuery } = await import("../preferences");
const { saveShortcutsMutation, shortcutConfigQuery } = await import("../shortcuts/storage");
const { describeConfigFile, describeReload, reloadConfig } = await import("./index");

beforeEach(() => {
  calls = [];
  reloadResult = { preferences: null, shortcuts: null };
});

const settingsPath = "/home/a/.config/hotkey/config.toml";
function status(problem: ConfigFileStatus["problem"], ignoredKeys: string[] = []) {
  return { path: settingsPath, problem, ignoredKeys } satisfies ConfigFileStatus;
}

test("a healthy file with nothing unknown in it says nothing", () => {
  expect(describeConfigFile("settings", status(null))).toBeNull();
});

test("keys Hotkey does not know are worth a note but never an error or a reset", () => {
  const report = describeConfigFile("settings", status(null, ["theem", "extra.key"]));
  expect(report).toMatchObject({ severity: "info", canReset: false, name: "config.toml" });
  expect(report?.detail).toContain("theem, extra.key");
});

test("a syntax error names the file and the line and offers a reset", () => {
  const report = describeConfigFile("settings", status({ kind: "syntax", line: 12 }));
  expect(report).toMatchObject({ severity: "error", canReset: true, path: settingsPath });
  expect(report?.headline).toBe("config.toml has a syntax error");
  expect(report?.detail).toContain("Look near line 12");
  expect(report?.detail).toContain("default settings");
});

test("an invalid value names its key and line, or just the line, and shortcuts say shortcuts", () => {
  const withKey = describeConfigFile(
    "settings",
    status({ kind: "invalidValue", key: "pollIntervalSeconds", line: 3 }),
  );
  expect(withKey?.detail).toContain('"pollIntervalSeconds" on line 3 is not accepted');
  const wrongKind = describeConfigFile("shortcuts", {
    ...status({ kind: "invalidValue", key: null, line: 2 }),
    path: "/x/shortcuts.toml",
  });
  expect(wrongKind?.detail).toContain("A value on line 2 is the wrong kind");
  expect(wrongKind?.detail).toContain("default shortcuts");
});

test("an unreadable, oversized or misencoded file can be reset, an uncreated one cannot", () => {
  for (const kind of ["unreadable", "tooLarge", "notUtf8"] as const) {
    expect(describeConfigFile("settings", status({ kind }))?.canReset).toBe(true);
  }
  const uncreated = describeConfigFile("settings", status({ kind: "notCreated" }));
  expect(uncreated).toMatchObject({ severity: "info", canReset: false });
});

test("a Windows path still gives the file name", () => {
  const report = describeConfigFile("shortcuts", {
    ...status({ kind: "tooLarge" }),
    path: "C:\\Users\\a\\AppData\\Roaming\\hotkey\\shortcuts.toml",
  });
  expect(report?.name).toBe("shortcuts.toml");
});

test("the reload message names the files that changed", () => {
  expect(describeReload(["config.toml"])).toBe("Reloaded config.toml from disk.");
  expect(describeReload(["config.toml", "shortcuts.toml"])).toBe(
    "Reloaded config.toml and shortcuts.toml from disk.",
  );
});

test("nothing changed means no message and an untouched cache", async () => {
  const queryClient = createQueryClient();
  const message = await reloadConfig(queryClient);
  expect(message).toBeNull();
  expect(calls).toEqual(["reload_config"]);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)).toBeUndefined();
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)).toBeUndefined();
});

test("a changed file replaces its cached state and is named in the message", async () => {
  const changed = {
    values: { version: 1, theme: "dark" },
    limits: {},
    file: { path: settingsPath, problem: null, ignoredKeys: [] },
  };
  reloadResult = { preferences: changed, shortcuts: null };
  const queryClient = createQueryClient();
  queryClient.setQueryData(shortcutConfigQuery.queryKey, { config: "kept", file: {} });

  const message = await reloadConfig(queryClient);

  expect(message).toBe("Reloaded config.toml from disk.");
  expect(queryClient.getQueryData(preferencesQuery.queryKey)).toEqual(changed);
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)).toEqual({
    config: "kept",
    file: {},
  });
});

test("a delayed reload cannot overwrite an acknowledged shortcut save", async () => {
  const { defaults } = await import("../shortcuts/core");
  const oldState = { config: structuredClone(defaults), file: status(null) };
  const savedState = { ...oldState, config: { ...structuredClone(defaults), singleKeys: false } };
  const queryClient = createQueryClient();
  queryClient.setQueryData(shortcutConfigQuery.queryKey, oldState);
  let release!: (value: unknown) => void;
  reloadResult = new Promise((resolve) => {
    release = resolve;
  });
  const pendingReload = reloadConfig(queryClient);
  saveResult = savedState;
  await new MutationObserver(queryClient, saveShortcutsMutation(queryClient)).mutate({
    config: savedState.config,
    baseline: oldState.config,
    removals: [],
  });
  release({ preferences: null, shortcuts: oldState });
  expect(await pendingReload).toBeNull();
  expect(queryClient.getQueryData(shortcutConfigQuery.queryKey)).toEqual(savedState);
});
