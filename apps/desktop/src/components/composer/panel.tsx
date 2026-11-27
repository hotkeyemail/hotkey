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
import { describeOutgoingError } from "../../lib/outgoing";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ComposerAttachments } from "./attachments";
import { useComposerControls } from "./hooks/use-composer-controls";
import { useComposerState } from "./hooks/use-composer-state";
import { useRecipientSuggestions } from "./hooks/use-recipient-suggestions";
import { useSendDraft } from "./hooks/use-send-draft";
import { RecipientField } from "./recipient-field";

// The editor library is only needed once someone composes, so it stays out of startup.
const RichTextEditor = lazy(async () => {
  const module = await import("./rich-text-editor");
  return { default: module.RichTextEditor };
});

export function ComposerPanel() {
  const { composer, reply } = useComposerState();
  // A different message starts the editor over from its own text.
  return composer ? (
    <Composer key={composer.key} composer={composer} answering={reply !== null} />
  ) : null;
}

function Composer({ composer, answering }: { composer: ComposerSnapshot; answering: boolean }) {
  const { draft } = composer;
  const { accounts } = useAccounts();
  const controls = useComposerControls();
  const shortcuts = useShortcuts();
  const sendDraft = useSendDraft();
  // Saving the text and queueing it are one step for the person.
  const [sending, setSending] = useState(false);
  const [readingImages, setReadingImages] = useState(false);
  const imageReadPending = useRef(false);
  function setImageReadPending(pending: boolean) {
    imageReadPending.current = pending;
    setReadingImages(pending);
    controls.setImageReadPending(composer.key, pending);
  }
  const [discarding, setDiscarding] = useState(false);
  const [changingSender, setChangingSender] = useState(false);
  const busy = sending || discarding || changingSender;
  const [error, setError] = useState("");
  // Cc and Bcc stay out of the way until the message uses them or the person asks.
  const focusCcOnOpen = useRef(false);
  const [showCopies, setShowCopies] = useState(draft.cc !== "" || draft.bcc !== "");
  // The editor starts from the text at the time the dialog opens and owns it from then on.
  const [initialBody] = useState(() => ({ text: draft.body, html: draft.bodyHtmlV1 }));
  const sendShortcut = shortcuts.label("send");
  const people = useRecipientSuggestions(composer.accountId);
  const sender = accounts.find((account) => account.id === composer.accountId);
  // The attached files belong to this account's stored draft, so they do not follow a
  // message to another account: the sender can change again once they are removed.
  const attached = useQuery(draftAttachmentsQuery(composer.accountId, composer.draftId));
  const hasFiles = (attached.data?.length ?? 0) > 0;
  // A reply goes out from the account it answers, so only a new message can change sender.
  const canChooseSender = accounts.length > 1 && draft.inReplyTo === null;

  async function changeSender(accountId: number) {
    setError("");
    setChangingSender(true);
    const failure = await controls.changeSender(accountId);
    setChangingSender(false);
    if (failure) {
      setError(failure);
    }
  }

  async function send() {
    if (busy || imageReadPending.current) {
      return;
    }
    setSending(true);
    setError("");
    try {
      // Sending names a stored draft, so the latest text is stored first.
      const draftId = await controls.prepareToSend();
      if (draftId === null) {
        setError("Nothing was sent: the message could not be saved first.");
        return;
      }
      const queued = await sendDraft.mutateAsync({ accountId: composer.accountId, draftId });
      controls.completeSend(queued, composer);
    } catch (failure) {
      // The draft stays stored and in the composer, so nothing is lost by a refusal.
      setError(describeOutgoingError(failure));
    } finally {
      setSending(false);
    }
  }

  async function discard() {
    if (busy) {
      return;
    }
    setDiscarding(true);
    setError("");
    const failure = await controls.discard();
    setDiscarding(false);
    if (failure) {
      setError(failure);
    }
  }

  function close() {
    if (!busy && !imageReadPending.current) {
      void controls.close();
    }
  }

  const latestClose = useRef(close);
  latestClose.current = close;
  const closeOnEscape = useCallback((panel: HTMLElement | null) => {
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
        latestClose.current();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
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
        run: () => void send(),
        unavailable: readingImages
          ? "Wait for the images to finish loading."
          : busy
            ? "This message is already being handled."
            : undefined,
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
          disabled={busy || readingImages}
          onClick={close}
        >
          <Kbd>Esc</Kbd>
        </Button>
      </header>
      {readingImages && (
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
                onChange={(event) => void changeSender(Number(event.target.value))}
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
            onDismiss={close}
            onImageReadPending={setImageReadPending}
            autoFocus={startsInBody}
          />
        </Suspense>
      </fieldset>
      {error && (
        <p className="compose-error" role="alert">
          {error} Your text is still here.
        </p>
      )}
      <footer className="compose-footer">
        <ComposerAttachments
          composer={composer}
          busy={busy}
          before={
            <Button
              className="compose-send"
              disabled={busy || readingImages}
              onClick={() => void send()}
            >
              <ArrowUpRight />
              {sending ? "Sending…" : "Send"}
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
                onClick={() => void discard()}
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
  // The list may still describe the draft as it was before the latest save.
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
