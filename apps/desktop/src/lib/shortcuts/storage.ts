import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeShortcutError } from "../error";
import {
  commands,
  type ShortcutCommandId,
  type ShortcutPreset,
  type ShortcutsState_Serialize as ShortcutsState,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";
import type { Config } from "./core";

export type ShortcutOverrideRemoval = {
  preset: ShortcutPreset;
  command: ShortcutCommandId;
};

export type ShortcutSave = {
  config: Config;
  /** The configuration `config` was edited from; only what differs from it is written. */
  baseline: Config;
  removals: ShortcutOverrideRemoval[];
};

/**
 * The shortcut configuration Rust is using, with the health of the file it came from.
 * The cached configuration is the active one; editors keep their own buffer until a
 * save is acknowledged.
 */
export const shortcutConfigQuery = queryOptions({
  queryKey: ["shortcuts"],
  queryFn: () => commands.loadShortcuts(),
  // Only a save changes it, and a successful save replaces the cached value.
  staleTime: Number.POSITIVE_INFINITY,
});

export function saveShortcutsMutation(
  queryClient: QueryClient,
): MutationOptions<ShortcutsState, Error, ShortcutSave> {
  return {
    mutationFn: ({ config, baseline, removals }) =>
      readCommand(commands.saveShortcuts(config, baseline, removals), describeShortcutError),
    onSuccess: (state) => {
      // Rust may have merged outside edits; publish its acknowledged state.
      queryClient.setQueryData(shortcutConfigQuery.queryKey, structuredClone(state));
    },
  };
}

export function useSaveShortcuts() {
  const queryClient = useQueryClient();
  return useMutation(saveShortcutsMutation(queryClient));
}
