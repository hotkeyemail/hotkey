import { Button, Kbd } from "@hotkey/ui";
import {
  ArrowUpRightIcon as ArrowUpRight,
  DraftIcon,
  MailIcon,
  ReplyIcon,
  TrashIcon,
} from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { lazy, Suspense, useCallback, useRef, useState } from "react";
import { draftAttachmentsQuery } from "../../lib/attachments";
import { type ComposerSnapshot, saveStatusLabel } from "../../lib/composer";
import { draftsQuery, isOnProvider } from "../../lib/drafts";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ComposerAttachments } from "./attachments";
import { type ComposerState, whySendWaits } from "./context";
import { useComposerControls } from "./hooks/use-composer-controls";
import { useComposerState } from "./hooks/use-composer-state";
import { useRecipientSuggestions } from "./hooks/use-recipient-suggestions";
import { RecipientField } from "./recipient-field";

const RichTextEditor = lazy(async () => {
  const module = await import("./rich-text-editor");
  return { default: module.RichTextEditor };
});

export function ComposerPanel() {
  const state = useComposerState();
  const { composer } = state;
  return composer ? <Composer key={composer.key} composer={composer} state={state} /> : null;
}

function Composer({ composer, state }: { composer: ComposerSnapshot; state: ComposerState }) {
  const { draft } = composer;
  const { operation, failure, imagesLoading } = state;
  const answering = state.reply !== null;
  const busy = operation !== null;
  const { accounts } = useAccounts();
  const controls = useComposerControls();
  const shortcuts = useShortcuts();
  const focusCcOnOpen = useRef(false);
  const [showCopies, setShowCopies] = useState(draft.cc !== "" || draft.bcc !== "");
  const [initialBody] = useState(() => ({ text: draft.body, html: draft.bodyHtmlV1 }));
  const sendUnavailable = whySendWaits(state);
  const sendShortcut = shortcuts.label("send");
  const people = useRecipientSuggestions(composer.accountId);
  const sender = accounts.find((account) => account.id === composer.accountId);
  const attached = useQuery(draftAttachmentsQuery(composer.accountId, composer.draftId));
  const hasFiles = (attached.data?.length ?? 0) > 0;
  const canChooseSender = accounts.length > 1 && draft.inReplyTo === null;

  const closeOnEscape = useCallback(
    (panel: HTMLElement | null) => {
      if (!panel) {
        return;
      }
      const onKeyDown = (event: KeyboardEvent) => {
        if (
          event.key === "Escape" &&
          !event.defaultPrevented &&
          !event.isComposing &&
          !document.querySelector("dialog[open]")
        ) {
          event.preventDefault();
          void controls.close();
        }
      };
      window.addEventListener("keydown", onKeyDown);
      return () => window.removeEventListener("keydown", onKeyDown);
    },
    [controls],
  );
  const [startsInBody] = useState(() => answering && draft.to !== "");
  const focusRecipient = useCallback(
    (input: HTMLInputElement | null) => {
      if (!startsInBody) {
        input?.focus();
      }
    },
    [startsInBody],
  );
  const title = draft.inReplyTo === null ? (answering ? "Forward" : "New message") : "Reply";

  useShortcutActions([
    [
      "send",
      {
        run: () => void controls.send(),
        unavailable: sendUnavailable,
      },
    ],
  ]);

  return (
    <section className="compose-panel" aria-label={title} ref={closeOnEscape}>
      <header className="compose-header" data-tauri-drag-region="deep">
        <h2>
          {draft.inReplyTo === null ? <MailIcon /> : <ReplyIcon />}
          {title}
        </h2>
        <Button
          variant="ghost"
          size="sm"
          aria-label="Close composer"
          disabled={busy || imagesLoading}
          onClick={() => void controls.close()}
        >
          <Kbd>Esc</Kbd>
        </Button>
      </header>
      {imagesLoading && (
        <p role="status" className="sr-only">
          Images are loading.
        </p>
      )}
      <fieldset
        className="compose-fields"
        onBlur={() => {
          if (!busy) {
            void controls.saveNow();
          }
        }}
      >
        <div className="compose-envelope">
          {canChooseSender ? (
            <label className="compose-sender-choice">
              From
              <select
                value={composer.accountId}
                disabled={busy || hasFiles}
                title={hasFiles ? "Remove the attachments to send from another account" : undefined}
                onChange={(event) => void controls.changeSender(Number(event.target.value))}
              >
                {accounts.map((account) => (
                  <option key={account.id} value={account.id}>
                    {`${account.appearance.name} · ${account.label}`}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <p className="compose-sender">
              From{" "}
              <span className="compose-sender-name">
                {sender ? `${sender.appearance.name} · ${sender.label}` : "this account"}
              </span>
            </p>
          )}
          <div className="compose-recipient-row">
            <RecipientField
              label="To"
              inputRef={focusRecipient}
              disabled={busy}
              people={people}
              value={draft.to}
              onChange={(to) => controls.edit({ to })}
            />
            {!showCopies && (
              <Button
                className="compose-copies-toggle"
                variant="ghost"
                size="sm"
                disabled={busy}
                onClick={() => {
                  focusCcOnOpen.current = true;
                  setShowCopies(true);
                }}
              >
                Cc / Bcc
              </Button>
            )}
          </div>
          {showCopies && (
            <>
              <RecipientField
                label="Cc"
                disabled={busy}
                people={people}
                inputRef={(input) => {
                  if (input && focusCcOnOpen.current) {
                    focusCcOnOpen.current = false;
                    input.focus();
                  }
                }}
                value={draft.cc}
                onChange={(cc) => controls.edit({ cc })}
              />
              <RecipientField
                label="Bcc"
                disabled={busy}
                people={people}
                value={draft.bcc}
                onChange={(bcc) => controls.edit({ bcc })}
              />
            </>
          )}
          <label>
            Subject
            <input
              disabled={busy}
              value={draft.subject}
              onChange={(event) => controls.edit({ subject: event.target.value })}
            />
          </label>
        </div>
        <Suspense fallback={<div className="compose-editor compose-editor-loading">Loading…</div>}>
          <RichTextEditor
            initialSource={initialBody.text}
            initialHtml={initialBody.html}
            disabled={busy}
            onChange={controls.edit}
            onDismiss={() => void controls.close()}
            onImageReadPending={(pending) => controls.setImageReadPending(composer.key, pending)}
            autoFocus={startsInBody}
          />
        </Suspense>
      </fieldset>
      {failure && (
        <p className="compose-error" role="alert">
          {failure} Your text is still here.
        </p>
      )}
      <footer className="compose-footer">
        <ComposerAttachments
          composer={composer}
          busy={busy}
          before={
            <Button
              className="compose-send"
              disabled={sendUnavailable !== undefined}
              onClick={() => shortcuts.execute("send")}
            >
              <ArrowUpRight />
              {operation === "sending" ? "Sending…" : "Send"}
              {sendShortcut && (
                <Kbd className="ml-1.5 bg-transparent text-primary-foreground/60">
                  {sendShortcut}
                </Kbd>
              )}
            </Button>
          }
          after={
            <div className="compose-footer-end">
              <SaveStatus composer={composer} />
              <Button
                className="compose-discard"
                variant="ghost"
                size="icon-sm"
                aria-label="Discard draft"
                title="Discard draft"
                disabled={busy}
                onClick={() => void controls.discard()}
              >
                <TrashIcon />
              </Button>
            </div>
          }
        />
      </footer>
    </section>
  );
}

/**
 * What is true of the text in front of the person: saving, kept on this device, or kept
 * on the provider too. A failure keeps the text and offers a retry. Only failures are
 * announced, because every pause in typing would otherwise announce a save.
 */
function SaveStatus({ composer }: { composer: ComposerSnapshot }) {
  const controls = useComposerControls();
  const drafts = useQuery(draftsQuery(composer.accountId));
  const onProvider = !drafts.isFetching && isOnProvider(drafts.data, composer.draftId);
  if (composer.status === "failed") {
    return (
      <div className="compose-save-failure" role="alert">
        <p>Not saved. {composer.failure} Your text is still here.</p>
        <Button variant="ghost" size="sm" onClick={() => void controls.saveNow()}>
          Try again
        </Button>
        <Button variant="ghost" size="sm" onClick={controls.closeWithoutSaving}>
          Close without saving
        </Button>
      </div>
    );
  }
  const label = saveStatusLabel(composer.status, onProvider);
  return label ? (
    <p className="compose-save-status">
      <DraftIcon />
      {label}
    </p>
  ) : null;
}
