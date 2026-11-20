import { type QueryClient, queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import {
  type AccountStatus,
  commands,
  type SyncActivity,
  type SyncSnapshot,
} from "../tauri/generated/bindings";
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

/** What the account icon shows: the account's own mark at rest, or the reason it is not. */
export type SyncIndicatorState = "idle" | "working" | "offline" | "error";

export type SyncIndicator = {
  state: SyncIndicatorState;
  /** A short sentence that changes only when the state does, for assistive technology. */
  summary: string;
  /** The tooltip's fuller sentence, which may carry progress or the time of the last pass. */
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

const activityLabel = {
  checkingMailboxes: "Checking folders and labels",
  checkingForChanges: "Looking for new mail and changes",
  downloadingInbox: "Downloading the first batch of Inbox mail",
  reconcilingMailbox: "Comparing saved mail with Gmail",
  downloadingRecentHeaders: "Fetching senders and subjects for recent mail",
  downloadingBodies: "Downloading full message text",
  downloadingOlderMail: "Downloading older message details",
  waitingForNextCheck: "Waiting for the next mail check",
  downloadsPaused: "Background downloads paused",
} satisfies Record<SyncActivity, string>;

function indicator(state: SyncIndicatorState, summary: string, label = summary): SyncIndicator {
  return { state, summary, label };
}

/**
 * Where one account's synchronization stands, for its icon in the sidebar. Failures outrank
 * everything, then a pause the person chose, then work in progress; otherwise the time of the
 * last completed pass. `statusUnavailable` says reading the status itself failed.
 */
export function describeAccountSync(
  status: AccountStatus | undefined,
  snapshot: SyncSnapshot | undefined,
  now: number,
  statusUnavailable = false,
): SyncIndicator {
  if (!status) {
    return statusUnavailable
      ? indicator("error", "Sync status unavailable")
      : indicator("idle", "Reading sync status…");
  }
  switch (status.authentication) {
    case "disconnected":
      return indicator("offline", "Disconnected", "Disconnected. Saved mail is available.");
    case "connecting":
      return indicator("offline", "Signing in", "Waiting for Google sign-in");
    case "reconnectRequired":
      return indicator(
        "error",
        "Sign-in needed",
        "Google needs you to sign in again. Reconnect in Accounts settings.",
      );
    case "credentialsUnavailable":
      return indicator("error", "Sign-in unavailable", "Saved sign-in is unavailable");
    case "authenticated":
      break;
  }
  if (status.syncFailed) {
    return indicator("error", "Sync stopped", "Sync stopped. Open Accounts settings.");
  }
  if (status.connection === "offline") {
    return indicator("offline", "Offline", "Can't reach Gmail. Waiting to retry.");
  }
  if (snapshot?.downloadsPaused) {
    return indicator(
      "idle",
      "Downloads paused",
      "Downloads paused. Resume them from the command menu.",
    );
  }
  if (isFirstSync(status, snapshot) && snapshot) {
    return indicator(
      "working",
      "Setting up your mailbox",
      `Setting up your mailbox. ${describeFirstSync(snapshot)}. Recent mail comes first; older mail follows in the background.`,
    );
  }
  const activity = status.syncActivity;
  if (activity && activity !== "waitingForNextCheck" && activity !== "downloadsPaused") {
    return indicator("working", "Syncing", `Syncing: ${activityLabel[activity]}`);
  }
  if (status.lastSyncedAt) {
    return indicator(
      "idle",
      "Up to date",
      `Up to date. Last checked ${describeElapsed(status.lastSyncedAt, now)}.`,
    );
  }
  return indicator("idle", "Preparing to check mail");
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
  return `${count.toLocaleString()} messages listed so far`;
}
