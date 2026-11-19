import { type QueryClient, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import { type AccountStatus, commands, type SyncSnapshot } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * What synchronization is doing for an account, and the person's controls over it.
 *
 * Rust owns the state: the status (activity, last pass, failure) arrives with the
 * account status, and the snapshot (coverage, stored count, paused) comes from the
 * engine. This module only turns those answers into words.
 */

/** How the snapshot is keyed under its account, so mail changes invalidate it too. */
const SYNC_KEY_SEGMENT = "sync";

export function syncSnapshotQuery(accountId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), SYNC_KEY_SEGMENT],
    queryFn: () => readCommand(commands.syncSnapshot(accountId), describeCommandError),
    // Mail changes and account status updates invalidate it; staleness alone never refetches.
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/** Re-reads every account's snapshot, after the status changed. */
export function invalidateSyncSnapshots(queryClient: QueryClient): Promise<void> {
  return queryClient.invalidateQueries({
    predicate: (query) => query.queryKey[0] === "mail" && query.queryKey[2] === SYNC_KEY_SEGMENT,
  });
}

/** Asks Rust's worker to check for mail now. It answers once the request is recorded. */
export function useSyncNow() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (accountId: number) =>
      readCommand(commands.syncAccountNow(accountId), describeCommandError),
    onSettled: () => invalidateSyncSnapshots(queryClient),
  });
}

export function useSetDownloadsPaused() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ accountId, paused }: { accountId: number; paused: boolean }) =>
      readCommand(commands.setDownloadsPaused(accountId, paused), describeCommandError),
    onSettled: () => invalidateSyncSnapshots(queryClient),
  });
}

export type SyncPhase = "error" | "needsSignIn" | "offline" | "paused" | "syncing" | "upToDate";

export type SyncDescription = {
  phase: SyncPhase;
  /** One short line for the sidebar. */
  label: string;
};

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** "just now", "5 min ago", "3 h ago", or the date for anything older. */
export function describeElapsed(completedAt: string, now: number): string {
  const elapsed = now - Number(completedAt);
  if (!Number.isFinite(elapsed) || elapsed < MINUTE) {
    return "just now";
  }
  if (elapsed < HOUR) {
    return `${Math.floor(elapsed / MINUTE)} min ago`;
  }
  if (elapsed < 24 * HOUR) {
    return `${Math.floor(elapsed / HOUR)} h ago`;
  }
  return new Date(Number(completedAt)).toLocaleDateString();
}

/**
 * The one line the sidebar shows. Failures outrank everything, then a pause the person
 * chose, then work in progress; otherwise the time of the last completed pass.
 */
export function describeSync(
  status: AccountStatus,
  snapshot: SyncSnapshot | undefined,
  now: number,
): SyncDescription {
  if (status.authentication === "reconnectRequired") {
    return { phase: "needsSignIn", label: "Sign in again to sync" };
  }
  if (status.authentication !== "authenticated") {
    return { phase: "needsSignIn", label: "Not syncing: account disconnected" };
  }
  if (status.syncFailed) {
    return { phase: "error", label: "Sync stopped" };
  }
  if (status.connection === "offline") {
    return { phase: "offline", label: "Can't reach Gmail · retrying" };
  }
  if (snapshot?.downloadsPaused) {
    return { phase: "paused", label: "Downloads paused" };
  }
  if (status.syncActivity === "downloadingOlderMail") {
    return { phase: "syncing", label: "Downloading older mail…" };
  }
  const lastSyncedAt = status.lastSyncedAt;
  const idle = status.syncActivity === "waitingForNextCheck" || !status.syncActivity;
  if (lastSyncedAt && idle) {
    return { phase: "upToDate", label: `Up to date · ${describeElapsed(lastSyncedAt, now)}` };
  }
  return { phase: "syncing", label: "Syncing…" };
}

/**
 * Whether the first download is still running, so the person knows their mailbox is not
 * complete yet. Older history that is still downloading afterwards is not "first sync":
 * recent mail is already there.
 */
export function isFirstSync(status: AccountStatus, snapshot: SyncSnapshot | undefined): boolean {
  if (status.authentication !== "authenticated" || status.syncFailed || !snapshot) {
    return false;
  }
  return snapshot.coverage === "notStarted" || snapshot.coverage === "recentHeaders";
}

/** The banner's progress line. A count, never a percentage: Gmail does not say how many remain. */
export function describeFirstSync(snapshot: SyncSnapshot): string {
  const count = snapshot.storedMessages;
  if (snapshot.downloadsPaused) {
    return `Downloading is paused. ${count.toLocaleString()} messages are on this device so far.`;
  }
  if (count === 0) {
    return "Looking for your most recent mail…";
  }
  return `${count.toLocaleString()} messages downloaded so far`;
}
