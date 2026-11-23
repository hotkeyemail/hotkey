import type { QueryClient } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import { commands, type ExpandedFolder } from "../tauri/generated/bindings";
import { settleCommand } from "../tauri/result";

/**
 * Which folders with subfolders the person left open. Rust stores them in the machine state,
 * through its own command so a stale Settings save never undoes them. The cache changes at
 * once; if Rust cannot store the change, it returns to what Rust has.
 */

/** The open folders after opening or closing one (compared ignoring case). */
export function withFolderExpanded(
  folders: readonly ExpandedFolder[],
  accountId: number,
  path: string,
  expanded: boolean,
): ExpandedFolder[] {
  const key = path.toLowerCase();
  const others = folders.filter(
    (folder) => folder.accountId !== accountId || folder.path.toLowerCase() !== key,
  );
  return expanded ? [...others, { accountId, path }] : others;
}

function writeThrough(
  queryClient: QueryClient,
  update: (values: NonNullable<ReturnType<typeof stored>>["values"]) => object,
): void {
  // A refetch still running (after an earlier failed change) would otherwise land after this
  // write and bring back the state from before it.
  void queryClient.cancelQueries({ queryKey: preferencesQuery.queryKey });
  queryClient.setQueryData(preferencesQuery.queryKey, (state) =>
    state ? { ...state, values: { ...state.values, ...update(state.values) } } : state,
  );
}

function stored(queryClient: QueryClient) {
  return queryClient.getQueryData(preferencesQuery.queryKey);
}

function restoreStored(queryClient: QueryClient): Promise<void> {
  return queryClient.invalidateQueries({
    queryKey: preferencesQuery.queryKey,
    refetchType: "all",
  });
}

/** Opens or closes a folder of an account's label tree. */
export function setFolderExpanded(
  queryClient: QueryClient,
  accountId: number,
  path: string,
  expanded: boolean,
): void {
  writeThrough(queryClient, (values) => ({
    expandedFolders: withFolderExpanded(values.expandedFolders ?? [], accountId, path, expanded),
  }));
  void settleCommand(commands.setFolderExpanded(accountId, path, expanded))
    .then((result) => (result.status === "error" ? restoreStored(queryClient) : undefined))
    .catch(() => restoreStored(queryClient));
}
