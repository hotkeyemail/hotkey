import { Button } from "@hotkey/ui";
import { DraftIcon } from "@hotkey/ui/icons";
import { useSuspenseQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { draftRecipients, draftsQuery, draftTitle } from "../../lib/drafts";
import { describeError } from "../../lib/error";
import type { DraftSummary } from "../../lib/tauri/generated/bindings";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { messageTime } from "../inbox/presentation";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { useDiscardDraft } from "./hooks/use-discard-draft";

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
  const { accounts } = useAccounts();
  const drafts = useSuspenseQuery(draftsQuery(accountId)).data;
  const discardDraft = useDiscardDraft();
  const [error, setError] = useState("");
  const account = accounts.find((item) => item.id === accountId);
  useDraftListNavigation();

  async function open(draft: DraftSummary) {
    setError("");
    const failure = await composer.openDraft(accountId, draft.id);
    if (failure) {
      setError(failure);
    }
  }

  async function discard(draft: DraftSummary) {
    setError("");
    try {
      await discardDraft.mutateAsync({ accountId, draftId: draft.id });
    } catch (failure) {
      setError(describeError(failure));
    }
  }

  return (
    <main className="drafts-page">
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
                busy={discardDraft.isPending}
                open={() => void open(draft)}
                discard={() => void discard(draft)}
              />
            ))}
          </ul>
        )}
      </section>
    </main>
  );
}

/**
 * Moves keyboard focus between the draft rows with the message navigation commands
 * (next, previous, first and last). Enter on a focused row opens that draft natively.
 * Nothing wraps, as in the inbox.
 */
function useDraftListNavigation() {
  const shortcuts = useShortcuts();
  useEffect(() => {
    function focusRow(step: (rows: HTMLElement[], focusedIndex: number) => number) {
      const rows = [
        ...document.querySelectorAll<HTMLElement>(".drafts-page .draft-row .message-row"),
      ];
      if (rows.length === 0) {
        return;
      }
      const focusedIndex = rows.indexOf(document.activeElement as HTMLElement);
      const target = rows[Math.max(0, Math.min(rows.length - 1, step(rows, focusedIndex)))];
      target?.focus();
    }
    const cleanups = [
      // With nothing focused yet, the first move lands on the first draft.
      shortcuts.register("next", { run: () => focusRow((_rows, index) => index + 1) }),
      shortcuts.register("previous", {
        run: () => focusRow((_rows, index) => (index < 0 ? 0 : index - 1)),
      }),
      shortcuts.register("first", { run: () => focusRow(() => 0) }),
      shortcuts.register("last", { run: () => focusRow((rows) => rows.length - 1) }),
    ];
    return () => {
      for (const cleanup of cleanups) {
        cleanup();
      }
    };
  });
}

type DraftRowProps = {
  draft: DraftSummary;
  busy: boolean;
  open: () => void;
  discard: () => void;
};

function DraftRow({ draft, busy, open, discard }: DraftRowProps) {
  const title = draftTitle(draft);
  const time = messageTime(draft.updatedAt, "short");
  return (
    <li className="draft-row">
      <button type="button" className="message-row" onClick={open}>
        <div className="row-sender">
          <strong>{draftRecipients(draft)}</strong>
          {time && <time dateTime={time.dateTime}>{time.label}</time>}
        </div>
        <div className="row-subject">{title}</div>
        {/* Rust reports whether the provider holds the draft; until it does, only this device does. */}
        <p>{draft.onProvider ? "Saved" : "Saved on this device"}</p>
      </button>
      <Button
        variant="ghost"
        size="sm"
        disabled={busy}
        aria-label={`Discard draft: ${title}`}
        onClick={discard}
      >
        Discard
      </Button>
    </li>
  );
}
