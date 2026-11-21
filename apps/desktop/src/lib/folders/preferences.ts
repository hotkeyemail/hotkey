import type { QueryClient } from "@tanstack/react-query";
import { preferencesQuery } from "../preferences";
import {
  commands,
  type ExpandedFolder,
  type LabelVisibility,
  type LabelVisibilityChange_Serialize,
} from "../tauri/generated/bindings";
import { settleCommand } from "../tauri/result";

/**
 * Which labels the person shows or hides, and which folders of the label tree they left open.
 *
 * Rust stores both in the preferences, each through its own command so a stale Settings save
 * never undoes them. The cache changes at once; if Rust cannot store the change, it returns to
 * what Rust has.
 */

/** The choices after applying changes for one account, sorted like Rust's list. */
export function withLabelChoices(
  choices: readonly LabelVisibility[],
  accountId: number,
  changes: readonly LabelVisibilityChange_Serialize[],
): LabelVisibility[] {
  const changed = new Set(changes.map((change) => change.mailboxId));
  const kept = choices.filter(
    (choice) => choice.accountId !== accountId || !changed.has(choice.mailboxId),
  );
  const added = changes.flatMap((change) =>
    change.shown === null ? [] : [{ accountId, mailboxId: change.mailboxId, shown: change.shown }],
  );
  return [...kept, ...added].sort(
    (first, second) => first.accountId - second.accountId || first.mailboxId - second.mailboxId,
  );
}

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

/** Shows or hides labels of an account; `shown: null` returns one to the default rule. */
export function setLabelVisibility(
  queryClient: QueryClient,
  accountId: number,
  changes: readonly LabelVisibilityChange_Serialize[],
): void {
  writeThrough(queryClient, (values) => ({
    labelVisibility: withLabelChoices(values.labelVisibility ?? [], accountId, changes),
  }));
  void settleCommand(commands.setLabelVisibility(accountId, [...changes]))
    .then((result) => (result.status === "error" ? restoreStored(queryClient) : undefined))
    .catch(() => restoreStored(queryClient));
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
