import { Button } from "@hotkey/ui";
import { useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, useLocation } from "@tanstack/react-router";
import {
  type CSSProperties,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { resolveScope } from "../../lib/account-scope";
import { type AttachmentSuggestion, attachmentSuggestions } from "../../lib/attachments";
import {
  calendarSuggestion,
  openInvite,
  type RsvpAnswer,
  rsvpSuggestions,
  sendRsvp,
  threadInviteQuery,
} from "../../lib/calendar";
import {
  categoryScope,
  type ListEntry,
  type Listing,
  type ListScope,
  listEntryOf,
  listingFromSearch,
  listingFromUnifiedSearch,
  type OrganizedThreads,
  threadKey,
  type UnifiedRole,
  unifiedScope,
} from "../../lib/conversations";
import { describeCommandError, describeError } from "../../lib/error";
import { categoryTitles, type FolderCategory, starColorOf, starColors } from "../../lib/folders";
import { analyzeThreadQuery, threadIntentQuery } from "../../lib/intelligence";
import { modelRows, openLinkRows } from "../../lib/intelligence/boost";
import {
  allHave,
  collapsed,
  isSelecting,
  keysKeptUnread,
  type ListSelection,
  landingAfterRemoval,
  selectedKeys as selectedKeysOf,
  unselected,
} from "../../lib/list-selection";
import { mailboxesQuery, unifiedTitle, viewTitle } from "../../lib/mailboxes";
import { type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import {
  announceUndone,
  beginLastChangeUndo,
  hasPendingUndo,
  organizeIcon,
  settleUndo,
} from "../../lib/organize-undo";
import { type Arrival, chosen, neighbourhood, readerTarget } from "../../lib/reader-swap";
import {
  clearReminder,
  inboxRows,
  remindersQuery,
  restoreReminder,
  setReminder,
} from "../../lib/reminders";
import { searchQuery, unifiedSearchQuery } from "../../lib/search";
import type { CommandId } from "../../lib/shortcuts";
import {
  codeSuggestions,
  copyCode,
  dateSuggestions,
  joinMeeting,
  linkSuggestion,
  meetingSuggestions,
  openDetectedLink,
  threadLinkQuery,
  threadSignalsQuery,
} from "../../lib/signals";
import type {
  Change,
  Folder,
  Mailbox_Serialize,
  OrganizeThreadOutcome,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { appToasts } from "../../lib/toasts";
import { threadUnsubscribeQuery, unsubscribe, unsubscribeSuggestion } from "../../lib/unsubscribe";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerPlacement } from "../composer/hooks/use-composer-placement";
import { useComposerState } from "../composer/hooks/use-composer-state";
import { ComposerPanel } from "../composer/panel";
import { useCreateFolder } from "../dialogs/hooks/use-create-folder";
import type { ListMove } from "../list-navigation/helpers/row-after-move";
import {
  type ListPosition,
  type RowModifiers,
  useListNavigation,
} from "../list-navigation/hooks/use-list-navigation";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { ResizeHandle } from "../shell/resize-handle";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { senderSearchSuggestion } from "./helpers/sender-search";
import { useAttachmentActions } from "./hooks/use-attachment-actions";
import { useConversationList } from "./hooks/use-conversation-list";
import { useLastChange } from "./hooks/use-last-change";
import { useMarkReadOnOpen } from "./hooks/use-mark-read-on-open";
import { useMessageAttachments } from "./hooks/use-message-attachments";
import { useOrganizeMessage } from "./hooks/use-organize-message";
import { useOrganizeThread } from "./hooks/use-organize-thread";
import { useOrganizeThreads } from "./hooks/use-organize-threads";
import { usePrefetchSenderLogos } from "./hooks/use-prefetch-sender-logos";
import { clampListWidth, DEFAULT_LIST_WIDTH, MAX_LIST_WIDTH, MIN_LIST_WIDTH } from "./list-width";
import { Mailbox } from "./mailbox";
import { arrivalAfter } from "./presentation";
import { MessageReader } from "./reader";
import { SelectionSummary } from "./selection-summary";
import { MailboxUnavailable } from "./unavailable";

const Route = getRouteApi("/_app/");
const noMailboxes: Mailbox_Serialize[] = [];

export function InboxRoute() {
  const page = Route.useLoaderData();
  const alert = useLocation({ select: (location) => location.state.inboxAlert });
  const { setOverlay } = useUiPreferences();
  if (page === null) {
    return (
      <main className="empty-state">
        <h1>No account connected</h1>
        <p>Connect Gmail to download and read your mail.</p>
        <Button onClick={() => setOverlay("connect")}>Connect Gmail</Button>
      </main>
    );
  }
  if (page.mailUnavailable) {
    return <MailboxUnavailable accountId={page.accountId} />;
  }
  return (
    <Inbox
      key={
        page.unified
          ? `unified:${page.unified}`
          : page.category
            ? `category:${page.category}`
            : `${page.accountId}:${page.mailboxId}:${page.folder}`
      }
      alert={alert}
      accountId={page.accountId}
      mailboxId={page.mailboxId}
      folder={page.folder}
      category={page.category}
      unified={page.unified}
      searchText={page.searchText}
      unreadOnly={page.unreadOnly}
    />
  );
}

type InboxProps = {
  alert: { key: string; requestId: string } | undefined;
  /**
   * The account the view is anchored to: the one whose mailboxes name the view. A merged view
   * searches every account instead. Every conversation still acts on its own account.
   */
  accountId: number;
  /** The mailbox being shown, or `undefined` for the Inbox. */
  mailboxId: number | undefined;
  /** A folder named by path, with the labels below it, instead of a mailbox of its own. */
  folder: string | undefined;
  /** Shows this inbox category of every account together instead of one account's mailbox. */
  category: FolderCategory | undefined;
  /** Shows this role of every account together instead of one account's mailbox. */
  unified: UnifiedRole | undefined;
  /** Search text. While set, the list shows results from the whole account, or every account in a merged view. */
  searchText: string | undefined;
  /** Rust lists only unread messages. */
  unreadOnly: boolean;
};

/** Shown while a view has no data: loading, or failed without anything older to keep. */
const emptyListing: Listing = {
  entries: [],
  total: 0,
  coverage: "notStarted",
  older: null,
  newer: null,
};

/**
 * The folder a move can take a conversation out of: the Inbox or Spam, whether one account's
 * or merged across accounts. Any other view does not lose a conversation to a move.
 */
function viewedMoveFolder(
  unified: UnifiedRole | undefined,
  mailboxId: number | undefined,
  spamMailboxId: number | undefined,
  inCategory: boolean,
  inFolder: boolean,
): Folder | false {
  if (unified !== undefined) {
    if (unified === "reminders") {
      return "inbox";
    }
    return unified === "inbox" || unified === "spam" ? unified : false;
  }
  if (inCategory) {
    return "inbox";
  }
  if (inFolder) {
    return false;
  }
  return mailboxId === undefined ? "inbox" : mailboxId === spamMailboxId && "spam";
}

const reminderTime = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  hour: "numeric",
  minute: "2-digit",
});

