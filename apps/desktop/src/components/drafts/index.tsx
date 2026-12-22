import { Button } from "@hotkey/ui";
import { DraftIcon, TrashIcon } from "@hotkey/ui/icons";
import { useSuspenseQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { type MouseEvent, useRef, useState } from "react";
import { draftRecipients, draftsQuery, draftTitle } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import { describeOutgoingError } from "../../lib/outgoing";
import { sendHandoff } from "../../lib/send-handoff";
import type { DraftSummary } from "../../lib/tauri/generated/bindings";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { whySendWaits } from "../composer/context";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerState } from "../composer/hooks/use-composer-state";
import { useSendDraft } from "../composer/hooks/use-send-draft";
import { ComposerPanel } from "../composer/panel";
import { messageTime } from "../inbox/presentation";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { useDiscardDraft } from "./hooks/use-discard-draft";
import { useDraftListNavigation } from "./hooks/use-draft-list-navigation";

const Route = getRouteApi("/_app/drafts");

export function DraftsRoute() {
  const loaded = Route.useLoaderData();
  const { setOverlay } = useUiPreferences();
  if (loaded === null) {
    return (
      <main className="empty-state">
        <h1>No account connected</h1>
        <p>Connect Gmail to write and keep drafts.</p>
        <Button onClick={() => setOverlay("connect")}>Connect Gmail</Button>
      </main>
    );
  }
  return <Drafts key={loaded.accountId} accountId={loaded.accountId} />;
}

/**
 * The account's drafts as Rust stores them. They are not the Drafts mailbox's pages, which
 * would list the provider's copies of the same drafts a second time.
 */
function Drafts({ accountId }: { accountId: number }) {
  const composer = useComposerControls();
  const composerState = useComposerState();
  const writing = composerState.composer;
  const writingHere = writing?.accountId === accountId ? writing.draftId : null;
  const { accounts } = useAccounts();
  const drafts = useSuspenseQuery(draftsQuery(accountId)).data;
  const discardDraft = useDiscardDraft();
  const sendDraft = useSendDraft();
  const shortcuts = useShortcuts();
  const pending = useRef(false);
  const [error, setError] = useState("");
  const account = accounts.find((item) => item.id === accountId);
  const navigation = useDraftListNavigation(
    drafts.map(({ id }) => id),
    writingHere,
    (ids) => {
      void discardSelected(ids);
    },
  );
  const bulk = navigation.selecting && navigation.selected.size > 1;
  const actionId = navigation.selecting && !bulk ? [...navigation.selected][0] : navigation.cursor;
  const target = drafts.find(({ id }) => id === actionId);

  function draftActionPending(): string {
    const message = "Wait for the current draft action to finish.";
    setError(message);
    return message;
  }

  async function open(draft: DraftSummary): Promise<string> {
    if (pending.current) {
      return draftActionPending();
    }
    pending.current = true;
    setError("");
    try {
      const failure = await composer.openDraft(accountId, draft.id);
      if (failure) {
        setError(failure);
      }
      return failure ?? "";
    } finally {
      pending.current = false;
    }
  }

  function sendOpenMessage(): string {
    const waits = whySendWaits(composerState);
    if (waits) {
      setError(waits);
      return waits;
    }
    void composer.send();
    return "";
  }

  async function changeDraft(draft: DraftSummary, action: "send" | "discard"): Promise<string> {
    if (pending.current) {
      return draftActionPending();
    }
    setError("");
    if (action === "send" && draft.id === writingHere) {
      return sendOpenMessage();
    }
    pending.current = true;
    try {
      if (action === "send") {
        const queued = await sendDraft.mutateAsync({ accountId, draftId: draft.id });
        sendHandoff.show({ accountId, queued, replacesEarlier: false });
      } else if (draft.id === writingHere) {
        const failure = await composer.discard({ stay: true });
        setError(failure ?? "");
        return failure ?? "";
      } else {
        await discardDraft.mutateAsync({ accountId, draftId: draft.id });
      }
      return "";
    } catch (failure) {
      const message = action === "send" ? describeOutgoingError(failure) : describeError(failure);
      setError(message);
      return message;
    } finally {
      pending.current = false;
    }
  }

  async function discardSelected(ids: readonly string[]): Promise<string> {
    if (pending.current) {
      return draftActionPending();
    }
    let failure = "";
    for (const id of ids) {
      const draft = drafts.find((entry) => entry.id === id);
      if (draft) {
        failure = await changeDraft(draft, "discard");
        if (failure) {
          break;
        }
      }
    }
    if (!failure) {
      navigation.clear();
    }
    return failure;
  }

  function registerDraftSuggestions(element: HTMLElement | null) {
    if (!element) {
      return;
    }
    const openMessageSend =
      writing && (!target || target.id !== writingHere || bulk)
        ? [
            {
              id: `composer-send-${writing.key}`,
              title: "Send open message",
              icon: "send" as const,
              evidence: writing.draft.subject.trim() || "(No subject)",
              confidence: 65,
              keywords: ["send message"],
              run: async () => sendOpenMessage(),
            },
          ]
        : [];
    if (!target) {
      return shortcuts.suggestionStore.register(openMessageSend);
    }
    const evidence = draftTitle(target);
    const openSuggestion = {
      id: `draft-open-${target.id}`,
      title: "Open draft",
      icon: "draft" as const,
      evidence,
      confidence: 90,
      keywords: ["edit draft", evidence],
      run: () => {
        navigation.clear();
        return open(target);
      },
    };
    if (bulk) {
      return shortcuts.suggestionStore.register([
        openSuggestion,
        ...openMessageSend,
        {
          id: "discard-selected-drafts",
          title: "Discard selected drafts",
          icon: "discard",
          evidence: `${navigation.selected.size} drafts`,
          confidence: 70,
          keywords: ["delete drafts", "trash drafts"],
          run: () => discardSelected([...navigation.selected]),
        },
      ]);
    }
    return shortcuts.suggestionStore.register([
      openSuggestion,
      ...openMessageSend,
      {
        id: `draft-send-${target.id}`,
        title: "Send draft",
        icon: "send",
        evidence,
        confidence: 80,
        keywords: ["send message"],
        run: () => changeDraft(target, "send"),
      },
      {
        id: `draft-discard-${target.id}`,
        title: "Discard draft",
        icon: "discard",
        evidence,
        confidence: 70,
        keywords: ["delete draft", "trash draft"],
        run: () => changeDraft(target, "discard"),
      },
    ]);
  }

  return (
    <main
      ref={registerDraftSuggestions}
      onKeyDown={(event) => {
        if (
          event.key === "Escape" &&
          !event.defaultPrevented &&
          navigation.selecting &&
          event.target instanceof HTMLElement &&
          event.target.closest(".inbox-list")
        ) {
          event.preventDefault();
          navigation.clear();
        }
      }}
      className={writing ? "workspace drafts-page drafts-writing" : "workspace drafts-page"}
    >
      <section className="mailbox" aria-label="Drafts">
        <header className="mailbox-heading" data-tauri-drag-region="deep">
          <div>
            <h1>Drafts</h1>
            <span className="mailbox-count" aria-live="polite">
              {navigation.selecting ? `${navigation.selected.size} selected` : drafts.length}
            </span>
          </div>
          <p className="sr-only">{account?.label ?? "Your workspace"}</p>
        </header>
        {error && error !== composerState.failure && <p role="alert">{error}</p>}
        {drafts.length === 0 ? (
          <div className="empty-state">
            <DraftIcon />
            <h2>No drafts</h2>
            <p>Messages you start writing and leave are kept here.</p>
          </div>
        ) : (
          <ul className="inbox-list" aria-label="Drafts">
            {drafts.map((draft) => (
              <DraftRow
                key={draft.id}
                draft={draft}
                current={draft.id === writingHere}
                cursor={draft.id === navigation.cursor}
                selected={navigation.selecting ? navigation.selected.has(draft.id) : undefined}
                focus={() => navigation.focus(draft.id)}
                open={(event) => {
                  const modifiers = {
                    extend: event.shiftKey,
                    toggle: event.metaKey || event.ctrlKey,
                  };
                  if (navigation.choose(draft.id, modifiers)) {
                    void open(draft);
                  } else {
                    event.currentTarget.focus({ preventScroll: true });
                  }
                }}
                discard={() => void changeDraft(draft, "discard")}
                busy={discardDraft.isPending || sendDraft.isPending}
              />
            ))}
          </ul>
        )}
      </section>
      {writing ? (
        <ComposerPanel />
      ) : (
        <div className="empty-state">
          <DraftIcon />
          <h2>Nothing open</h2>
          <p>Choose a draft, or start a new message.</p>
        </div>
      )}
    </main>
  );
}

