import { Button } from "@hotkey/ui";
import { keepPreviousData, type UseQueryResult, useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useCallback, useEffect, useRef, useState } from "react";
import { describeError } from "../../lib/error";
import { useCreateLabel } from "../../lib/labels";
import { useAccounts, useOrganizeMessage } from "../../lib/mail";
import { mailboxesQuery, mailboxNavigation, mailPageQuery, viewTitle } from "../../lib/mailboxes";
import { useLastChange } from "../../lib/organize-undo";
import { type MailListing, searchQuery } from "../../lib/search";
import type { CommandId } from "../../lib/shortcuts/core";
import type {
  Change,
  Mailbox_Serialize,
  OrganizeOutcome,
  OrganizeRequest,
  PagePosition,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { useComposerControls } from "../composer/provider";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { Mailbox } from "./mailbox";
import { MessageReader } from "./reader";
import { scrollRowIntoView } from "./scroll";
import { MailboxUnavailable } from "./unavailable";
import { useMarkReadOnOpen } from "./use-mark-read-on-open";

const Route = getRouteApi("/_app/");
const noMailboxes: Mailbox_Serialize[] = [];

export function InboxRoute() {
  const page = Route.useLoaderData();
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
  // Switching account or mailbox starts a fresh list; paging, searching and the unread
  // filter stay within one.
  return (
    <Inbox
      key={`${page.accountId}:${page.mailboxId}`}
      accountId={page.accountId}
      mailboxId={page.mailboxId}
      page={page.page}
      searchText={page.searchText}
      unreadOnly={page.unreadOnly}
    />
  );
}

type InboxProps = {
  accountId: number;
  /** The mailbox being shown, or `undefined` for the Inbox. */
  mailboxId: number | undefined;
  page: PagePosition;
  /** Search text. While set, the list shows results from the whole account. */
  searchText: string | undefined;
  /** Rust lists only unread messages. */
  unreadOnly: boolean;
};

/** Shown while a view has no data: loading, or failed without anything older to keep. */
const emptyListing: MailListing = {
  messages: [],
  total: 0,
  coverage: "notStarted",
  older: null,
  newer: null,
};

function Inbox({ accountId, mailboxId, page: position, searchText, unreadOnly }: InboxProps) {
  const ui = useUiPreferences();
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const mailboxes = useQuery(mailboxesQuery(accountId)).data ?? noMailboxes;
  const title = searchText === undefined ? viewTitle(mailboxes, mailboxId) : "Search";
  const { labels } = mailboxNavigation(mailboxes);
  const searching = searchText !== undefined;
  const mailboxPage = useQuery({
    ...mailPageQuery(accountId, mailboxId, position, unreadOnly),
    enabled: !searching,
  });
  // Typing changes the search many times a second; the previous results stay visible
  // until the next ones arrive instead of flashing an empty list.
  const searchResults = useQuery({
    ...searchQuery(accountId, searchText ?? "", unreadOnly),
    enabled: searching,
    placeholderData: keepPreviousData,
  });
  const inbox: UseQueryResult<MailListing> = searching ? searchResults : mailboxPage;
  const page = inbox.data ?? emptyListing;
  const [actionError, setActionError] = useState("");
  const shortcuts = useShortcuts();
  const navigate = Route.useNavigate();
  const showPage = (nextPosition: PagePosition) => {
    void navigate({ search: (previous) => ({ ...previous, page: nextPosition }) });
  };
  // A failed refresh keeps the last page visible and explains why it is not newer.
  const refreshError = inbox.isError && inbox.data ? describeError(inbox.error) : "";
  // With nothing to keep showing, the failure is explained where the list would be.
  const loadError = inbox.isError && !inbox.data ? describeError(inbox.error) : "";
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  // Typing in the search box and the Unread tab change the address, so the view survives
  // a reload and back/forward. Typing replaces the entry instead of adding one per pause.
  const searchFor = useCallback(
    (text: string) => {
      void navigate({
        search: (previous) => ({ ...previous, q: text === "" ? undefined : text, page: undefined }),
        replace: true,
      });
    },
    [navigate],
  );
  const showUnreadOnly = (unread: boolean) => {
    void navigate({
      search: (previous) => ({ ...previous, unread: unread ? true : undefined, page: undefined }),
    });
  };
  const messages = page.messages;
  const message = messages.find((item) => item.id === selectedId) ?? messages[0];
  const account = accounts.find((item) => item.id === accountId);
  const organizeMutation = useOrganizeMessage();
  const createLabel = useCreateLabel();
  // Not while only unread mail is listed: a message that left the list when it was read
  // would hand the selection to the next one, which would be read and vanish in turn.
  useMarkReadOnOpen(accountId, message, Boolean(account?.canOrganize) && !unreadOnly);
  // Only the latest recorded change can be undone, and undoing it is not itself undoable.
  // Held in the query cache, not here, so it survives switching mailbox or account.
  const { lastChange, setLastChange } = useLastChange();
  // What the reader says when nothing is open, from the state of the list and the sync.
  let readerEmptyMessage = "Choose a message from the list to read it.";
  if (messages.length === 0) {
    readerEmptyMessage =
      page.total === 0 && page.coverage !== "complete"
        ? "Mail is still downloading. Messages appear here as they arrive."
        : `There are no messages to read in ${title}.`;
  }
  let organizeUnavailable: string | undefined;
  if (!message) {
    organizeUnavailable = "No message is selected.";
  } else if (!account?.canOrganize) {
    organizeUnavailable = "This account does not support organizing messages.";
  }
  // Stars and labels are memberships of labelled mailboxes; folder accounts have no such thing yet.
  let labelsUnavailable = organizeUnavailable;
  if (labelsUnavailable === undefined && !account?.supportsLabels) {
    labelsUnavailable = "Stars and labels are not available for this account yet.";
  }

  // Spam is a mailbox the provider lists; without one a message cannot be reported.
  const spamMailboxId = mailboxes.find((mailbox) => mailbox.role === "spam")?.id;
  const messageInSpam = spamMailboxId !== undefined && message?.mailboxIds.includes(spamMailboxId);
  let spamUnavailable = organizeUnavailable;
  if (spamUnavailable === undefined && spamMailboxId === undefined) {
    spamUnavailable = "This account has no Spam mailbox.";
  }

  async function sendOrganize(request: OrganizeRequest): Promise<OrganizeOutcome | null> {
    setActionError("");
    try {
      return await organizeMutation.mutateAsync(request);
    } catch (error) {
      setActionError(describeError(error));
      return null;
    }
  }

  async function organizeSelected(change: Change, summary: string) {
    if (!message) {
      return;
    }
    // A message that leaves the inbox hands the selection to its neighbor
    // instead of letting it jump back to the top of the list.
    const index = messages.findIndex((item) => item.id === message.id);
    const neighbor = messages[index + 1] ?? messages[index - 1];
    const outcome = await sendOrganize({ accountId, messageId: message.id, change });
    if (outcome?.kind !== "recorded") {
      return;
    }
    setLastChange({ summary, undo: outcome.undo });
    const viewedFolder = mailboxId === undefined ? "inbox" : mailboxId === spamMailboxId && "spam";
    const leftView =
      change.kind === "move" && viewedFolder !== false && change.folder !== viewedFolder;
    if (leftView && neighbor) {
      setSelectedId(neighbor.id);
    }
  }

  async function undoLastChange() {
    if (!lastChange) {
      return;
    }
    const outcome = await sendOrganize(lastChange.undo);
    if (outcome === null) {
      return;
    }
    setLastChange(null);
    setSelectedId(lastChange.undo.messageId);
  }

  const reportSpam = () => {
    if (messageInSpam) {
      return organizeSelected({ kind: "move", folder: "inbox" }, "Marked as not spam");
    }
    return organizeSelected({ kind: "move", folder: "spam" }, "Reported as spam");
  };
  const archive = () => organizeSelected({ kind: "move", folder: "archive" }, "Archived");
  const trash = () => organizeSelected({ kind: "move", folder: "trash" }, "Moved to trash");
  const markRead = () => organizeSelected({ kind: "setUnread", unread: false }, "Marked as read");
  const markUnread = () =>
    organizeSelected({ kind: "setUnread", unread: true }, "Marked as unread");
  const toggleRead = () => {
    if (message?.unread) {
      return markRead();
    }
    return markUnread();
  };
  const toggleStar = () => {
    if (!message) {
      return;
    }
    const starred = !message.starred;
    return organizeSelected(
      { kind: "setStarred", starred },
      starred ? "Starred" : "Removed the star",
    );
  };
  // Creates a label for the open message's account and puts it on that message, so the
  // person's intent ("a new label for this one") takes one step. Resolves to an error
  // message, or null on success.
  const createLabelFor = async (name: string): Promise<string | null> => {
    try {
      const mailboxId = await createLabel.mutateAsync({ accountId, name });
      toggleLabel({ id: mailboxId, name: name.trim(), role: null }, true);
      return null;
    } catch (error) {
      return describeError(error);
    }
  };
  const toggleLabel = (label: Mailbox_Serialize, apply: boolean) =>
    void organizeSelected(
      apply
        ? { kind: "addLabel", mailboxId: label.id }
        : { kind: "removeLabel", mailboxId: label.id },
      apply ? `Added the label ${label.name}` : `Removed the label ${label.name}`,
    );
  const reply = async (mode: ReplyMode) => {
    if (!message) {
      return;
    }
    setActionError("");
    const failure = await composer.startReply(accountId, message.id, mode);
    if (failure) {
      setActionError(failure);
    }
  };
  useEffect(() => {
    // Focusing a row would scroll it into view with an instant jump, so focus without scrolling
    // and animate the scroll ourselves.
    const revealMessageRow = (messageId: number) => {
      const row = document.querySelector<HTMLElement>(`[data-message="${messageId}"]`);
      const list = row?.closest<HTMLElement>(".inbox-list");
      if (!row || !list) {
        return;
      }
      row.focus({ preventScroll: true });
      scrollRowIntoView(list, row, ui.motion);
    };
    const move = (id: CommandId) => {
      const index = Math.max(
        0,
        messages.findIndex((item) => item.id === message?.id),
      );
      let next = index;
      if (id === "first") {
        next = 0;
      } else if (id === "last") {
        next = messages.length - 1;
      } else {
        next = Math.max(0, Math.min(messages.length - 1, index + (id === "next" ? 1 : -1)));
      }
      const target = messages[next];
      if (!target) {
        return;
      }
      setSelectedId(target.id);
      revealMessageRow(target.id);
    };
    const entries: [CommandId, () => void][] = [
      [
        "listTop",
        () => {
          move("first");
          const list = document.querySelector<HTMLElement>(".inbox-list");
          if (list) {
            list.scrollTop = 0;
          }
        },
      ],
      ["search", () => searchRef.current?.focus()],
      ["next", () => move("next")],
      ["previous", () => move("previous")],
      ["first", () => move("first")],
      ["last", () => move("last")],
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
    const spamEntries: [CommandId, () => void][] = [["spam", () => void reportSpam()]];
    const starEntries: [CommandId, () => void][] = [["star", () => void toggleStar()]];
    const cleanups = [
      ...entries.map(([id, run]) =>
        shortcuts.register(id, {
          run,
          unavailable: id !== "search" && !message ? "No message is selected." : undefined,
        }),
      ),
      ...organizeEntries.map(([id, run]) =>
        shortcuts.register(id, { run, unavailable: organizeUnavailable }),
      ),
      ...spamEntries.map(([id, run]) =>
        shortcuts.register(id, { run, unavailable: spamUnavailable }),
      ),
      ...starEntries.map(([id, run]) =>
        shortcuts.register(id, { run, unavailable: labelsUnavailable }),
      ),
      shortcuts.register("undo", {
        run: () => void undoLastChange(),
        unavailable: lastChange ? undefined : "There is no change to undo.",
      }),
    ];
    return () =>
      cleanups.forEach((cleanup) => {
        cleanup();
      });
  });
  return (
    <main className="workspace">
      {actionError && <p role="alert">{actionError}</p>}
      {refreshError && <p role="alert">{refreshError}</p>}
      {lastChange && (
        // Fixed to the bottom of the window, so it never shifts the mailbox grid.
        <div role="status" className="shortcut-status">
          {lastChange.summary} locally.
          <Button
            variant="ghost"
            size="sm"
            title={shortcuts.label("undo")}
            onClick={() => void undoLastChange()}
          >
            Undo
          </Button>
        </div>
      )}
      <Mailbox
        page={page}
        title={title}
        account={account}
        messages={messages}
        message={message}
        searchText={searchText}
        searchFor={searchFor}
        searching={searching && inbox.isFetching}
        loading={inbox.isPending}
        loadError={loadError}
        retry={() => void inbox.refetch()}
        unreadOnly={unreadOnly}
        setUnreadOnly={showUnreadOnly}
        showPage={showPage}
        setSelectedId={setSelectedId}
        searchRef={searchRef}
      />
      <MessageReader
        message={message}
        accountId={accountId}
        emptyMessage={readerEmptyMessage}
        organizeUnavailable={organizeUnavailable}
        labelsUnavailable={labelsUnavailable}
        labels={labels}
        organizing={organizeMutation.isPending}
        archive={() => void archive()}
        trash={() => void trash()}
        reportSpam={() => void reportSpam()}
        inSpam={Boolean(messageInSpam)}
        spamUnavailable={spamUnavailable}
        createLabel={createLabelFor}
        toggleRead={() => void toggleRead()}
        developerMetrics={ui.developerMetrics}
        toggleStar={() => void toggleStar()}
        toggleLabel={toggleLabel}
        reply={(mode) => void reply(mode)}
        openCommands={() => ui.setOverlay("commands")}
      />
    </main>
  );
}
