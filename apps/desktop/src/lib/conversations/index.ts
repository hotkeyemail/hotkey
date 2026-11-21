import {
  type MutationOptions,
  type QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import { describeCommandError } from "../error";
import type { FolderCategory } from "../folders";
import { INBOX_PAGE_SIZE, mailKeys, organizeMutationScope, pageCachePolicy } from "../mail";
import type { MailListing, SearchSummary } from "../search";
import {
  type Change,
  type ConversationScope,
  commands,
  type MailboxUnreadCount,
  type MailCoverage,
  type Message,
  type OrganizeThreadOutcome,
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
export const unifiedRoles = ["inbox", "starred", "sent", "spam", "trash", "archive"] as const;
export type UnifiedRole = (typeof unifiedRoles)[number];

/**
 * What a list covers: one account's mailbox (its Inbox without `mailboxId`), every Inbox, or
 * one other role of every account.
 */
export type ListScope =
  | { kind: "mailbox"; accountId: number; mailboxId: number | undefined }
  | { kind: "folder"; accountId: number; path: string }
  | { kind: "unifiedInbox" }
  | { kind: "unifiedRole"; role: Exclude<UnifiedRole, "inbox"> }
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
  return role === "inbox" ? { kind: "unifiedInbox" } : { kind: "unifiedRole", role };
}

function conversationPageKey(scope: ListScope, view: object): readonly unknown[] {
  switch (scope.kind) {
    case "unifiedInbox":
      return [...mailKeys.unified, "conversations", view];
    case "unifiedRole":
      return [...mailKeys.unified, "conversations", scope.role, view];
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
    case "unifiedCategory":
      return { kind: "unifiedCategory", category: scope.category };
    case "folder":
      return { kind: "folder", accountId: scope.accountId, path: scope.path };
    case "mailbox":
      return { kind: "mailbox", accountId: scope.accountId, mailboxId: scope.mailboxId ?? null };
  }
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
  const view = { position, limit, unreadOnly };
  return queryOptions({
    queryKey: conversationPageKey(scope, view),
    queryFn: async (): Promise<Listing> => {
      const request = conversationScopeRequest(scope);
      const page = await readCommand(
        commands.conversationPage({ scope: request, position, limit, unreadOnly }),
        describeCommandError,
      );
      return {
        entries: page.conversations.map((conversation) => ({
          key: threadKey(conversation.accountId, conversation.latest.threadId),
          accountId: conversation.accountId,
          message: conversation.latest,
          messageCount: conversation.messageCount,
          unreadCount: conversation.unreadCount,
        })),
        total: page.total,
        coverage: page.coverage,
        older: page.older,
        newer: page.newer,
      };
    },
    ...pageCachePolicy,
  });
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
