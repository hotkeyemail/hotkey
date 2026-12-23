import { Button } from "@hotkey/ui";
import { useIsMutating, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, useLocation } from "@tanstack/react-router";
import {
  type CSSProperties,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { resolveScope } from "../../lib/account-scope";
import {
  chosenChangeKey,
  type ListEntry,
  type Listing,
  type ListScope,
  listEntryOf,
  threadKey,
} from "../../lib/conversations";
import { describeError } from "../../lib/error";
import { starColorOf, starColors } from "../../lib/folders";
import { mailboxesQuery } from "../../lib/mailboxes";
import { type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import { hasPendingUndo, subscribePendingUndo } from "../../lib/organize-undo";
import {
  clearReminder,
  inboxRows,
  remindersQuery,
  restoreReminder,
  setReminder,
} from "../../lib/reminders";
import { searchScope } from "../../lib/search";
import { sendHandoff } from "../../lib/send-handoff";
import type { CommandId } from "../../lib/shortcuts";
import type { Mailbox_Serialize, ReplyMode } from "../../lib/tauri/generated/bindings";
import { isMergedList, listTitle, moveSource } from "../../lib/viewed-list";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerPlacement } from "../composer/hooks/use-composer-placement";
import { useComposerState } from "../composer/hooks/use-composer-state";
import { ComposerPanel } from "../composer/panel";
import { useOverlays } from "../dialogs/hooks/use-overlays";
import type { RowModifiers } from "../list-navigation/helpers/list-step";
import { useListNavigation } from "../list-navigation/hooks/use-list-navigation";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { ResizeHandle } from "../shell/resize-handle";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import {
  type ActionFacts,
  type ConversationAction,
  describeConversationActions,
  describeRowMenu,
  describeSelectionPanel,
  type InboxPorts,
  type InboxSnapshot,
  type RowAction,
  remindAction,
  runConversationAction,
} from "./helpers/conversation-actions";
import {
  changeSelection,
  type InboxListing,
  type PositionStep,
  readPosition,
  startPosition,
  stepPosition,
} from "./helpers/list-position";
import { undoChange } from "./helpers/undo-change";
import { useAttachmentActions } from "./hooks/use-attachment-actions";
import { useConversationList } from "./hooks/use-conversation-list";
import { useConversationSuggestions } from "./hooks/use-conversation-suggestions";
import { useLastChange } from "./hooks/use-last-change";
import { useMarkReadOnOpen } from "./hooks/use-mark-read-on-open";
import { useOrganizeMessage } from "./hooks/use-organize-message";
import { useOrganizeThread } from "./hooks/use-organize-thread";
import { useOrganizeThreads } from "./hooks/use-organize-threads";
import { usePrefetchSenderLogos } from "./hooks/use-prefetch-sender-logos";
import { useSearchResults } from "./hooks/use-search-results";
import { clampListWidth, DEFAULT_LIST_WIDTH, MAX_LIST_WIDTH, MIN_LIST_WIDTH } from "./list-width";
import { Mailbox } from "./mailbox";
import { MessageReader } from "./reader";
import { SelectionSummary } from "./selection-summary";
import { MailboxUnavailable } from "./unavailable";

const Route = getRouteApi("/_app/");
const noMailboxes: Mailbox_Serialize[] = [];

export function InboxRoute() {
  const page = Route.useLoaderData();
  const alert = useLocation({ select: (location) => location.state.inboxAlert });
  const overlays = useOverlays();
  if (page === null) {
    return (
      <main className="empty-state">
        <h1>No account connected</h1>
        <p>Connect Gmail to download and read your mail.</p>
        <Button onClick={() => overlays.open({ kind: "connectAccount" })}>Connect Gmail</Button>
      </main>
    );
  }
  if (page.mailUnavailable) {
    return <MailboxUnavailable accountId={page.accountId} />;
  }
  return (
    <Inbox
      key={JSON.stringify(page.list)}
      alert={alert}
      accountId={page.accountId}
      list={page.list}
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
  /** The list being shown. Search covers its account, or every account when it merges them. */
  list: ListScope;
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

const handledAlertRequests = new Set<string>();

function Inbox({ alert, accountId, list, searchText, unreadOnly }: InboxProps) {
  const { stored } = useUiPreferences();
  const overlays = useOverlays();
  const queryClient = useQueryClient();
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const mailboxes = useQuery(mailboxesQuery(accountId)).data ?? noMailboxes;
  const merged = isMergedList(list);
  const inReminders = list.kind === "reminders";
  const searching = searchText !== undefined;
  const title = searching ? "Search" : listTitle(list, mailboxes);
  const accountScope = resolveScope(
    accounts.map((item) => item.id),
    stored.values.lastViewedAccountId,
  );
  const conversationList = useConversationList(list, unreadOnly, !searching);
  const search = useSearchResults(searchScope(merged, accountId), searchText, unreadOnly);
  const inbox = searching ? search.query : conversationList.query;
  const loadedListing = searching ? search.listing : conversationList.listing;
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
  const replying = useComposerPlacement() === "reply";
  const preparingReply = useRef(false);
  const { reply: activeReply } = useComposerState();
  const pinnedReply = replying ? activeReply?.target : undefined;
  const navigate = Route.useNavigate();
  const refreshError = inbox.isError && loadedListing ? describeError(inbox.error) : "";
  const loadError = inbox.isError && !loadedListing ? describeError(inbox.error) : "";
  const [position, setPosition] = useState(() => startPosition({ searchText, unreadOnly }));
  const chosenKey = position.selection.key;
  const [handledAlert, setHandledAlert] = useState<string>();
  useLayoutEffect(() => {
    if (handledAlert !== undefined) {
      handledAlertRequests.add(handledAlert);
    }
  }, [handledAlert]);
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
    (list.kind === "unifiedInbox" || (list.kind === "mailbox" && list.mailboxId === undefined));
  const reminders = useQuery({
    ...remindersQuery(unreadOnly),
    enabled: inReminders || showsReminded,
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
          (merged || reminder.conversation.accountId === accountId),
      )
      .map((reminder) => listEntryOf(reminder.conversation));
  }, [showsReminded, reminders.data, merged, accountId]);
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
    inReminders || remindedKeys.size > 0
      ? (entry: ListEntry) =>
          inReminders || remindedKeys.has(entry.key) ? dueByKey.get(entry.key) : undefined
      : undefined;
  const [openedEntry, setOpenedEntry] = useState<ListEntry | null>(null);
  const entries = useMemo(
    () =>
      inboxRows(
        remindedEntries,
        searching || unreadOnly ? null : openedEntry,
        chosenKey,
        page.entries,
      ),
    [remindedEntries, openedEntry, chosenKey, page.entries, searching, unreadOnly],
  );
  const listing: InboxListing = { view: { searchText, unreadOnly }, rows: entries };
  const step = (taken: PositionStep) =>
    setPosition((current) => stepPosition(current, listing, taken));
  const answers = readPosition(position, listing);
  const { open, targets, selecting, neighbours, needsOlder } = answers;
  if (answers.position !== position) {
    setPosition(answers.position);
  }
  if (
    alert &&
    alert.requestId !== handledAlert &&
    !handledAlertRequests.has(alert.requestId) &&
    loadedListing
  ) {
    const found = loadedListing.entries.some((entry) => entry.key === alert.key);
    setHandledAlert(alert.requestId);
    step(
      found
        ? { kind: "choose", key: alert.key, modifiers: { extend: false, toggle: false } }
        : { kind: "openNothing" },
    );
    setActionError(found ? "" : "That conversation is no longer in the Inbox list.");
  }
  const entryKeys = useMemo(() => entries.map((entry) => entry.key), [entries]);
  const targetKeys = new Set(targets.map((entry) => entry.key));
  const multiple = targets.length > 1;
  const { fetchNextPage, hasNextPage, isFetching, isFetchNextPageError } = conversationList.query;
  const canLoadOlder = !searching && hasNextPage && !isFetching && !isFetchNextPageError;
  const loadOlder = useMemo(
    () => (canLoadOlder ? () => void fetchNextPage() : undefined),
    [canLoadOlder, fetchNextPage],
  );
  useEffect(() => {
    if (loadOlder && needsOlder) {
      loadOlder();
    }
  }, [loadOlder, needsOlder]);
  const message = open?.message;
  const openAccountId = open?.accountId ?? accountId;
  const accountLabelFor =
    merged && accounts.length > 1
      ? (id: number) => accounts.find((item) => item.id === id)?.appearance.name
      : undefined;
  const accountAppearanceFor =
    merged && accounts.length > 1
      ? (id: number) => accounts.find((item) => item.id === id)?.appearance
      : undefined;
  const account = accounts.find((item) => item.id === openAccountId);
  const rowAccounts = [...new Set(entries.map((entry) => entry.accountId))];
  const accountMailboxes = useQueries({
    queries: rowAccounts.map((id) => mailboxesQuery(id)),
  });
  const rowMailboxes = new Map(
    rowAccounts.map((id, index) => [id, accountMailboxes[index]?.data ?? noMailboxes]),
  );
  const rowStarColors = new Map([...rowMailboxes].map(([id, boxes]) => [id, starColors(boxes)]));
  const starColorFor = (entry: ListEntry) => {
    const colors = rowStarColors.get(entry.accountId);
    return colors ? starColorOf(entry.message.mailboxIds, colors) : undefined;
  };
  const organizeMutation = useOrganizeMessage();
  const organizeThread = useOrganizeThread();
  const organizeThreads = useOrganizeThreads();
  const { keepUnread } = useMarkReadOnOpen(
    open,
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
  const undoRunning = useSyncExternalStore(subscribePendingUndo, hasPendingUndo);
  // Counted across screens: changing the list remounts this one while a change is still saving.
  const saving = useIsMutating({ mutationKey: chosenChangeKey }) > 0;
  const facts: ActionFacts = {
    targets,
    selecting,
    accounts,
    mailboxes: rowMailboxes,
    replying,
    undoRunning,
    saving,
    waitsForSave: false,
  };
  const actions = describeConversationActions(facts);
  // A native row menu stays open across renders, so it reads the facts from here.
  const latestFacts = useRef(facts);
  useLayoutEffect(() => {
    latestFacts.current = facts;
  });

  const snapshot: InboxSnapshot = {
    order: entryKeys,
    cursor: open?.key ?? null,
    selection: position.selection,
    inReminders,
    unreadOnly,
    moveSource: moveSource(list, mailboxes),
  };
  const ports: InboxPorts = {
    undoRunning: hasPendingUndo,
    organizeThread: organizeThread.mutateAsync,
    organizeThreads: organizeThreads.mutateAsync,
    setReminder: ({ accountId, threadId }, at) => setReminder(queryClient, accountId, threadId, at),
    clearReminder: ({ accountId, threadId }) => clearReminder(queryClient, accountId, threadId),
    report: setActionError,
    record: setLastChange,
    keepUnread,
    releaseOpened: (key) =>
      setOpenedEntry((opened) => (key === undefined || opened?.key === key ? null : opened)),
    select: (update) => setPosition((current) => changeSelection(current, update)),
    leaveReminders: () => void navigate({ to: "/", search: {}, replace: true }),
  };
  const run = (action: ConversationAction) => runConversationAction(ports, snapshot, action);

  async function clearTargetReminder(): Promise<boolean> {
    const [target] = targets;
    return target ? run({ kind: "clearReminder", entry: target }) : false;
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

  async function remindTarget(at: Date): Promise<boolean> {
    const [target] = targets;
    return target ? run(remindAction(target, at)) : false;
  }

  async function undoLastChange(): Promise<void> {
    if (!lastChange) {
      return;
    }
    await undoChange(
      {
        ...ports,
        organizeMessage: organizeMutation.mutateAsync,
        restoreReminder: (request) => restoreReminder(queryClient, request),
        record: setLastChange,
      },
      lastChange,
    );
  }

  function moveToFolder(folder: Pick<Mailbox_Serialize, "id" | "name">): Promise<boolean> {
    return run({
      kind: "organize",
      entries: targets,
      change: { kind: "moveToMailbox", mailboxId: folder.id },
      summary: `Moved to ${folder.name}`,
    });
  }
  const reply = async (mode: ReplyMode) => {
    const original =
      pinnedReply ??
      (message && {
        accountId: openAccountId,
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
    const menu = describeRowMenu(entry, () => ({
      ...latestFacts.current,
      undoRunning: hasPendingUndo(),
    }));

    function item(name: RowAction) {
      const { title, unavailable } = menu.actions[name];
      return {
        kind: "item",
        text: title,
        enabled: unavailable === undefined,
        action: () => {
          const chosenAction = menu.choose(name);
          if (chosenAction) {
            void run(chosenAction);
          }
        },
      } satisfies NativeMenuItem;
    }

    const items: NativeMenuItem[] = [
      item("toggleRead"),
      item("star"),
      { kind: "separator" },
      item("archive"),
      item("spam"),
      item("trash"),
    ];
    void popUpMenu(items, anchor).catch(() => undefined);
  }

  const listNavigation = useListNavigation({
    keys: entryKeys,
    cursor: open?.key,
    step,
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
  const describedEntries = [
    ["archive", actions.archive],
    ["trash", actions.trash],
    ["toggleRead", actions.toggleRead],
    ["markRead", actions.markRead],
    ["markUnread", actions.markUnread],
    ["spam", actions.spam],
    ["star", actions.star],
  ] as const;
  // The catalog names the other commands. These three are named after what they would do now.
  const stateTitles: Partial<Record<CommandId, string>> = {
    toggleRead: actions.toggleRead.title,
    spam: actions.spam.title,
    star: actions.star.title,
  };
  const attachmentActions = useAttachmentActions();
  useConversationSuggestions(
    {
      targets,
      run,
      search: searchFor,
      showQueuedSend: sendHandoff.show,
      openFile: attachmentActions.open.mutateAsync,
      downloadFile: attachmentActions.download.mutateAsync,
    },
    actions.remind.unavailable === undefined,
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
    ...describedEntries.map(
      ([id, described]) =>
        [
          id,
          {
            run: () => void run(described.action),
            unavailable: described.unavailable,
            title: stateTitles[id],
            fallbackShortcut: id === "toggleRead" ? actions.toggleRead.direction : undefined,
          },
        ] as const,
    ),
    [
      "remind",
      {
        run: () =>
          overlays.addPage({
            kind: "remind",
            onRemind: remindTarget,
            onClear: targets[0] && dueFor?.(targets[0]) ? clearTargetReminder : undefined,
          }),
        unavailable: actions.remind.unavailable,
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
          step({ kind: "endSelection" });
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
            selected={open}
            selectedKeys={targetKeys}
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
            showMoreResults={search.showMore}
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
          panel={describeSelectionPanel(facts)}
          perform={(action) => void run(action)}
          clear={() => step({ kind: "endSelection" })}
        />
      ) : (
        <MessageReader
          message={pinnedReply ? undefined : message}
          pinnedReply={pinnedReply}
          neighbours={pinnedReply ? [] : neighbours}
          stepping={!pinnedReply && answers.stepping}
          accountId={openAccountId}
          emptyMessage={readerEmptyMessage}
          moveUnavailable={actions.move.unavailable}
          moveToFolder={moveToFolder}
          reply={(mode) => void reply(mode)}
        />
      )}
    </main>
  );
}
