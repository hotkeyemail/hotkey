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
import {
  DesktopTransportError,
  describeAccountError,
  describeCommandError,
  describeError,
} from "../error";
import {
  type Account,
  commands,
  type DraftPreview_Deserialize,
  events,
  type MessageTarget,
  type OrganizeOutcome,
  type OrganizeRequest,
  type OutboxResolution,
  type PagePosition,
  type ReplyPreviewRequest,
  type SessionPreview_Serialize,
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

const mailKeys = {
  accounts: ["accounts"],
  accountStatus: ["account-status"],
  // The session preview is global, not per account, and its key says so.
  session: ["session"],
  account: (accountId: number) => ["mail", accountId],
  inbox: (accountId: number, position: PagePosition) => [
    "mail",
    accountId,
    "inbox",
    { position, limit: INBOX_PAGE_SIZE },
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

export function observeAccountStatus(queryClient: QueryClient): () => void {
  const channel = new Channel<StatusSnapshot>((snapshot) => {
    queryClient.setQueryData<StatusSnapshot>(mailKeys.accountStatus, (current) =>
      current && current.revision >= snapshot.revision ? current : snapshot,
    );
  });
  void readCommand(commands.watchAccountStatus(channel), describeAccountError).catch(() => {
    // Keep the last snapshot usable if the subscription could not be established.
    void queryClient.invalidateQueries({ queryKey: mailKeys.accountStatus });
  });
  return () => {
    channel.onmessage = () => undefined;
  };
}

export function useRequestMailSync() {
  return useMutation({
    mutationFn: () => readCommand(commands.requestMailSync(), describeCommandError),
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

export const sessionQuery = queryOptions({
  queryKey: mailKeys.session,
  queryFn: () => readCommand(commands.session(), describeCommandError),
  // Every session command below replaces this snapshot with Rust's response.
  staleTime: Number.POSITIVE_INFINITY,
});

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

/** One inbox page. Pages are found from a message position Rust returned, not counted. */
export function inboxQuery(accountId: number, position: PagePosition) {
  return queryOptions({
    queryKey: mailKeys.inbox(accountId, position),
    queryFn: () =>
      readCommand(
        commands.inbox({ accountId, position, limit: INBOX_PAGE_SIZE }),
        describeCommandError,
      ),
    // Native change events invalidate the affected account. Keep a freshness
    // limit so returning to a page can also recover after a missed event.
    staleTime: 30_000,
    // Pages carry full message bodies; drop pages nobody shows so mail does not
    // accumulate in webview memory.
    gcTime: 60_000,
  });
}

/** Keep cached mail in step with native sync while the mail shell is open. */
export function observeMailSync(queryClient: QueryClient): () => void {
  let active = true;
  const subscription = events.mailChanged.listen(({ payload }) => {
    if (active) {
      void queryClient.invalidateQueries({ queryKey: mailKeys.account(payload.accountId) });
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

/** The session preview (stars and draft), or null with a safe explanation when unavailable. */
export function useSession(): { session: SessionPreview_Serialize | null; error: string | null } {
  const query = useQuery(sessionQuery);
  return {
    session: query.data ?? null,
    error: query.error ? describeError(query.error) : null,
  };
}

/**
 * Refreshes the account's mail and retries shell snapshots that failed to load.
 * Only the page on screen is re-read now; other cached pages of the account are
 * marked stale and re-read when shown again. Snapshots that loaded successfully
 * stay cached; their commands keep them current.
 */
export async function reloadMail(queryClient: QueryClient, accountId: number): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) }),
    queryClient.refetchQueries({ queryKey: mailKeys.accounts, predicate: hasFailed }),
    queryClient.refetchQueries({ queryKey: mailKeys.session, predicate: hasFailed }),
  ]);
}

function hasFailed(query: Query): boolean {
  return query.state.status === "error";
}

export function useReloadMail(): (accountId: number) => Promise<void> {
  const queryClient = useQueryClient();
  return (accountId) => reloadMail(queryClient, accountId);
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
const organizeMutationScope = { id: "organize-message" };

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
      queryClient.invalidateQueries({ queryKey: mailKeys.account(request.accountId) }),
  };
}

/** Archive, trash and read-state changes, recorded by Rust before they resolve. */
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

type SessionCommand<Variables> = (variables: Variables) => ReturnType<typeof commands.session>;

/** Every session command shares one scope, so Rust's snapshots are applied in order. */
const sessionMutationScope = { id: "session-preview" };

function sessionCommandMutation<Variables>(
  queryClient: QueryClient,
  command: SessionCommand<Variables>,
): MutationOptions<SessionPreview_Serialize, Error, Variables> {
  return {
    mutationFn: (variables) => readCommand(command(variables), describeCommandError),
    scope: sessionMutationScope,
    onSuccess: async (session) => {
      // A read that started before this command must not overwrite its newer snapshot.
      await queryClient.cancelQueries({ queryKey: mailKeys.session });
      queryClient.setQueryData(mailKeys.session, session);
    },
    onError: async (error) => {
      // The command may have committed before the transport failed. Show what Rust
      // actually holds so the user does not repeat an already applied change.
      if (error instanceof DesktopTransportError) {
        await queryClient.invalidateQueries({ queryKey: mailKeys.session, refetchType: "all" });
      }
    },
  };
}

export function toggleStarMutation(queryClient: QueryClient) {
  return sessionCommandMutation<MessageTarget>(queryClient, commands.toggleStar);
}

export function prepareReplyMutation(queryClient: QueryClient) {
  return sessionCommandMutation<ReplyPreviewRequest>(queryClient, commands.prepareReply);
}

export function updateDraftMutation(queryClient: QueryClient) {
  return sessionCommandMutation<DraftPreview_Deserialize>(queryClient, commands.updateDraft);
}

export function useToggleStar() {
  const queryClient = useQueryClient();
  return useMutation(toggleStarMutation(queryClient));
}

export function usePrepareReply() {
  const queryClient = useQueryClient();
  return useMutation(prepareReplyMutation(queryClient));
}

export function useUpdateDraft() {
  const queryClient = useQueryClient();
  return useMutation(updateDraftMutation(queryClient));
}
