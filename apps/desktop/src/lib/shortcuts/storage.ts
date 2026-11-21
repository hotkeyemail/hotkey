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
  type ShortcutsState_Serialize as ShortcutsState,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";
import type { Config } from "./core";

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
): MutationOptions<ShortcutsState, Error, Config> {
  return {
    mutationFn: (config) => readCommand(commands.saveShortcuts(config), describeShortcutError),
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
