import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { describePreferencesError } from "../error";
import {
  commands,
  type PreferencesState_Serialize as PreferencesState,
  type SecondsRange,
  type Preferences_Serialize as StoredPreferences,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * The preferences Rust has stored, with the limits it enforces on engine settings.
 *
 * Rust owns the values and decides what is valid. This cache holds the active
 * snapshot: an edit is shown at once and then confirmed or rolled back by Rust.
 */
export type Preferences = StoredPreferences;
export type Theme = Preferences["theme"];

export const preferencesQuery = queryOptions({
  queryKey: ["preferences"],
  queryFn: () => commands.loadPreferences(),
  // Only a save changes them, and a save updates the cache.
  staleTime: Number.POSITIVE_INFINITY,
});

/** Facts about this build: its version, and whether it is a debug build. */
export const appInfoQuery = queryOptions({
  queryKey: ["app-info"],
  queryFn: () => commands.appInfo(),
  // A property of the installed build; it cannot change while the app runs.
  staleTime: Number.POSITIVE_INFINITY,
});

/** Whether developer surfaces (metrics, sync inspector, devtools) may be shown. */
export function useDebugBuild(): boolean {
  const info = useQuery(appInfoQuery);
  return info.data?.debugBuild ?? false;
}

const savePreferencesKey = ["save-preferences"] as const;

/**
 * Reads Rust's state back once the last pending save is done. A save still waiting will
 * change what Rust holds, so a read now could return a snapshot that predates it and
 * replace the newer optimistic value in the cache.
 */
function refreshWhenIdle(queryClient: QueryClient) {
  // The finishing save counts itself, so more than one means another is waiting.
  if (queryClient.isMutating({ mutationKey: savePreferencesKey }) > 1) {
    return undefined;
  }
  return queryClient.invalidateQueries({
    queryKey: preferencesQuery.queryKey,
    refetchType: "all",
  });
}

/** A save: the preferences to store and the ones they were edited from. */
export type PreferenceSave = { preferences: Preferences; baseline: Preferences };

export function savePreferencesMutation(
  queryClient: QueryClient,
): MutationOptions<void, Error, PreferenceSave> {
  return {
    mutationKey: savePreferencesKey,
    // Saves reach Rust in the order they were made, so an older edit never lands after a newer one.
    scope: { id: "preferences" },
    mutationFn: async ({ preferences, baseline }) => {
      await readCommand(commands.savePreferences(preferences, baseline), describePreferencesError);
    },
    onMutate: async ({ preferences }) => {
      await queryClient.cancelQueries({ queryKey: preferencesQuery.queryKey });
      // Show the choice immediately; Rust confirms or the error handler restores its value.
      queryClient.setQueryData(preferencesQuery.queryKey, (state?: PreferencesState) =>
        state ? { ...state, values: preferences } : state,
      );
    },
    // Rust can merge an outside edit into the saved value; publish that state too.
    onSuccess: () => refreshWhenIdle(queryClient),
    // Re-read even with no component watching, so the cache returns to what Rust stored.
    onError: () => refreshWhenIdle(queryClient),
  };
}

export function useSavePreferences() {
  const queryClient = useQueryClient();
  return useMutation(savePreferencesMutation(queryClient));
}

/**
 * Applies a change on top of the latest cached preferences, so rapid edits compose. The
 * cached preferences are also the baseline: Rust writes only what differs from them, so a
 * save never reverts a setting it did not change, such as one edited outside the app.
 */
export function updatePreferences(
  queryClient: QueryClient,
  save: (save: PreferenceSave) => void,
  change: Partial<Preferences>,
): void {
  const current = queryClient.getQueryData(preferencesQuery.queryKey);
  if (current) {
    const preferences = { ...current.values, ...change };
    // Show the choice in the cache now, not when the save starts: an edit made in the same
    // task must build on it, or restoring a value would look unchanged against an older
    // baseline and Rust would keep the first edit.
    queryClient.setQueryData(preferencesQuery.queryKey, { ...current, values: preferences });
    save({ preferences, baseline: current.values });
  }
}

/** The "Off", "30 seconds", "5 minutes" wording for a whole number of seconds. */
export function describeSeconds(seconds: number): string {
  if (seconds === 0) {
    return "Off";
  }
  if (seconds % 60 === 0) {
    const minutes = seconds / 60;
    return minutes === 1 ? "1 minute" : `${minutes} minutes`;
  }
  return seconds === 1 ? "1 second" : `${seconds} seconds`;
}

export type SecondsOption = { value: number; label: string };

/**
 * The preset choices Rust accepts. The saved value is always listed, so a value saved
 * by an earlier version is shown rather than silently replaced.
 */
export function secondsOptions(
  presets: readonly number[],
  limits: SecondsRange,
  saved: number,
): SecondsOption[] {
  const values = new Set(presets.filter((value) => value >= limits.min && value <= limits.max));
  values.add(saved);
  return [...values]
    .sort((first, second) => first - second)
    .map((value) => ({ value, label: describeSeconds(value) }));
}

/** Preset choices offered in Settings; Rust's limits remove any it would refuse. */
export const undoWindowPresets = [0, 5, 10, 20, 30, 60] as const;
export const pollIntervalPresets = [15, 30, 60, 120, 300, 900] as const;
export const recheckIntervalPresets = [15, 30, 60, 120, 300, 900] as const;
export const draftDelayPresets = [1, 2, 5, 10, 30, 60] as const;

/** Puts the stored choices on the document, where the stylesheet and motion helper read them. */
export function applyPreferencesToDocument(
  preferences: Pick<Preferences, "theme" | "compact" | "animations">,
  root: Pick<HTMLElement, "classList" | "dataset">,
): void {
  root.classList.toggle("dark", preferences.theme === "dark");
  root.classList.toggle("light", preferences.theme === "light");
  root.dataset.density = preferences.compact ? "compact" : "comfortable";
  root.dataset.motion = preferences.animations ? "on" : "off";
}
