import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

const storedValues = {
  version: 1,
  theme: "system",
  compact: false,
  animations: true,
  performanceMetrics: false,
  syncInspector: false,
  remoteImages: true,
  remoteStyles: true,
  senderLogos: true,
  mailNotifications: false,
  automaticUpdateDownloads: true,
  sidebarLayout: "accounts",
  collapsedAccounts: [] as number[],
  undoWindowSeconds: 10,
  pollIntervalSeconds: 60,
  uncertainRecheckSeconds: 60,
  draftPushDelaySeconds: 5,
  lastViewedAccountId: null,
};
const state = {
  values: storedValues,
  limits: {
    undoWindow: { min: 0, max: 60 },
    pollInterval: { min: 15, max: 3600 },
    uncertainRecheckInterval: { min: 15, max: 3600 },
    draftPushDelay: { min: 1, max: 300 },
  },
};

let calls: string[] = [];
let saveFails = false;
let loadedState = structuredClone(state);
let loadRequest: (() => Promise<typeof state>) | null = null;
let saveRequest: (() => Promise<void>) | null = null;

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}
const tauriCore = await import("@tauri-apps/api/core");
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: { preferences: typeof storedValues }) => {
    calls.push(command);
    if (command === "save_preferences" && saveFails) {
      throw { kind: "writeFailed" };
    }
    if (command === "save_preferences" && args) {
      await saveRequest?.();
      loadedState = { ...state, values: { ...args.preferences, pollIntervalSeconds: 300 } };
    }
    return command === "load_preferences" ? (loadRequest?.() ?? loadedState) : null;
  },
}));
const { createQueryClient } = await import("../query");
const {
  applyPreferencesToDocument,
  describeSeconds,
  pollIntervalPresets,
  preferencesQuery,
  savePreferencesMutation,
  secondsOptions,
  undoWindowPresets,
  updatePreferences,
} = await import("./index");

beforeEach(() => {
  calls = [];
  saveFails = false;
  loadedState = structuredClone(state);
  loadRequest = null;
  saveRequest = null;
});

test("an edit shows immediately and Rust's acknowledgement keeps it", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  const observer = new MutationObserver(queryClient, savePreferencesMutation(queryClient));

  const started = deferred<void>();
  const acknowledged = deferred<void>();
  saveRequest = async () => {
    started.resolve();
    await acknowledged.promise;
  };
  const saving = observer.mutate({
    preferences: { ...storedValues, theme: "dark" },
    baseline: storedValues,
  });
  await started.promise;
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.theme).toBe("dark");
  acknowledged.resolve();
  await saving;

  expect(calls).toEqual(["load_preferences", "save_preferences", "load_preferences"]);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.pollIntervalSeconds).toBe(300);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.theme).toBe("dark");
});

test("a newer optimistic edit survives an earlier save's delayed refetch", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  const loading = deferred<void>();
  const oldReload = deferred<typeof state>();
  loadRequest = async () => {
    loading.resolve();
    return oldReload.promise;
  };
  const first = new MutationObserver(queryClient, savePreferencesMutation(queryClient)).mutate({
    preferences: { ...storedValues, theme: "dark" },
    baseline: storedValues,
  });
  await loading.promise;
  const staleState = structuredClone(loadedState);
  const saving = deferred<void>();
  const acknowledged = deferred<void>();
  saveRequest = async () => {
    saving.resolve();
    await acknowledged.promise;
  };
  const second = new MutationObserver(queryClient, savePreferencesMutation(queryClient)).mutate({
    preferences: { ...storedValues, theme: "dark", compact: true },
    baseline: storedValues,
  });
  await saving.promise;
  oldReload.resolve(staleState);
  await first;
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(true);
  loadRequest = null;
  saveRequest = null;
  acknowledged.resolve();
  await second;
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(true);
});

test("saves reach Rust in order and only the last one reads its state back", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  const started = deferred<void>();
  const release = deferred<void>();
  saveRequest = async () => {
    started.resolve();
    await release.promise;
  };
  const first = new MutationObserver(queryClient, savePreferencesMutation(queryClient)).mutate({
    preferences: { ...storedValues, theme: "dark" },
    baseline: storedValues,
  });
  await started.promise;
  saveRequest = null;

  const second = new MutationObserver(queryClient, savePreferencesMutation(queryClient)).mutate({
    preferences: { ...storedValues, theme: "dark", compact: true },
    baseline: storedValues,
  });
  // The edit is visible at once even though its save waits for the first one.
  await new Promise((done) => setTimeout(done, 0));
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(true);
  release.resolve();
  await first;
  // No read between the two saves: it could return a snapshot older than the second.
  expect(calls.filter((call) => call === "load_preferences")).toHaveLength(1);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(true);
  await second;

  expect(calls).toEqual([
    "load_preferences",
    "save_preferences",
    "save_preferences",
    "load_preferences",
  ]);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(true);
});

