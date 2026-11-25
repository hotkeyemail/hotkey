import { useMutation, useQueryClient } from "@tanstack/react-query";
import { describeConfigFileError } from "../../../lib/error";
import { preferencesQuery } from "../../../lib/preferences";
import { shortcutConfigQuery } from "../../../lib/shortcuts/storage";
import { type ConfigFileKind, commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Replaces a file Hotkey cannot use with the default one, keeping a `.bak` copy. */
export function useResetConfigFile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (kind: ConfigFileKind) => {
      await readCommand(commands.resetConfigFile(kind), describeConfigFileError);
    },
    // Re-read even with no component watching, so the cache returns to what Rust holds.
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: preferencesQuery.queryKey, refetchType: "all" }),
        queryClient.invalidateQueries({
          queryKey: shortcutConfigQuery.queryKey,
          refetchType: "all",
        }),
      ]),
  });
}
