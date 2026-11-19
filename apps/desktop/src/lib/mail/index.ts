import {
  type MutationOptions,
  type Query,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Channel } from "@tauri-apps/api/core";
import { describeAccountError, describeCommandError, describeError } from "../error";
import {
  type Account,
  commands,
  events,
  type OrganizeOutcome,
  type OrganizeRequest,
  type OutboxResolution,
  type PagePosition,
  type StatusSnapshot,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Frontend snapshots of Rust-owned mail data.
 *
 * Rust stays authoritative: these queries cache what the last command returned,
 * and mutations only replace a snapshot with Rust's own response. Keys contain
 * every input Rust consumes, so accounts and pages never share cache entries.
 */

export const INBOX_PAGE_SIZE = 25;

/**
 * Everything cached for one account lives under its `account` key, so one
 * invalidation (a native change event, an organizing command) reaches every page,
 * mailbox list and outgoing snapshot of that account.
 */
export const mailKeys = {
  accounts: ["accounts"],
  accountStatus: ["account-status"],
  /** Spans accounts, so a change event of any account invalidates it explicitly. */
  attention: ["mail", "attention"],
  /** Lists merging several accounts; any account's change event invalidates them. */
  unified: ["mail", "unified"],
  account: (accountId: number) => ["mail", accountId],
  inbox: (accountId: number, position: PagePosition, unreadOnly: boolean) => [
    "mail",
    accountId,
    "inbox",
    { position, limit: INBOX_PAGE_SIZE, unreadOnly },
  ],
} as const;

export const accountsQuery = queryOptions({
  queryKey: mailKeys.accounts,
  queryFn: () => readCommand(commands.accounts(), describeCommandError),
  // Accounts only change through commands in this app; a failed read is retried
  // explicitly by route recovery or the inbox reload.
  staleTime: Number.POSITIVE_INFINITY,
});

const accountStatusQuery = queryOptions({
  queryKey: mailKeys.accountStatus,
  queryFn: async ({ client }) => {
    const snapshot = await readCommand(commands.accountStatus(), describeAccountError);
    const current = client.getQueryData<StatusSnapshot>(mailKeys.accountStatus);
    return current && current.revision > snapshot.revision ? current : snapshot;
  },
  staleTime: Number.POSITIVE_INFINITY,
});

export function useAccountStatus() {
  return useQuery(accountStatusQuery);
}

/**
 * Mirrors Rust's account status into the cache until the returned function is called.
 *
 * Rust keeps a task per listener, and a webview channel being forgotten does not stop it,
 * so cleanup asks Rust to stop that listener by the ID it returned. Cleanup that runs
 * before the ID arrives stops the listener as soon as it does.
 */
export function observeAccountStatus(
  queryClient: QueryClient,
  invalidateAfterStatus: () => void = () => undefined,
): () => void {
  let active = true;
  const channel = new Channel<StatusSnapshot>((snapshot) => {
    if (!active) {
      return;
    }
    queryClient.setQueryData<StatusSnapshot>(mailKeys.accountStatus, (current) =>
      current && current.revision >= snapshot.revision ? current : snapshot,
    );
    invalidateAfterStatus();
  });
  const listener = readCommand(commands.watchAccountStatus(channel), describeAccountError);
  listener.catch(() => {
    // Keep the last snapshot usable if the subscription could not be established.
    void queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus });
  });
  return () => {
    active = false;
    channel.onmessage = () => undefined;
    void listener
      .then((listenerId) => commands.unwatchAccountStatus(listenerId))
      .catch(() => undefined);
  };
}

export function useRequestMailSync() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => readCommand(commands.requestMailSync(), describeCommandError),
    onSuccess: () => reloadMail(queryClient),
  });
}

export function useDisconnectAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (accountId: number) =>
      readCommand(commands.disconnectAccount(accountId), describeAccountError),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
  });
}

/** The first page: the newest messages. */
export const NEWEST_PAGE: PagePosition = { kind: "newest" };

/** Cursors are short tokens from Rust; anything longer did not come from it. */
const MAX_CURSOR_LENGTH = 64;

/**
 * Reads a page position from untrusted URL state. Anything malformed falls back
 * to the newest page; Rust validates cursors again before using them.
 */
export function pagePositionFromSearch(value: unknown): PagePosition {
  if (typeof value !== "object" || value === null) {
    return NEWEST_PAGE;
  }
  const { kind, cursor } = value as Record<string, unknown>;
  const isDirection = kind === "olderThan" || kind === "newerThan";
  const isCursor =
    typeof cursor === "string" && cursor.length > 0 && cursor.length <= MAX_CURSOR_LENGTH;
  if (!isDirection || !isCursor) {
    return NEWEST_PAGE;
  }
  return { kind, cursor };
}

/**
 * How long a page snapshot stays cached, shared by the inbox and every other mailbox.
 * Native change events invalidate the affected account; the freshness limit lets
 * returning to a page recover after a missed event. Pages nobody shows are dropped
 * to keep mail from accumulating in webview memory.
 */
export const pageCachePolicy = { staleTime: 30_000, gcTime: 60_000 };

/**
 * One inbox page. Pages are found from a message position Rust returned, not counted.
 * With `unreadOnly`, Rust lists and counts only unread messages.
 */
export function inboxQuery(accountId: number, position: PagePosition, unreadOnly = false) {
  return queryOptions({
    queryKey: mailKeys.inbox(accountId, position, unreadOnly),
    queryFn: () =>
      readCommand(
        commands.inbox({ accountId, position, limit: INBOX_PAGE_SIZE, unreadOnly }),
        describeCommandError,
      ),
    ...pageCachePolicy,
  });
}

