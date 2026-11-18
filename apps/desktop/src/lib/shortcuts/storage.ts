import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeShortcutError } from "../error";
import { commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";
import type { Config } from "./core";

/**
 * The shortcut configuration Rust has stored: `null` until one is saved.
 * The cached value is the active configuration; editors keep their own buffer
 * until a save is acknowledged.
 */
export const shortcutConfigQuery = queryOptions({
  queryKey: ["shortcuts"],
  queryFn: () => readCommand(commands.loadShortcuts(), describeShortcutError),
  // Only a save changes it, and a successful save replaces the cached value.
  staleTime: Number.POSITIVE_INFINITY,
});

export function saveShortcutsMutation(
  queryClient: QueryClient,
): MutationOptions<void, Error, Config> {
  return {
    mutationFn: async (config) => {
      await readCommand(commands.saveShortcuts(config), describeShortcutError);
    },
    onSuccess: (_result, config) => {
      // Rust stores what was sent; clone so later edits to the buffer cannot leak in.
      queryClient.setQueryData(shortcutConfigQuery.queryKey, structuredClone(config));
    },
  };
}

export function useSaveShortcuts() {
  const queryClient = useQueryClient();
  return useMutation(saveShortcutsMutation(queryClient));
}
