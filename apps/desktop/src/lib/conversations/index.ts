import {
  infiniteQueryOptions,
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useInfiniteQuery,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { useMemo } from "react";
import { DesktopTransportError, describeCommandError } from "../error";
import type { FolderCategory } from "../folders";
import {
  INBOX_PAGE_SIZE,
  mailKeys,
  NEWEST_PAGE,
  organizeMutationScope,
  pageCachePolicy,
} from "../mail";
import type { MailListing, SearchSummary, UnifiedSearchResults } from "../search";
import {
  type Change,
  type Conversation_Serialize,
  type ConversationScope,
  commands,
  type MailboxUnreadCount,
  type MailCoverage,
  type Message,
  type OrganizeThreadOutcome,
  type OrganizeThreadsOutcome,
  type PagePosition,
} from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Conversations: mailboxes listed one row per thread, a thread's messages for the reader, and
 * organizing a whole thread.
 *
 * Rust stays authoritative. These queries cache what the last command returned, and a thread
 * change reaches Rust as the engine's ordinary per-message operations, so one change can leave
 * several undos behind.
 */

/** The roles the grouped sidebar merges across accounts. Drafts stay per account. */
export const unifiedRoles = [
  "inbox",
  "starred",
  "sent",
  "spam",
  "trash",
  "archive",
  "reminders",
] as const;
export type UnifiedRole = (typeof unifiedRoles)[number];

/**
 * What a list covers: one account's mailbox (its Inbox without `mailboxId`), every Inbox, or
 * one other role of every account.
 */
export type ListScope =
  | { kind: "mailbox"; accountId: number; mailboxId: number | undefined }
  | { kind: "folder"; accountId: number; path: string }
  | { kind: "unifiedInbox" }
  | { kind: "unifiedRole"; role: Exclude<UnifiedRole, "inbox" | "reminders"> }
  | { kind: "reminders" }
  | { kind: "unifiedCategory"; category: FolderCategory };

/** One row of the message list, whether it came from a mailbox or from a search. */
export type ListEntry = {
  /** Identifies the conversation within the list; see [`threadKey`]. */
  key: string;
  accountId: number;
  /** The newest message of the conversation in the listed mailbox. */
  message: Message;
  /** Messages in the whole thread. Search results do not know it and say 1. */
  messageCount: number;
  /** Unread messages in the whole thread. */
  unreadCount: number;
};

/** What the list shows: the rows and the page around them. */
export type Listing = {
  entries: ListEntry[];
  total: number;
  coverage: MailCoverage;
  older: string | null;
  newer: string | null;
  /** Set for search results. */
  search?: SearchSummary;
};

/** A thread is identified within its account, so a unified list needs both. */
export function threadKey(accountId: number, threadId: number): string {
  return `${accountId}:${threadId}`;
}

/**
 * Reads the merged role from untrusted URL state. Absent means one account. `true` is the
 * earlier spelling of the unified Inbox.
 */
export function unifiedFromParam(value: unknown): UnifiedRole | undefined {
  if (value === true) {
    return "inbox";
  }
  return unifiedRoles.find((role) => role === value);
}

/** The list scope that merges one inbox category across the accounts that have it. */
export function categoryScope(category: FolderCategory): ListScope {
  return { kind: "unifiedCategory", category };
}

/** The list scope that merges `role` across accounts. */
export function unifiedScope(role: UnifiedRole): ListScope {
  if (role === "inbox") {
    return { kind: "unifiedInbox" };
  }
  return role === "reminders" ? { kind: "reminders" } : { kind: "unifiedRole", role };
}

function conversationPageKey(scope: ListScope, view: object): readonly unknown[] {
  switch (scope.kind) {
    case "unifiedInbox":
      return [...mailKeys.unified, "conversations", view];
    case "unifiedRole":
      return [...mailKeys.unified, "conversations", scope.role, view];
    case "reminders":
      return [...mailKeys.unified, "conversations", "reminders", view];
    case "unifiedCategory":
      return [...mailKeys.unified, "conversations", "category", scope.category, view];
    case "folder":
      return [...mailKeys.account(scope.accountId), "conversations", "folder", scope.path, view];
    case "mailbox":
      return [...mailKeys.account(scope.accountId), "conversations", scope.mailboxId ?? null, view];
  }
}

function conversationScopeRequest(scope: ListScope): ConversationScope {
  switch (scope.kind) {
    case "unifiedInbox":
      return { kind: "unifiedInbox" };
    case "unifiedRole":
      return { kind: "unifiedRole", role: scope.role };
    case "reminders":
      return { kind: "reminders" };
    case "unifiedCategory":
      return { kind: "unifiedCategory", category: scope.category };
    case "folder":
      return { kind: "folder", accountId: scope.accountId, path: scope.path };
    case "mailbox":
      return { kind: "mailbox", accountId: scope.accountId, mailboxId: scope.mailboxId ?? null };
  }
}

export function listEntryOf(conversation: Conversation_Serialize): ListEntry {
  return {
    key: threadKey(conversation.accountId, conversation.latest.threadId),
    accountId: conversation.accountId,
    message: conversation.latest,
    messageCount: conversation.messageCount,
    unreadCount: conversation.unreadCount,
  };
}

async function readListing(
  scope: ListScope,
  position: PagePosition,
  limit: number,
  unreadOnly: boolean,
): Promise<Listing> {
  const page = await readCommand(
    commands.conversationPage({
      scope: conversationScopeRequest(scope),
      position,
      limit,
      unreadOnly,
    }),
    describeCommandError,
  );
  return {
    entries: page.conversations.map(listEntryOf),
    total: page.total,
    coverage: page.coverage,
    older: page.older,
    newer: page.newer,
  };
}

/**
 * The conversations of one page. Cursors name their account, so a unified list can walk
 * through accounts without the frontend interpreting them.
 */
export function conversationPageQuery(
  scope: ListScope,
  position: PagePosition,
  unreadOnly: boolean,
  limit: number = INBOX_PAGE_SIZE,
) {
  return queryOptions({
    queryKey: conversationPageKey(scope, { position, limit, unreadOnly }),
    queryFn: () => readListing(scope, position, limit, unreadOnly),
    ...pageCachePolicy,
  });
}

/** Conversations requested at a time by the continuous list. */
export const LIST_PAGE_SIZE = 50;

/**
 * A list of conversations that grows toward older mail: the newest page first, then each
 * older page from the cursor the previous one returned. One entry caches every page loaded,
 * under the same account or unified key as a single page, so a change event reaches it.
 */
export function conversationListQuery(
  scope: ListScope,
  unreadOnly: boolean,
  limit: number = LIST_PAGE_SIZE,
) {
  return infiniteQueryOptions({
    queryKey: conversationPageKey(scope, { list: true, limit, unreadOnly }),
    queryFn: ({ pageParam }) => readListing(scope, pageParam, limit, unreadOnly),
    initialPageParam: NEWEST_PAGE,
    getNextPageParam: (last): PagePosition | undefined =>
      last.older === null ? undefined : { kind: "olderThan", cursor: last.older },
    ...pageCachePolicy,
  });
}

/**
 * Joins the loaded pages into the one list the screen shows. A conversation whose newest
 * message moved while later pages were being read can appear in two pages; its first row,
 * the newer one, is kept. The total and coverage are the newest page's.
 */
export function listingFromPages(pages: readonly Listing[]): Listing | undefined {
  const first = pages[0];
  const last = pages.at(-1);
  if (first === undefined || last === undefined) {
    return undefined;
  }
  const seen = new Set<string>();
  const entries = pages
    .flatMap((page) => page.entries)
    .filter((entry) => {
      if (seen.has(entry.key)) {
        return false;
      }
      seen.add(entry.key);
      return true;
    });
  return { entries, total: first.total, coverage: first.coverage, older: last.older, newer: null };
}

/**
 * The continuous list of `scope`: every page loaded so far as one listing, and the query
 * that loads the next older page. Nothing is requested while `enabled` is false.
 */
export function useConversationList(scope: ListScope, unreadOnly: boolean, enabled: boolean) {
  const query = useInfiniteQuery({ ...conversationListQuery(scope, unreadOnly), enabled });
  const listing = useMemo(
    () => (query.data ? listingFromPages(query.data.pages) : undefined),
    [query.data],
  );
  return { query, listing };
}

/** Search results as list rows. Each row is a message; its thread is what actions apply to. */
export function listingFromSearch(accountId: number, results: MailListing): Listing {
  return {
    entries: results.messages.map((message) => ({
      key: threadKey(accountId, message.threadId),
      accountId,
      message,
      messageCount: 1,
      unreadCount: message.unread ? 1 : 0,
    })),
    total: results.total,
    coverage: results.coverage,
    older: null,
    newer: null,
    search: results.search,
  };
}

export function listingFromUnifiedSearch(results: UnifiedSearchResults): Listing {
  return {
    entries: results.hits.map(({ accountId, message }) => ({
      key: threadKey(accountId, message.threadId),
      accountId,
      message,
      messageCount: 1,
      unreadCount: message.unread ? 1 : 0,
    })),
    total: results.hits.length,
    coverage: results.coverage,
    older: null,
    newer: null,
    search: results.search,
  };
}

/**
 * Every message of a thread with its text, oldest first. It sits under the account's key, so a
 * native change event (a body finished downloading, read state changed) refetches it.
 */
export function threadQuery(accountId: number, threadId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "thread", threadId],
    queryFn: () =>
      readCommand(commands.threadMessages({ accountId, threadId }), describeCommandError),
    ...pageCachePolicy,
  });
}

