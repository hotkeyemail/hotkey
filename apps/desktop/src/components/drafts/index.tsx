import { Button } from "@hotkey/ui";
import { DraftIcon } from "@hotkey/ui/icons";
import { useSuspenseQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useRef, useState } from "react";
import { draftRecipients, draftsQuery, draftTitle } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import { describeOutgoingError } from "../../lib/outgoing";
import type { DraftSummary } from "../../lib/tauri/generated/bindings";
import { appToasts } from "../../lib/toasts";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerState } from "../composer/hooks/use-composer-state";
import { useSendDraft } from "../composer/hooks/use-send-draft";
import { ComposerPanel } from "../composer/panel";
import { messageTime } from "../inbox/presentation";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { draftPaletteTarget } from "./helpers/palette-target";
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
  const { composer: writing } = useComposerState();
  const writingHere = writing?.accountId === accountId ? writing.draftId : null;
  const { accounts } = useAccounts();
  const drafts = useSuspenseQuery(draftsQuery(accountId)).data;
  const discardDraft = useDiscardDraft();
  const sendDraft = useSendDraft();
  const shortcuts = useShortcuts();
  const [focusedDraftId, setFocusedDraftId] = useState<string | null>(null);
  const pending = useRef(false);
  const target = draftPaletteTarget(drafts, focusedDraftId, writingHere);
  const [error, setError] = useState("");
  const account = accounts.find((item) => item.id === accountId);
  useDraftListNavigation();

  async function open(draft: DraftSummary): Promise<string> {
    setError("");
    const failure = await composer.openDraft(accountId, draft.id);
    if (failure) {
      setError(failure);
    }
    return failure ?? "";
  }

  async function changeDraft(draft: DraftSummary, action: "send" | "discard"): Promise<string> {
    if (pending.current) {
      return "";
    }
    setError("");
    if (action === "send" && draft.id === writingHere) {
      shortcuts.execute("send");
      return "";
    }
    pending.current = true;
    try {
      if (action === "send") {
        const queued = await sendDraft.mutateAsync({ accountId, draftId: draft.id });
        appToasts.add({
          id: `send-${accountId}-${queued.id}`,
          timeout: 0,
          data: { send: { accountId, queued } },
        });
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

  function registerDraftSuggestions(element: HTMLElement | null) {
    if (!element || !target) {
      return;
    }
    const evidence = draftTitle(target);
    return shortcuts.suggestionStore.register([
      {
        id: `draft-open-${target.id}`,
        title: "Open draft",
        icon: "draft",
        evidence,
        confidence: 90,
        keywords: ["edit draft", evidence],
        run: () => open(target),
      },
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
      className={writing ? "workspace drafts-page drafts-writing" : "workspace drafts-page"}
    >
      <section className="mailbox" aria-label="Drafts">
        <header className="mailbox-heading" data-tauri-drag-region="deep">
          <div>
            <h1>Drafts</h1>
            <span className="mailbox-count">{drafts.length}</span>
          </div>
          <p className="sr-only">{account?.label ?? "Your workspace"}</p>
        </header>
        {error && <p role="alert">{error}</p>}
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
                focus={() => setFocusedDraftId(draft.id)}
                open={() => void open(draft)}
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
  focus: () => void;
  open: () => void;
};

function DraftRow({ draft, current, focus, open }: DraftRowProps) {
  const title = draftTitle(draft);
  const time = messageTime(draft.updatedAt, "short");
  return (
    <li className="draft-row">
      <button
        type="button"
        className="message-row"
        aria-current={current ? "true" : undefined}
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
    </li>
  );
}