test("a failed save is rolled back by asking Rust for what it actually stored", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  saveFails = true;
  const observer = new MutationObserver(queryClient, savePreferencesMutation(queryClient));

  await expect(
    observer.mutate({
      preferences: { ...storedValues, compact: true },
      baseline: storedValues,
    }),
  ).rejects.toThrow("could not be saved");

  expect(calls).toEqual(["load_preferences", "save_preferences", "load_preferences"]);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.compact).toBe(false);
});

test("consecutive edits build on the latest cached preferences", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  const saved: unknown[] = [];

  updatePreferences(queryClient, (next) => saved.push(next), { theme: "light" });
  queryClient.setQueryData(preferencesQuery.queryKey, {
    ...state,
    values: { ...storedValues, theme: "light" },
  });
  updatePreferences(queryClient, (next) => saved.push(next), { compact: true });

  // Each save names the preferences it was edited from, so Rust writes only the difference.
  expect(saved).toEqual([
    { preferences: { ...storedValues, theme: "light" }, baseline: storedValues },
    {
      preferences: { ...storedValues, theme: "light", compact: true },
      baseline: { ...storedValues, theme: "light" },
    },
  ]);
});

test("edits made in the same task each build on the one before, even when one restores a value", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(preferencesQuery);
  const saved: unknown[] = [];

  updatePreferences(queryClient, (next) => saved.push(next), { theme: "dark" });
  updatePreferences(queryClient, (next) => saved.push(next), { theme: "system" });

  // The second save is measured against the first's choice, so Rust sees the change back.
  expect(saved).toEqual([
    { preferences: { ...storedValues, theme: "dark" }, baseline: storedValues },
    {
      preferences: { ...storedValues, theme: "system" },
      baseline: { ...storedValues, theme: "dark" },
    },
  ]);
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.theme).toBe("system");
});

test("durations are described in the largest whole unit", () => {
  expect(describeSeconds(0)).toBe("Off");
  expect(describeSeconds(1)).toBe("1 second");
  expect(describeSeconds(30)).toBe("30 seconds");
  expect(describeSeconds(60)).toBe("1 minute");
  expect(describeSeconds(300)).toBe("5 minutes");
  expect(describeSeconds(90)).toBe("90 seconds");
});

test("offered durations never exceed the limits Rust reports", () => {
  const undo = secondsOptions(undoWindowPresets, { min: 0, max: 20 }, 10);
  expect(undo.map((option) => option.value)).toEqual([0, 5, 10, 20]);

  const polling = secondsOptions(pollIntervalPresets, { min: 30, max: 120 }, 60);
  expect(polling.map((option) => option.value)).toEqual([30, 60, 120]);
});

test("a saved value that is not a preset is still listed so it is not silently replaced", () => {
  const options = secondsOptions(undoWindowPresets, { min: 0, max: 60 }, 45);
  expect(options.map((option) => option.value)).toEqual([0, 5, 10, 20, 30, 45, 60]);
  expect(options.find((option) => option.value === 45)?.label).toBe("45 seconds");
});

test("the stored theme, density and motion are applied to the document root", () => {
  const classes = new Set<string>();
  const root = {
    classList: {
      toggle: (name: string, force?: boolean) => {
        if (force) {
          classes.add(name);
        } else {
          classes.delete(name);
        }
        return force ?? false;
      },
    },
    dataset: {} as DOMStringMap,
  };

  applyPreferencesToDocument({ theme: "dark", compact: true, animations: false }, root);
  expect([...classes]).toEqual(["dark"]);
  expect(root.dataset).toEqual({ density: "compact", motion: "off" });

  applyPreferencesToDocument({ theme: "system", compact: false, animations: true }, root);
  expect([...classes]).toEqual([]);
  expect(root.dataset).toEqual({ density: "comfortable", motion: "on" });
});