/** Conversations with unread mail, for each mailbox of the account that has some. */
export function unreadCountsQuery(accountId: number) {
  return queryOptions({
    queryKey: [...mailKeys.account(accountId), "unread-counts"],
    queryFn: () => readCommand(commands.unreadCounts(accountId), describeCommandError),
    staleTime: 30_000,
  });
}

/** How many conversations of `mailboxId` have unread mail. */
export function unreadCountOf(
  counts: MailboxUnreadCount[] | undefined,
  mailboxId: number | undefined,
): number {
  if (counts === undefined || mailboxId === undefined) {
    return 0;
  }
  return counts.find((count) => count.mailboxId === mailboxId)?.conversations ?? 0;
}

/** Conversations with unread mail in `role` across every account; the Inbox by default. */
export function unifiedUnreadQuery(role: UnifiedRole = "inbox") {
  return {
    ...conversationPageQuery(unifiedScope(role), { kind: "newest" }, true, 1),
    select: (listing: Listing) => listing.total,
  };
}

export type OrganizeThreadRequest = { accountId: number; threadId: number; change: Change };

export function organizeThreadMutation(
  queryClient: QueryClient,
): MutationOptions<OrganizeThreadOutcome, Error, OrganizeThreadRequest> {
  return {
    mutationFn: (request) => readCommand(commands.organizeThread(request), describeCommandError),
    // Shares the single-message scope, so changes reach Rust in the order they were made.
    scope: organizeMutationScope,
    // Re-read rather than predict; also after a failure, because part of the change may have
    // been recorded before it.
    onSettled: (_outcome, _error, request) =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: mailKeys.account(request.accountId) }),
        queryClient.invalidateQueries({ queryKey: mailKeys.unified }),
      ]),
  };
}