/**
 * One whole message for the reader: its body and recipients. List rows carry only a
 * snippet, so the body is read here when a message is opened. It sits under the
 * account's key, so a native change event (the body finished downloading, read state
 * changed) refetches it.
 */
export function messageQuery(accountId: number, messageId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "message", messageId],
    queryFn: () => readCommand(commands.message({ accountId, messageId }), describeCommandError),
    staleTime: pageCachePolicy.staleTime,
    gcTime: pageCachePolicy.gcTime,
  });
}

/**
 * Asks Rust to download a message's missing body now. The body arrives later through
 * the change event, so success only means the request was accepted.
 */
export const requestMessageBodyMutation: MutationOptions<
  null,
  Error,
  { accountId: number; messageId: number }
> = {
  mutationFn: ({ accountId, messageId }) =>
    readCommand(commands.requestMessageBody({ accountId, messageId }), describeCommandError),
};

export function useRequestMessageBody() {
  return useMutation(requestMessageBodyMutation);
}

/** Keep cached mail in step with native sync while the mail shell is open. */
export function observeMailSync(queryClient: QueryClient): () => void {
  let active = true;
  const subscription = events.mailChanged.listen(({ payload }) => {
    if (active) {
      void queryClient.invalidateQueries({ queryKey: mailKeys.account(payload.accountId) });
      void queryClient.invalidateQueries({ queryKey: mailKeys.attention });
      void queryClient.invalidateQueries({ queryKey: mailKeys.unified });
    }
  });
  void subscription
    .then(() => {
      if (active) {
        // The loader may have read before the listener was registered.
        void queryClient.invalidateQueries({ queryKey: ["mail"] });
      }
    })
    .catch(() => undefined);

  function wakeWorkers(): void {
    void commands.requestMailSync().catch(() => undefined);
  }
  window.addEventListener("focus", wakeWorkers);
  window.addEventListener("online", wakeWorkers);
  return () => {
    active = false;
    window.removeEventListener("focus", wakeWorkers);
    window.removeEventListener("online", wakeWorkers);
    void subscription.then((unlisten) => unlisten()).catch(() => undefined);
  };
}

const noAccounts: Account[] = [];

/** Registered accounts, or none with a safe explanation when Rust could not list them. */
export function useAccounts(): { accounts: Account[]; error: string | null } {
  const query = useQuery(accountsQuery);
  return {
    accounts: query.data ?? noAccounts,
    error: query.error ? describeError(query.error) : null,
  };
}

/**
 * Refreshes mail for one or all accounts and retries a failed account list.
 * Only the page on screen is re-read now; other cached pages of the account are
 * marked stale and re-read when shown again. Snapshots that loaded successfully
 * stay cached; their commands keep them current.
 */
export async function reloadMail(queryClient: QueryClient, accountId?: number): Promise<void> {
  const queryKey = accountId === undefined ? ["mail"] : mailKeys.account(accountId);
  await Promise.all([
    queryClient.invalidateQueries({ queryKey }),
    queryClient.refetchQueries({ queryKey: mailKeys.accounts, predicate: hasFailed }),
  ]);
}

function hasFailed(query: Query): boolean {
  return query.state.status === "error";
}

/**
 * Connects or reconnects an account through Rust's sign-in, which opens the browser and
 * resolves once the account is stored, or fails with a typed account error.
 */
export function connectAccountMutation(
  queryClient: QueryClient,
): MutationOptions<number, Error, number | null> {
  return {
    mutationFn: (accountId) =>
      readCommand(commands.connectAccount(accountId), describeAccountError),
    // Re-read the account list from Rust, also after a failure: the account may
    // have been stored before the transport failed.
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: mailKeys.accounts }),
        queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus }),
      ]),
  };
}

export function useConnectAccount() {
  const queryClient = useQueryClient();
  return useMutation(connectAccountMutation(queryClient));
}

/**
 * Stops a running new-account sign-in. Rust then rejects its late result, so the
 * pending connect resolves as cancelled. Best effort: if the request itself
 * fails, the sign-in still times out in Rust.
 */
export async function cancelConnectAccount(): Promise<void> {
  try {
    await commands.cancelConnectAccount(null);
  } catch {
    // Nothing to show: the attempt ends by timeout and nothing is stored.
  }
}

/** Organizing commands share one scope, so changes reach Rust in the order they were made. */
export const organizeMutationScope = { id: "organize-message" };

export function organizeMessageMutation(
  queryClient: QueryClient,
): MutationOptions<OrganizeOutcome, Error, OrganizeRequest> {
  return {
    mutationFn: (request) => readCommand(commands.organizeMessage(request), describeCommandError),
    scope: organizeMutationScope,
    // Re-read the account's pages from Rust rather than predicting the change.
    // This also runs after a failure, because the command may have been recorded
    // before the transport failed.
    onSettled: (_outcome, _error, request) =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: mailKeys.account(request.accountId) }),
        // Lists that merge accounts hold this account's mail too.
        queryClient.invalidateQueries({ queryKey: mailKeys.unified }),
      ]),
  };
}

/** Archive, trash, read, star and label changes, recorded by Rust before they resolve. */
export function useOrganizeMessage() {
  const queryClient = useQueryClient();
  return useMutation(organizeMessageMutation(queryClient));
}

export function mailOutboxQuery(accountId: number, before: string | null) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "outbox", before],
    queryFn: () => readCommand(commands.mailOutbox(accountId, before), describeCommandError),
  });
}

export function useResolveMailOperation(accountId: number) {
  const queryClient = useQueryClient();
  return useMutation({
    scope: organizeMutationScope,
    mutationFn: ({ id, resolution }: { id: string; resolution: OutboxResolution }) =>
      readCommand(commands.resolveMailOperation(accountId, id, resolution), describeCommandError),
    onSettled: () => queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) }),
  });
}