/** A selection that matches no row, for when a requested conversation is not listed. */
const NO_CONVERSATION = "none";
const handledAlertRequests = new Set<string>();

/** The next older page is requested when the selection is this close to the loaded end. */
const LOAD_AHEAD_ROWS = 10;

function Inbox({
  alert,
  accountId,
  mailboxId,
  folder,
  category,
  unified,
  searchText,
  unreadOnly,
}: InboxProps) {
  const ui = useUiPreferences();
  const queryClient = useQueryClient();
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const mailboxes = useQuery(mailboxesQuery(accountId)).data ?? noMailboxes;
  const merged = unified !== undefined || category !== undefined;
  const searching = searchText !== undefined;
  let title = "Search";
  if (!searching) {
    if (unified !== undefined) {
      title = unifiedTitle(unified);
    } else if (category !== undefined) {
      title = categoryTitles[category];
    } else {
      title =
        folder !== undefined && mailboxId === undefined ? folder : viewTitle(mailboxes, mailboxId);
    }
  }
  const accountScope = resolveScope(
    accounts.map((item) => item.id),
    ui.stored.values.lastViewedAccountId,
  );
  let scope: ListScope = { kind: "mailbox", accountId, mailboxId };
  if (unified !== undefined) {
    scope = unifiedScope(unified);
  } else if (category !== undefined) {
    scope = categoryScope(category);
  } else if (folder !== undefined && mailboxId === undefined) {
    scope = { kind: "folder", accountId, path: folder };
  }
  const conversationList = useConversationList(scope, unreadOnly, !searching);
  const [searchPages, setSearchPages] = useState({ key: "", pages: 1 });
  const searchKey = `${merged ? "all" : accountId}/${searchText ?? ""}/${unreadOnly}`;
  const shownSearchPages = searchPages.key === searchKey ? searchPages.pages : 1;
  const accountSearch = useQuery({
    ...searchQuery(accountId, searchText ?? "", unreadOnly, shownSearchPages),
    enabled: searching && !merged,
    placeholderData: () =>
      shownSearchPages > 1
        ? queryClient.getQueryData(
            searchQuery(accountId, searchText ?? "", unreadOnly, shownSearchPages - 1).queryKey,
          )
        : undefined,
  });
  const unifiedSearch = useQuery({
    ...unifiedSearchQuery(searchText ?? "", unreadOnly, shownSearchPages),
    enabled: searching && merged,
    placeholderData: () =>
      shownSearchPages > 1
        ? queryClient.getQueryData(
            unifiedSearchQuery(searchText ?? "", unreadOnly, shownSearchPages - 1).queryKey,
          )
        : undefined,
  });
  const searchListing = useMemo(() => {
    if (merged) {
      return unifiedSearch.data ? listingFromUnifiedSearch(unifiedSearch.data) : undefined;
    }
    return accountSearch.data ? listingFromSearch(accountId, accountSearch.data) : undefined;
  }, [merged, accountId, accountSearch.data, unifiedSearch.data]);
  const searchResults = merged ? unifiedSearch : accountSearch;
  const inbox = searching ? searchResults : conversationList.query;
  const loadedListing = searching ? searchListing : conversationList.listing;
  const page = loadedListing ?? emptyListing;
  usePrefetchSenderLogos(page.entries);
  const [actionError, setActionError] = useState("");
  const [listWidth, setListWidth] = useState(DEFAULT_LIST_WIDTH);
  const [workspace, setWorkspace] = useState<HTMLElement | null>(null);
  const clampToWorkspace = useCallback(
    (width: number) => clampListWidth(width, workspace?.clientWidth ?? window.innerWidth),
    [workspace],
  );
  useEffect(() => {
    if (!workspace) {
      return;
    }
    const observer = new ResizeObserver(() => setListWidth(clampToWorkspace));
    observer.observe(workspace);
    return () => observer.disconnect();
  }, [workspace, clampToWorkspace]);
  const shortcuts = useShortcuts();
  const replying = useComposerPlacement() === "reply";
  const preparingReply = useRef(false);
  const answeringInvitations = useRef(new Set<string>());
  const { reply: activeReply } = useComposerState();
  const pinnedReply = replying ? activeReply?.target : undefined;
  const navigate = Route.useNavigate();
  const refreshError = inbox.isError && loadedListing ? describeError(inbox.error) : "";
  const loadError = inbox.isError && !loadedListing ? describeError(inbox.error) : "";
  const viewKey = `${searchText ?? ""}/${unreadOnly}`;
  const [selection, setSelection] = useState<{
    key: string | null;
    arrival: Arrival;
    list: ListSelection;
    view: string;
  }>({ key: null, arrival: chosen, list: unselected, view: viewKey });
  const selectedKey = selection.key;
  if (selection.view !== viewKey) {
    setSelection({ ...selection, list: unselected, view: viewKey });
  }
  const listSelection = selection.view === viewKey ? selection.list : unselected;
  const setSelectedKey = useCallback(
    (key: string | null) =>
      setSelection({ key, arrival: chosen, list: collapsed(key), view: viewKey }),
    [viewKey],
  );
  const [handledAlert, setHandledAlert] = useState<string>();
  useLayoutEffect(() => {
    if (handledAlert !== undefined) {
      handledAlertRequests.add(handledAlert);
    }
  }, [handledAlert]);
  if (
    alert &&
    alert.requestId !== handledAlert &&
    !handledAlertRequests.has(alert.requestId) &&
    loadedListing
  ) {
    const found = loadedListing.entries.some((entry) => entry.key === alert.key);
    setHandledAlert(alert.requestId);
    setSelectedKey(found ? alert.key : NO_CONVERSATION);
    setActionError(found ? "" : "That conversation is no longer in the Inbox list.");
  }
  const searchRef = useRef<HTMLInputElement>(null);
  const searchFor = useCallback(
    (text: string) => {
      void navigate({
        search: (previous) => ({ ...previous, q: text === "" ? undefined : text }),
        replace: true,
      });
    },
    [navigate],
  );
  const showsReminded =
    !searching &&
    !unreadOnly &&
    category === undefined &&
    folder === undefined &&
    mailboxId === undefined &&
    (unified === undefined || unified === "inbox");
  const reminders = useQuery({
    ...remindersQuery,
    enabled: unified === "reminders" || showsReminded,
  });
  const remindedEntries = useMemo(() => {
    if (!showsReminded) {
      return [];
    }
    const now = Date.now();
    return (reminders.data?.reminders ?? [])
      .filter(
        (reminder) =>
          Number(reminder.dueAt) <= now &&
          (unified === "inbox" || reminder.conversation.accountId === accountId),
      )
      .map((reminder) => listEntryOf(reminder.conversation));
  }, [showsReminded, reminders.data, unified, accountId]);
  const remindedKeys = useMemo(
    () => new Set(remindedEntries.map((entry) => entry.key)),
    [remindedEntries],
  );
  const dueByKey = useMemo(
    () =>
      new Map(
        (reminders.data?.reminders ?? []).map((reminder) => [
          threadKey(reminder.conversation.accountId, reminder.conversation.latest.threadId),
          new Date(Number(reminder.dueAt)),
        ]),
      ),
    [reminders.data],
  );
  const dueFor =
    unified === "reminders" || remindedKeys.size > 0
      ? (entry: ListEntry) =>
          unified === "reminders" || remindedKeys.has(entry.key)
            ? dueByKey.get(entry.key)
            : undefined
      : undefined;
  const [openedEntry, setOpenedEntry] = useState<ListEntry | null>(null);
  const entries = useMemo(
    () =>
      inboxRows(
        remindedEntries,
        searching || unreadOnly ? null : openedEntry,
        selectedKey,
        page.entries,
      ),
    [remindedEntries, openedEntry, selectedKey, page.entries, searching, unreadOnly],
  );
  const cursorEntry =
    selectedKey === NO_CONVERSATION
      ? undefined
      : (entries.find((entry) => entry.key === selectedKey) ?? entries[0]);
  const entryKeys = useMemo(() => entries.map((entry) => entry.key), [entries]);
  const selecting = isSelecting(listSelection);
  const chosenKeys = selectedKeysOf(listSelection, entryKeys, cursorEntry?.key);
  const chosenKeySet = new Set(chosenKeys);
  const targets = entries.filter((entry) => chosenKeySet.has(entry.key));
  const multiple = targets.length > 1;
  const surviving = selecting && targets.length === 1 ? targets[0] : undefined;
  const selected = surviving ?? cursorEntry;
  const { fetchNextPage, hasNextPage, isFetching, isFetchNextPageError } = conversationList.query;
  const canLoadOlder = !searching && hasNextPage && !isFetching && !isFetchNextPageError;
  const loadOlder = useMemo(
    () => (canLoadOlder ? () => void fetchNextPage() : undefined),
    [canLoadOlder, fetchNextPage],
  );
  const selectedIndex = entries.findIndex((entry) => entry.key === selected?.key);
  const arrival = selection.arrival;
  const neighbours = useMemo(
    () =>
      neighbourhood(entries, selectedIndex, arrival).map((entry) =>
        readerTarget(entry.accountId, entry.message.threadId, entry.message.subject),
      ),
    [entries, selectedIndex, arrival],
  );
  useEffect(() => {
    if (loadOlder && selectedIndex >= 0 && selectedIndex >= entries.length - LOAD_AHEAD_ROWS) {
      loadOlder();
    }
  }, [loadOlder, selectedIndex, entries.length]);
  const message = selected?.message;
  const selectedSignals = useQuery({
    ...threadSignalsQuery(selected?.accountId ?? 0, selected?.message.threadId ?? 0),
    enabled: selected !== undefined,
  });
  const codes = useMemo(() => codeSuggestions(selectedSignals.data), [selectedSignals.data]);
  const meetings = useMemo(() => meetingSuggestions(selectedSignals.data), [selectedSignals.data]);
  const detectedDates =
    message === undefined
      ? []
      : dateSuggestions(selectedSignals.data, new Date(Number(message.receivedAt)), new Date());
  const { suggestionStore } = shortcuts;
  const selectedAttachments = useMessageAttachments(
    selected?.accountId ?? 0,
    selected?.message.id ?? 0,
    selected?.message.bodyComplete === true && !multiple,
  );
  const attachmentActions = useAttachmentActions();
  const attachmentActionsRef = useRef(attachmentActions);
  useLayoutEffect(() => {
    attachmentActionsRef.current = attachmentActions;
  });
  const oneSelected = selected !== undefined && !multiple && (!selecting || targets.length === 1);
  const unsubscribeOffer = useQuery({
    ...threadUnsubscribeQuery(selected?.accountId ?? 0, selected?.message.threadId ?? 0),
    enabled: oneSelected,
  });
  const unsubscribeRow = useMemo(
    () => (oneSelected ? unsubscribeSuggestion(unsubscribeOffer.data) : undefined),
    [oneSelected, unsubscribeOffer.data],
  );
  const clearLink = useQuery({
    ...threadLinkQuery(selected?.accountId ?? 0, selected?.message.threadId ?? 0),
    enabled: oneSelected && selected?.message.bodyComplete === true,
  });
  const intentKey = [
    selected?.accountId ?? 0,
    selected?.message.threadId ?? 0,
    selected?.message.id ?? 0,
  ] as const;
  const bodyComplete = selected?.message.bodyComplete === true;
  useQuery({
    ...analyzeThreadQuery(...intentKey, bodyComplete),
    enabled: oneSelected && bodyComplete,
  });
  const selectedIntent = useQuery({ ...threadIntentQuery(...intentKey), enabled: oneSelected });
  const readingMessage = oneSelected && selectedIntent.data?.pending === true;
  const fromModel = useMemo(
    () => modelRows(oneSelected ? selectedIntent.data?.intent : undefined),
    [oneSelected, selectedIntent.data?.intent],
  );
  const linkRows = useMemo(
    () =>
      openLinkRows(
        oneSelected ? linkSuggestion(clearLink.data) : undefined,
        fromModel.openLink,
        unsubscribeRow !== undefined,
      ),
    [oneSelected, clearLink.data, fromModel.openLink, unsubscribeRow],
  );
  const selectedInvite = useQuery({
    ...threadInviteQuery(selected?.accountId ?? 0, selected?.message.threadId ?? 0),
    enabled: oneSelected,
  });
  const inviteRow = useMemo(
    () => (oneSelected ? calendarSuggestion(selectedInvite.data) : undefined),
    [oneSelected, selectedInvite.data],
  );
  const attachmentRows = useMemo(
    () => (oneSelected ? attachmentSuggestions(selectedAttachments.data) : []),
    [oneSelected, selectedAttachments.data],
  );
  const rsvpRows = useMemo(
    () => (oneSelected ? rsvpSuggestions(selectedInvite.data) : []),
    [oneSelected, selectedInvite.data],
  );
  const selectedAccountId = selected?.accountId ?? accountId;
  const accountLabelFor =
    merged && accounts.length > 1
      ? (id: number) => accounts.find((item) => item.id === id)?.appearance.name
      : undefined;
  const accountAppearanceFor =
    merged && accounts.length > 1
      ? (id: number) => accounts.find((item) => item.id === id)?.appearance
      : undefined;
  const account = accounts.find((item) => item.id === selectedAccountId);
  const selectedMailboxes = useQuery(mailboxesQuery(selectedAccountId)).data ?? noMailboxes;
  const rowAccounts = [...new Set(entries.map((entry) => entry.accountId))];
  const accountMailboxes = useQueries({
    queries: rowAccounts.map((id) => mailboxesQuery(id)),
  });
  const rowMailboxDetails = new Map(
    rowAccounts.map((id, index) => {
      const mailboxes = accountMailboxes[index]?.data ?? noMailboxes;
      return [
        id,
        {
          colors: starColors(mailboxes),
          spamId: mailboxes.find((mailbox) => mailbox.role === "spam")?.id,
        },
      ] as const;
    }),
  );
  const starColorFor = (entry: ListEntry) => {
    const colors = rowMailboxDetails.get(entry.accountId)?.colors;
    return colors ? starColorOf(entry.message.mailboxIds, colors) : undefined;
  };
  const subject = selecting ? targets[0] : selected;
  const accountOf = (id: number) => accounts.find((item) => item.id === id);
  const isStarred = (entry: ListEntry) =>
    entry.message.starred || starColorFor(entry) !== undefined;
  const isInSpam = (entry: ListEntry) => {
    const spamId = rowMailboxDetails.get(entry.accountId)?.spamId;
    return spamId !== undefined && entry.message.mailboxIds.includes(spamId);
  };
  const hasSpamMailbox = (entry: ListEntry) =>
    rowMailboxDetails.get(entry.accountId)?.spamId !== undefined;
  const organizeMutation = useOrganizeMessage();
  const organizeThread = useOrganizeThread();
  const organizeThreads = useOrganizeThreads();
  const createFolder = useCreateFolder();
  const { keepUnread } = useMarkReadOnOpen(
    selected,
    Boolean(account?.canOrganize) && !unreadOnly && !selecting && !replying,
  );
  const { lastChange, setLastChange } = useLastChange();
  let readerEmptyMessage = "Choose a conversation from the list to read it.";
  if (entries.length === 0) {
    readerEmptyMessage =
      page.total === 0 && page.coverage !== "complete"
        ? "Mail is still downloading. Messages appear here as they arrive."
        : `There are no messages to read in ${title}.`;
  }
  let organizeUnavailable: string | undefined;
  if (replying) {
    organizeUnavailable = "Close the message you are writing first.";
  } else if (multiple) {
    if (targets.some((entry) => !accountOf(entry.accountId)?.canOrganize)) {
      organizeUnavailable = "An account of the selected conversations cannot be organized.";
    }
  } else if (selecting && targets.length === 0) {
    organizeUnavailable = "None of the selected conversations is listed any more.";
  } else if (!subject) {
    organizeUnavailable = "No conversation is selected.";
  } else if (!accountOf(subject.accountId)?.canOrganize) {
    organizeUnavailable = "This account does not support organizing messages.";
  }
  let starUnavailable = organizeUnavailable;
  if (
    starUnavailable === undefined &&
    !(multiple ? targets : [subject]).every(
      (entry) => accountOf(entry?.accountId ?? -1)?.supportsStars,
    )
  ) {
    starUnavailable = "Stars are not available for this account yet.";
  }

  const spamMailboxId = selectedMailboxes.find((mailbox) => mailbox.role === "spam")?.id;
  const inboxMailboxId = selectedMailboxes.find((mailbox) => mailbox.role === "inbox")?.id;
  const subjectInInbox =
    inboxMailboxId !== undefined && subject?.message.mailboxIds.includes(inboxMailboxId);
  const messageInSpam = spamMailboxId !== undefined && message?.mailboxIds.includes(spamMailboxId);
  let spamUnavailable = organizeUnavailable;
  if (spamUnavailable === undefined) {
    if (multiple) {
      if (!targets.every(hasSpamMailbox)) {
        spamUnavailable = "An account of the selected conversations has no Spam mailbox.";
      }
    } else if (spamMailboxId === undefined) {
      spamUnavailable = "This account has no Spam mailbox.";
    }
  }

  async function sendThreadChange(
    request: Parameters<typeof organizeThread.mutateAsync>[0],
  ): Promise<OrganizeThreadOutcome | null> {
    setActionError("");
    try {
      return await organizeThread.mutateAsync(request);
    } catch (error) {
      setActionError(describeError(error));
      return null;
    }
  }

  function leavesView(change: Change): boolean {
    const viewedFolder = viewedMoveFolder(
      unified,
      mailboxId,
      spamMailboxId,
      category !== undefined ||
        mailboxes.find((item) => item.id === mailboxId)?.kind.kind === "category",
      folder !== undefined && mailboxId === undefined,
    );
    if (unreadOnly && change.kind === "setUnread" && !change.unread) {
      return true;
    }
    return (
      viewedFolder !== false &&
      ((change.kind === "move" && change.folder !== viewedFolder) ||
        change.kind === "moveToMailbox")
    );
  }

  async function organizeSelection(change: Change, summary: string): Promise<boolean> {
    const snapshot = selection;
    setActionError("");
    let outcome: OrganizedThreads;
    try {
      outcome = await organizeThreads.mutateAsync({
        threads: targets.map((entry) => ({
          accountId: entry.accountId,
          threadId: entry.message.threadId,
        })),
        change,
      });
    } catch (error) {
      setActionError(describeError(error));
      return false;
    }
    const uncertain = outcome.interrupted?.uncertain ?? [];
    const unsent = outcome.interrupted?.unsent ?? [];
    const [firstFailure] = outcome.failed;
    const problems: string[] = [];
    if (outcome.interrupted) {
      const clauses = [];
      if (uncertain.length > 0) {
        clauses.push(`${uncertain.length} may not have changed because their request failed`);
      }
      if (unsent.length > 0) {
        clauses.push(`${unsent.length} were not changed`);
      }
      problems.push(
        `Of ${targets.length} conversations, ${clauses.join(" and ")}. ${describeError(outcome.interrupted.error)}`,
      );
    }
    if (firstFailure) {
      problems.push(
        `${outcome.failed.length} conversations could not be changed. ${describeCommandError(firstFailure.error)}`,
      );
    }
    if (problems.length > 0) {
      setActionError(problems.join(" "));
    }
    const cursorKey = selected?.key ?? null;
    if (outcome.undo.length > 0) {
      setLastChange({
        summary: `${summary} (${targets.length - outcome.failed.length - uncertain.length - unsent.length} conversations)`,
        icon: organizeIcon(change),
        undo: outcome.undo,
        threadKey: cursorKey ?? targets[0].key,
      });
    }
    const failedKeys = new Set(
      [...outcome.failed, ...uncertain, ...unsent].map((thread) =>
        threadKey(thread.accountId, thread.threadId),
      ),
    );
    const applied = chosenKeys.filter((key) => !failedKeys.has(key));
    for (const key of keysKeptUnread(change, applied)) {
      keepUnread(key);
    }
    const removed = leavesView(change) ? applied : [];
    const landing =
      removed.length > 0 ? (landingAfterRemoval(entryKeys, removed) ?? null) : cursorKey;
    if (removed.length > 0) {
      setOpenedEntry(null);
      if (unified === "reminders" && landing === null) {
        leaveReminders();
      }
    }
    setSelection((previous) =>
      previous === snapshot
        ? { key: landing, arrival: chosen, list: collapsed(landing), view: viewKey }
        : previous,
    );
    return true;
  }

  async function organizeSelected(change: Change, summary: string): Promise<boolean> {
    if (multiple) {
      return organizeSelection(change, summary);
    }
    if (!subject) {
      return false;
    }
    return organizeEntry(subject, change, summary);
  }

  async function organizeEntry(
    entry: ListEntry,
    change: Change,
    summary: string,
  ): Promise<boolean> {
    const index = entries.findIndex((candidate) => candidate.key === entry.key);
    const neighbor = entries[index + 1] ?? entries[index - 1];
    const snapshot = selection;
    const outcome = await sendThreadChange({
      accountId: entry.accountId,
      threadId: entry.message.threadId,
      change,
    });
    if (outcome === null) {
      return false;
    }
    for (const key of keysKeptUnread(change, [entry.key])) {
      keepUnread(key);
    }
    if (outcome.kind === "recorded") {
      setLastChange({
        summary,
        icon: organizeIcon(change),
        undo: outcome.undo,
        threadKey: entry.key,
      });
    }
    if (entry.key !== selected?.key) {
      return true;
    }
    const removed = outcome.kind === "recorded" && leavesView(change);
    const landing = removed ? neighbor?.key : undefined;
    if (removed) {
      setOpenedEntry((opened) => (opened?.key === entry.key ? null : opened));
      if (unified === "reminders" && landing === undefined) {
        leaveReminders();
      }
    }
    setSelection((previous) => {
      if (previous !== snapshot) {
        return previous;
      }
      if (landing !== undefined) {
        return { key: landing, arrival: chosen, list: collapsed(landing), view: viewKey };
      }
      return isSelecting(previous.list)
        ? { ...previous, key: entry.key, list: collapsed(entry.key) }
        : previous;
    });
    return true;
  }

  function leaveReminders() {
    void navigate({ to: "/", search: {}, replace: true });
  }

  async function clearSelectedReminder(): Promise<boolean> {
    if (!subject) {
      return false;
    }
    setActionError("");
    const index = entries.findIndex((entry) => entry.key === subject.key);
    const neighbor = entries[index + 1] ?? entries[index - 1];
    try {
      const undo = await clearReminder(queryClient, subject.accountId, subject.message.threadId);
      setLastChange({
        summary: "Reminder removed and conversation moved to the Inbox",
        icon: "reminder",
        undo: [],
        reminder: {
          accountId: subject.accountId,
          threadId: subject.message.threadId,
          previousDueAt: undo.previousDueAt ?? null,
        },
        threadKey: subject.key,
      });
    } catch (error) {
      setActionError(describeError(error));
      return false;
    }
    if (unified === "reminders") {
      if (neighbor) {
        setSelectedKey(neighbor.key);
      } else {
        leaveReminders();
      }
    }
    return true;
  }

  function openEntry(key: string) {
    const entry = remindedEntries.find((candidate) => candidate.key === key);
    if (!entry) {
      return;
    }
    setOpenedEntry(entry);
    clearReminder(queryClient, entry.accountId, entry.message.threadId).catch((error: unknown) =>
      setActionError(describeError(error)),
    );
  }

  async function remindSelected(at: Date): Promise<boolean> {
    if (!subject) {
      return false;
    }
    setActionError("");
    const index = entries.findIndex((entry) => entry.key === subject.key);
    const neighbor = entries[index + 1] ?? entries[index - 1];
    try {
      const undo = await setReminder(queryClient, subject.accountId, subject.message.threadId, at);
      setLastChange({
        summary: `Reminder set for ${reminderTime.format(at)}`,
        icon: "reminder",
        undo: [],
        reminder: {
          accountId: subject.accountId,
          threadId: subject.message.threadId,
          previousDueAt: undo.previousDueAt ?? null,
        },
        threadKey: subject.key,
      });
    } catch (error) {
      setActionError(describeError(error));
      return false;
    }
    const inInbox =
      viewedMoveFolder(
        unified,
        mailboxId,
        spamMailboxId,
        category !== undefined ||
          mailboxes.find((item) => item.id === mailboxId)?.kind.kind === "category",
        folder !== undefined && mailboxId === undefined,
      ) === "inbox";
    if (inInbox && unified !== "reminders") {
      setOpenedEntry(null);
      if (neighbor) {
        setSelectedKey(neighbor.key);
      }
    }
    return true;
  }

  async function undoLastChange() {
    if (!lastChange) {
      return;
    }
    const finishUndo = beginLastChangeUndo(lastChange);
    if (!finishUndo) {
      return;
    }
    setActionError("");
    if (lastChange.reminder) {
      try {
        await restoreReminder(queryClient, lastChange.reminder);
      } catch (error) {
        setActionError(describeError(error));
        finishUndo();
        return;
      }
      finishUndo();
      if (settleUndo(lastChange, 0) === "superseded") {
        return;
      }
      setLastChange(null);
      setSelectedKey(lastChange.threadKey);
      return;
    }
    const remaining: typeof lastChange.undo = [];
    let firstError: unknown;
    for (const request of lastChange.undo) {
      try {
        await organizeMutation.mutateAsync(request);
      } catch (error) {
        firstError ??= error;
        remaining.push(request);
      }
    }
    finishUndo();
    if (remaining.length > 0) {
      setActionError(
        `${remaining.length} of ${lastChange.undo.length} changes could not be undone. ${describeError(firstError)}`,
      );
    } else {
      announceUndone(lastChange);
    }
    const settlement = settleUndo(lastChange, remaining.length);
    if (settlement === "superseded") {
      return;
    }
    if (settlement === "retry") {
      setLastChange({ ...lastChange, undo: remaining });
      return;
    }
    setLastChange(null);
    setSelectedKey(lastChange.threadKey);
  }

  const allInSpam = multiple && targets.every(isInSpam);
  const reportSpam = () => {
    if (multiple ? allInSpam : messageInSpam) {
      return organizeSelected({ kind: "move", folder: "inbox" }, "Marked as not spam");
    }
    return organizeSelected({ kind: "move", folder: "spam" }, "Reported as spam");
  };
  const archive = () => organizeSelected({ kind: "move", folder: "archive" }, "Archived");
  const trash = () => organizeSelected({ kind: "move", folder: "trash" }, "Moved to trash");
  const markRead = () => organizeSelected({ kind: "setUnread", unread: false }, "Marked as read");
  const markUnread = () =>
    organizeSelected({ kind: "setUnread", unread: true }, "Marked as unread");
  const allRead = allHave(targets.map((entry) => entry.unreadCount === 0));
  const toggleRead = () => {
    if (multiple ? !allRead : (subject?.unreadCount ?? 0) > 0) {
      return markRead();
    }
    return markUnread();
  };
  const messageStarred = Boolean(
    subject && (subject.message.starred || starColorFor(subject) !== undefined),
  );
  const toggleStar = () => {
    if (!subject) {
      return;
    }
    const starred = multiple ? !allHave(targets.map(isStarred)) : !messageStarred;
    return organizeSelected(
      { kind: "setStarred", starred },
      starred ? "Starred" : "Removed the star",
    );
  };
  const createFolderFor = (name: string) =>
    createFolder.mutateAsync({ accountId: selectedAccountId, name });
  function moveToFolder(folder: Pick<Mailbox_Serialize, "id" | "name">): Promise<boolean> {
    return organizeSelected(
      { kind: "moveToMailbox", mailboxId: folder.id },
      `Moved to ${folder.name}`,
    );
  }
  const reply = async (mode: ReplyMode) => {
    const original =
      pinnedReply ??
      (message && {
        accountId: selectedAccountId,
        threadId: message.threadId,
        messageId: message.id,
        subject: message.subject,
      });
    if (!original || preparingReply.current) {
      return;
    }
    preparingReply.current = true;
    setActionError("");
    try {
      const failure = await composer.startReply(original, mode);
      if (failure) {
        setActionError(failure);
      }
    } finally {
      preparingReply.current = false;
    }
  };
  function openRowMenu(entry: ListEntry, anchor?: HTMLElement) {
    const useSelection = multiple && chosenKeySet.has(entry.key);
    const menuTargets = useSelection ? targets : [entry];
    const canOrganize =
      !hasPendingUndo() &&
      !organizeThread.isPending &&
      !organizeThreads.isPending &&
      menuTargets.every((target) => accountOf(target.accountId)?.canOrganize);
    const unread = menuTargets.some((target) => target.unreadCount > 0);
    const starred = menuTargets.every(isStarred);
    const inSpam = menuTargets.every(isInSpam);

    function item(text: string, change: Change, summary: string, enabled = true): NativeMenuItem {
      return {
        kind: "item",
        text,
        enabled: canOrganize && enabled,
        action: () => {
          if (hasPendingUndo()) {
            return;
          }
          if (useSelection) {
            void organizeSelection(change, summary);
          } else {
            void organizeEntry(entry, change, summary);
          }
        },
      };
    }

    const items: NativeMenuItem[] = [
      item(
        unread ? "Mark as read" : "Mark as unread",
        { kind: "setUnread", unread: !unread },
        unread ? "Marked as read" : "Marked as unread",
      ),
      item(
        starred ? "Unstar" : "Star",
        { kind: "setStarred", starred: !starred },
        starred ? "Removed the star" : "Starred",
        menuTargets.every((target) => accountOf(target.accountId)?.supportsStars),
      ),
      { kind: "separator" },
      item("Archive", { kind: "move", folder: "archive" }, "Archived"),
      item(
        inSpam ? "Not spam" : "Report spam",
        { kind: "move", folder: inSpam ? "inbox" : "spam" },
        inSpam ? "Marked as not spam" : "Reported as spam",
        menuTargets.every(hasSpamMailbox),
      ),
      item("Move to trash", { kind: "move", folder: "trash" }, "Moved to trash"),
    ];
    void popUpMenu(items, anchor).catch(() => undefined);
  }

  const updatePosition = (apply: (previous: ListPosition) => ListPosition, move?: ListMove) => {
    setSelection((previous) => {
      const next = apply(previous);
      if (next === previous) {
        return previous;
      }
      if (next.list === previous.list) {
        return { ...previous, key: next.key };
      }
      return { ...next, arrival: move ? arrivalAfter(move) : chosen, view: viewKey };
    });
  };
  const listNavigation = useListNavigation({
    keys: entryKeys,
    cursor: selected?.key,
    selection: listSelection,
    update: updatePosition,
    rowSelector: (key) => `[data-message="${key}"]`,
    emptyReason: "There are no conversations.",
  });
  const chooseRow = (key: string, modifiers: RowModifiers) => {
    listNavigation.chooseRow(key, modifiers);
    if (!modifiers.extend && !modifiers.toggle) {
      openEntry(key);
    }
  };
  const listUnavailable = (id: CommandId): string | undefined => {
    if (id === "search") {
      return undefined;
    }
    if (multiple && (id === "reply" || id === "replyAll" || id === "forward")) {
      return "Several conversations are selected.";
    }
    return message ? undefined : "No message is selected.";
  };
  const listEntries: [CommandId, () => void][] = [
    ["search", () => searchRef.current?.focus()],
    ["reply", () => reply("reply")],
    ["replyAll", () => reply("all")],
    ["forward", () => reply("forward")],
  ];
  const organizeEntries: [CommandId, () => void][] = [
    ["archive", () => void archive()],
    ["trash", () => void trash()],
    ["toggleRead", () => void toggleRead()],
    ["markRead", () => void markRead()],
    ["markUnread", () => void markUnread()],
  ];
  const unreadSelected = multiple ? !allRead : (subject?.unreadCount ?? 0) > 0;
  const starredSelected = multiple ? allHave(targets.map(isStarred)) : messageStarred;
  const inSpamSelected = multiple ? allInSpam : messageInSpam;
  const stateTitles: Partial<Record<CommandId, string>> = {
    toggleRead: unreadSelected ? "Mark as read" : "Mark as unread",
    star: starredSelected ? "Unstar" : "Star",
    spam: inSpamSelected ? "Not spam" : "Report spam",
  };
  const remindUnavailable = replying
    ? organizeUnavailable
    : multiple
      ? "Remind me works on one conversation at a time."
      : !subject
        ? "No conversation is selected."
        : subjectInInbox
          ? undefined
          : "Only Inbox conversations can be reminded.";
  const spamEntries: [CommandId, () => void][] = [["spam", () => void reportSpam()]];
  const starEntries: [CommandId, () => void][] = [["star", () => void toggleStar()]];
  const answerInvitation = useCallback(
    async (accountId: number, threadId: number, answer: RsvpAnswer): Promise<string> => {
      const conversation = `${accountId}:${threadId}`;
      if (answeringInvitations.current.has(conversation)) {
        return "";
      }
      answeringInvitations.current.add(conversation);
      try {
        const queued = await sendRsvp(accountId, threadId, answer);
        composer.completeSend(queued, { key: -1, accountId });
        return "";
      } catch (error) {
        return describeError(error);
      } finally {
        answeringInvitations.current.delete(conversation);
      }
    },
    [composer],
  );
  const remindSelectedRef = useRef({ key: subject?.key, remind: remindSelected });
  useLayoutEffect(() => {
    remindSelectedRef.current = { key: subject?.key, remind: remindSelected };
  });
  const senderSearch = useMemo(
    () => (message ? senderSearchSuggestion(message.sender) : undefined),
    [message],
  );
  useEffect(
    () =>
      suggestionStore.register(
        [
          ...codes.map((code) => ({
            ...code,
            ...(fromModel.codeBoost?.value === code.value
              ? { boost: fromModel.codeBoost.boost }
              : {}),
            run: () => copyCode(code.value),
          })),
          ...linkRows.map((row) => ({ ...row, run: () => openDetectedLink(row.url) })),
          ...meetings.map((meeting) => ({ ...meeting, run: () => joinMeeting(meeting.url) })),
          ...(unsubscribeRow && selected
            ? [
                {
                  ...unsubscribeRow,
                  run: () => runUnsubscribe(selected.accountId, selected.message.threadId),
                },
              ]
            : []),
          ...(inviteRow && selected
            ? [{ ...inviteRow, run: () => openInvite(selected.accountId, inviteRow.attachmentId) }]
            : []),
          ...(selected
            ? rsvpRows.map((row) => ({
                ...row,
                run: () =>
                  answerInvitation(selected.accountId, selected.message.threadId, row.answer),
              }))
            : []),
          ...(remindUnavailable === undefined
            ? detectedDates.map((detected) => ({
                ...detected,
                run: async () => {
                  if (detected.at.getTime() <= Date.now()) {
                    return "That time has already passed";
                  }
                  if (remindSelectedRef.current.key !== subject?.key) {
                    return "Select the conversation again to set that reminder";
                  }
                  await remindSelectedRef.current.remind(detected.at);
                  return "";
                },
              }))
            : []),
          ...(selected
            ? attachmentRows.map((row) => ({
                ...row,
                run: () => runAttachment(attachmentActionsRef.current, selected.accountId, row),
              }))
            : []),
          ...(senderSearch
            ? [
                {
                  ...senderSearch,
                  run: async () => {
                    searchFor(senderSearch.query);
                    return "";
                  },
                },
              ]
            : []),
        ],
        fromModel.actionBoosts,
        readingMessage,
      ),
    [
      readingMessage,
      fromModel,
      linkRows,
      codes,
      meetings,
      suggestionStore,
      unsubscribeRow,
      inviteRow,
      rsvpRows,
      selected,
      answerInvitation,
      senderSearch,
      searchFor,
      attachmentRows,
      detectedDates,
      remindUnavailable,
      subject,
    ],
  );
  useShortcutActions([
    ...listEntries.map(
      ([id, run]) =>
        [
          id,
          {
            run,
            unavailable: listUnavailable(id),
          },
        ] as const,
    ),
    ...organizeEntries.map(
      ([id, run]) =>
        [
          id,
          {
            run,
            unavailable: organizeUnavailable,
            title: stateTitles[id],
            fallbackShortcut:
              id === "toggleRead" ? (unreadSelected ? "markRead" : "markUnread") : undefined,
          },
        ] as const,
    ),
    ...spamEntries.map(
      ([id, run]) => [id, { run, unavailable: spamUnavailable, title: stateTitles[id] }] as const,
    ),
    ...starEntries.map(
      ([id, run]) => [id, { run, unavailable: starUnavailable, title: stateTitles[id] }] as const,
    ),
    [
      "remind",
      {
        run: () =>
          ui.openPalettePage({
            kind: "remind",
            onRemind: remindSelected,
            onClear: subject && dueFor?.(subject) ? clearSelectedReminder : undefined,
          }),
        unavailable: remindUnavailable,
      },
    ],
    [
      "undo",
      {
        run: () => void undoLastChange(),
        unavailable: lastChange ? undefined : "There is no change to undo.",
      },
    ] as const,
  ]);
  return (
    <main
      ref={setWorkspace}
      className={replying ? "workspace workspace-replying" : "workspace"}
      style={{ "--list-width": `${listWidth}px` } as CSSProperties}
      onKeyDown={(event) => {
        const editing =
          event.target instanceof HTMLElement && event.target.closest("input,textarea,select");
        if (event.key === "Escape" && selecting && !event.defaultPrevented && !editing) {
          event.preventDefault();
          setSelectedKey(selected?.key ?? null);
        }
      }}
    >
      {actionError && <p role="alert">{actionError}</p>}
      {refreshError && (
        <p role="alert">
          {refreshError}
          {isFetchNextPageError && !searching && (
            <Button variant="outline" size="sm" onClick={() => void fetchNextPage()}>
              Try again
            </Button>
          )}
        </p>
      )}
      <div className="list-slot">
        <div className="list-slot-mail" inert={replying}>
          <Mailbox
            resizeHandle={
              <ResizeHandle
                label="Resize message list"
                width={listWidth}
                min={MIN_LIST_WIDTH}
                max={MAX_LIST_WIDTH}
                defaultWidth={DEFAULT_LIST_WIDTH}
                clamp={clampToWorkspace}
                preview={(width) => workspace?.style.setProperty("--list-width", `${width}px`)}
                onResize={setListWidth}
              />
            }
            page={page}
            title={title}
            accounts={accounts}
            scope={merged ? accountScope : { kind: "account", accountId }}
            account={merged ? { label: "All accounts" } : account}
            entries={entries}
            selected={selected}
            selectedKeys={chosenKeySet}
            selecting={selecting}
            accountLabelFor={accountLabelFor}
            accountAppearanceFor={accountAppearanceFor}
            starColorFor={starColorFor}
            dueFor={dueFor}
            remindedCount={remindedEntries.length}
            searchText={searchText}
            searchFor={searchFor}
            searching={searching && inbox.isFetching}
            loading={inbox.isPending}
            loadError={loadError}
            retry={() => void inbox.refetch()}
            unreadOnly={unreadOnly}
            loadOlder={loadOlder}
            showMoreResults={() => setSearchPages({ key: searchKey, pages: shownSearchPages + 1 })}
            focusRow={listNavigation.focusRow}
            chooseRow={chooseRow}
            openRowMenu={openRowMenu}
            searchRef={searchRef}
          />
        </div>
        {replying && <ComposerPanel />}
      </div>
      {multiple && !pinnedReply ? (
        <SelectionSummary
          count={targets.length}
          organizeUnavailable={organizeUnavailable}
          spamUnavailable={spamUnavailable}
          organizing={organizeThreads.isPending}
          allRead={allRead}
          allInSpam={allInSpam}
          archive={() => void archive()}
          trash={() => void trash()}
          reportSpam={() => void reportSpam()}
          toggleRead={() => void toggleRead()}
          clear={() => setSelectedKey(selected?.key ?? null)}
        />
      ) : (
        <MessageReader
          message={pinnedReply ? undefined : message}
          pinnedReply={pinnedReply}
          neighbours={pinnedReply ? [] : neighbours}
          stepping={!pinnedReply && arrival.kind === "stepped"}
          accountId={selectedAccountId}
          emptyMessage={readerEmptyMessage}
          organizeUnavailable={organizeUnavailable}
          organizing={organizeThread.isPending || organizeMutation.isPending}
          createFolder={createFolderFor}
          moveToFolder={moveToFolder}
          reply={(mode) => void reply(mode)}
        />
      )}
    </main>
  );
}

async function runUnsubscribe(accountId: number, threadId: number): Promise<string> {
  try {
    const result = await unsubscribe(accountId, threadId);
    if (result.queued) {
      appToasts.add({
        id: `send-${accountId}-${result.queued.id}`,
        timeout: 0,
        data: { send: { accountId, queued: result.queued } },
      });
    }
    return result.notice;
  } catch (error) {
    return describeError(error);
  }
}

async function runAttachment(
  actions: ReturnType<typeof useAttachmentActions>,
  accountId: number,
  row: AttachmentSuggestion,
): Promise<string> {
  const request = { accountId, attachmentId: row.attachmentId };
  try {
    if (row.action === "open") {
      await actions.open.mutateAsync(request);
      return "";
    }
    await actions.download.mutateAsync(request);
    return `Downloaded ${row.fileName}`;
  } catch (error) {
    return describeError(error);
  }
}