type DraftRowProps = {
  draft: DraftSummary;
  current: boolean;
  cursor: boolean;
  selected: boolean | undefined;
  focus: () => void;
  open: (event: MouseEvent<HTMLButtonElement>) => void;
  discard: () => void;
  busy: boolean;
};

function DraftRow({ draft, current, cursor, selected, focus, open, discard, busy }: DraftRowProps) {
  const title = draftTitle(draft);
  const time = messageTime(draft.updatedAt, "short");
  return (
    <li className="draft-row">
      <button
        type="button"
        className="message-row"
        aria-current={current ? "true" : undefined}
        aria-pressed={selected}
        data-draft-id={draft.id}
        data-cursor={cursor}
        tabIndex={cursor ? 0 : -1}
        onMouseDown={(event) => {
          if (event.shiftKey || event.metaKey || event.ctrlKey) {
            event.preventDefault();
          }
        }}
        onFocus={focus}
        onClick={open}
      >
        <div className="row-sender">
          <strong>{draftRecipients(draft)}</strong>
          {time && <time dateTime={time.dateTime}>{time.label}</time>}
        </div>
        <div className="row-subject">{title}</div>
        {/* Rust reports whether the provider holds the draft; until it does, only this device does. */}
        <p>{draft.onProvider ? "Saved" : "Saved on this device"}</p>
      </button>
      <Button
        className="draft-discard"
        variant="ghost"
        size="icon-sm"
        disabled={busy}
        aria-label={`Discard draft: ${title}`}
        title="Discard draft"
        onClick={discard}
        onFocus={focus}
      >
        <TrashIcon />
      </Button>
    </li>
  );
}