export const MAX_BATCH_THREADS = 500;

export type ThreadRef = { accountId: number; threadId: number };

export type OrganizeThreadsRequest = {
  threads: ThreadRef[];
  change: Change;
};

export type OrganizedThreads = OrganizeThreadsOutcome & {
  interrupted: { error: unknown; uncertain: ThreadRef[]; unsent: ThreadRef[] } | null;
};

export function inBatches<T>(items: readonly T[], size = MAX_BATCH_THREADS): T[][] {
  const batches: T[][] = [];
  for (let start = 0; start < items.length; start += size) {
    batches.push(items.slice(start, start + size));
  }
  return batches;
}

export async function organizeInBatches(
  send: (request: OrganizeThreadsRequest) => Promise<OrganizeThreadsOutcome>,
  request: OrganizeThreadsRequest,
): Promise<OrganizedThreads> {
  const result: OrganizedThreads = { undo: [], failed: [], interrupted: null };
  const batches = inBatches(request.threads);
  for (const [index, threads] of batches.entries()) {
    let outcome: OrganizeThreadsOutcome;
    try {
      outcome = await send({ threads, change: request.change });
    } catch (error) {
      const lost = error instanceof DesktopTransportError;
      if (!lost && index === 0) {
        throw error;
      }
      result.interrupted = {
        error,
        uncertain: lost ? threads : [],
        unsent: [...(lost ? [] : threads), ...batches.slice(index + 1).flat()],
      };
      return result;
    }
    result.undo.push(...outcome.undo);
    result.failed.push(...outcome.failed);
  }
  return result;
}

export function organizeThreadsMutation(
  queryClient: QueryClient,
): MutationOptions<OrganizedThreads, Error, OrganizeThreadsRequest> {
  return {
    mutationFn: (request) =>
      organizeInBatches(
        (batch) => readCommand(commands.organizeThreads(batch), describeCommandError),
        request,
      ),
    scope: organizeMutationScope,
    onSettled: (_outcome, _error, request) =>
      Promise.all([
        ...[...new Set(request.threads.map((thread) => thread.accountId))].map((accountId) =>
          queryClient.invalidateQueries({ queryKey: mailKeys.account(accountId) }),
        ),
        queryClient.invalidateQueries({ queryKey: mailKeys.unified }),
      ]),
  };
}

export function useOrganizeThreads() {
  const queryClient = useQueryClient();
  return useMutation(organizeThreadsMutation(queryClient));
}

/** Archive, trash, read, star and label changes applied to a whole conversation. */
export function useOrganizeThread() {
  const queryClient = useQueryClient();
  return useMutation(organizeThreadMutation(queryClient));
}

/**
 * Which messages of a thread are open in the reader. The newest message and every unread one
 * start open; the rest start collapsed to a line. A message the person already opened or closed
 * keeps that choice, and reading a message does not close it behind them.
 *
 * Returns `previous` itself when every message already has a choice, so callers can tell nothing
 * changed.
 */
export function expansionFor(
  previous: ReadonlyMap<number, boolean>,
  messages: readonly { id: number; unread: boolean }[],
): ReadonlyMap<number, boolean> {
  const newestId = messages.at(-1)?.id;
  const undecided = messages.filter((message) => !previous.has(message.id));
  if (undecided.length === 0) {
    return previous;
  }
  const next = new Map(previous);
  for (const message of undecided) {
    next.set(message.id, message.unread || message.id === newestId);
  }
  return next;
}
