import { Button } from "@hotkey/ui";
import { useSuspenseQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { describeError } from "../../lib/error";
import {
  inboxQuery,
  useAccounts,
  useOrganizeMessage,
  usePrepareReply,
  useSession,
  useToggleStar,
} from "../../lib/mail";
import type { CommandId } from "../../lib/shortcuts/core";
import type {
  Change,
  OrganizeOutcome,
  OrganizeRequest,
  PagePosition,
} from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { Mailbox } from "./mailbox";
import { MessageReader } from "./reader";
import { scrollRowIntoView } from "./scroll";

const AppRoute = getRouteApi("/_app");
const Route = getRouteApi("/_app/");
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
  return <Inbox key={page.accountId} {...page} />;
}

function Inbox({ accountId, page: position }: { accountId: number; page: PagePosition }) {
  const ui = useUiPreferences();
  const { accounts } = useAccounts();
  const { session } = useSession();
  const inbox = useSuspenseQuery(inboxQuery(accountId, position));
  const page = inbox.data;
  const search = AppRoute.useSearch();
  const starredOnly = search.starred === true;
  const stars = new Set(
    (session?.stars ?? [])
      .filter((target) => target.accountId === accountId)
      .map((target) => target.messageId),
  );
  const [actionError, setActionError] = useState("");
  const starMutation = useToggleStar();
  const replyMutation = usePrepareReply();
  async function toggleStar() {
    if (!message) {
      return;
    }
    setActionError("");
    try {
      await starMutation.mutateAsync({ accountId, messageId: message.id });
    } catch (error) {
      setActionError(describeError(error));
    }
  }
  const shortcuts = useShortcuts();
  const navigate = Route.useNavigate();
  const showPage = (nextPosition: PagePosition) => {
    void navigate({ search: (previous) => ({ ...previous, page: nextPosition }) });
  };
  // A failed refresh keeps the last page visible and explains why it is not newer.
  const refreshError = inbox.isRefetchError ? describeError(inbox.error) : "";
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [filter, setFilter] = useState("");
  const [unreadOnly, setUnreadOnly] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const messages = page.messages.filter(
    (item) =>
      (!unreadOnly || item.unread) &&
      (!starredOnly || stars.has(item.id)) &&
      `${item.sender} ${item.subject} ${item.body}`.toLowerCase().includes(filter.toLowerCase()),
  );
  const message = messages.find((item) => item.id === selectedId) ?? messages[0];
  const account = accounts.find((item) => item.id === accountId);
  const starred = message ? stars.has(message.id) : false;
  const organizeMutation = useOrganizeMessage();
  // Only the latest recorded change can be undone, and undoing it is not itself undoable.
  const [lastChange, setLastChange] = useState<{ summary: string; undo: OrganizeRequest } | null>(
    null,
  );
  let organizeUnavailable: string | undefined;
  if (!message) {
    organizeUnavailable = "No message is selected.";
  } else if (!account?.canOrganize) {
    organizeUnavailable = "This account does not support organizing messages.";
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
    if (outcome === null || outcome.kind === "unchanged") {
      return;
    }
    setLastChange({ summary, undo: outcome.undo });
    const leftInbox = change.kind === "move" && change.folder !== "inbox";
    if (leftInbox && neighbor) {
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
  const reply = async (mode: "reply" | "all" | "forward") => {
    if (!message) {
      return;
    }
    setActionError("");
    try {
      await replyMutation.mutateAsync({ accountId, messageId: message.id, mode });
      ui.setOverlay("compose");
    } catch (error) {
      setActionError(describeError(error));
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
      ["filter", () => searchRef.current?.focus()],
      ["next", () => move("next")],
      ["previous", () => move("previous")],
      ["first", () => move("first")],
      ["last", () => move("last")],
      ["reply", () => reply("reply")],
      ["replyAll", () => reply("all")],
      ["forward", () => reply("forward")],
      [
        "star",
        () => {
          if (message) {
            void toggleStar();
          }
        },
      ],
    ];
    const organizeEntries: [CommandId, () => void][] = [
      ["archive", () => void archive()],
      ["trash", () => void trash()],
      ["toggleRead", () => void toggleRead()],
      ["markRead", () => void markRead()],
      ["markUnread", () => void markUnread()],
    ];
    const cleanups = [
      ...entries.map(([id, run]) =>
        shortcuts.register(id, {
          run,
          unavailable: id !== "filter" && !message ? "No message is selected." : undefined,
        }),
      ),
      ...organizeEntries.map(([id, run]) =>
        shortcuts.register(id, { run, unavailable: organizeUnavailable }),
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
          {lastChange.summary}.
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
        accountId={accountId}
        account={account}
        starredOnly={starredOnly}
        messages={messages}
        message={message}
        stars={stars}
        unreadOnly={unreadOnly}
        setUnreadOnly={setUnreadOnly}
        filter={filter}
        setFilter={setFilter}
        showPage={showPage}
        setSelectedId={setSelectedId}
        searchRef={searchRef}
      />
      <MessageReader
        message={message}
        accountId={accountId}
        starred={starred}
        organizeUnavailable={organizeUnavailable}
        archive={() => void archive()}
        trash={() => void trash()}
        toggleRead={() => void toggleRead()}
        developerMetrics={ui.developerMetrics}
        toggleStar={() => void toggleStar()}
        reply={(mode) => void reply(mode)}
        openCommands={() => ui.setOverlay("commands")}
      />
    </main>
  );
}
