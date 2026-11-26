import { Button, Dialog, Kbd } from "@hotkey/ui";
import {
  ArrowUpRightIcon as ArrowUpRight,
  DraftIcon,
  MailIcon,
  ReplyIcon,
  TrashIcon,
} from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { draftAttachmentsQuery } from "../../lib/attachments";
import { type ComposerSnapshot, saveStatusLabel } from "../../lib/composer";
import { draftsQuery, isOnProvider } from "../../lib/drafts";
import { useAccounts } from "../../lib/mail";
import { describeOutgoingError, useSendDraft } from "../../lib/outgoing";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { ComposerAttachments } from "./attachments";
import { useComposerControls, useComposerState } from "./provider";

// The editor library is only needed once someone composes, so it stays out of startup.
const RichTextEditor = lazy(async () => {
  const module = await import("./rich-text-editor");
  return { default: module.RichTextEditor };
});

export function ComposerDialog() {
  const { composer } = useComposerState();
  const { setOverlay } = useUiPreferences();
  if (!composer) {
    return (
      <Dialog open title="New message" onClose={() => setOverlay(null)}>
        <p role="alert">There is no message to write. Close this and start a new one.</p>
      </Dialog>
    );
  }
  // A different message starts the editor over from its own text.
  return <Composer key={composer.key} composer={composer} />;
}

function Composer({ composer }: { composer: ComposerSnapshot }) {
  const { draft } = composer;
  const { accounts } = useAccounts();
  const controls = useComposerControls();
  const shortcuts = useShortcuts();
  const sendDraft = useSendDraft();
  // Saving the text and queueing it are one step for the person.
  const [sending, setSending] = useState(false);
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
    if (busy) {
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
      controls.completeSend(queued);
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
    if (!busy) {
      void controls.close();
    }
  }

  // Leaving any field saves right away instead of waiting for the pause in typing. A native
  // listener on the container sees every field, including the editor's own. While sending
  // or discarding, the fields are disabled and losing focus must not start another save:
  // saving a draft that is being discarded would bring it back.
  const fieldsRef = useRef<HTMLDivElement>(null);
  const busyRef = useRef(busy);
  busyRef.current = busy;
  const { saveNow } = controls;
  useEffect(() => {
    const fields = fieldsRef.current;
    const saveOnLeave = () => {
      if (!busyRef.current) {
        void saveNow();
      }
    };
    fields?.addEventListener("focusout", saveOnLeave);
    return () => fields?.removeEventListener("focusout", saveOnLeave);
  }, [saveNow]);

  useEffect(() =>
    shortcuts.register("send", {
      run: () => void send(),
      unavailable: busy ? "This message is already being handled." : undefined,
    }),
  );

  return (
    <Dialog
      open
      title={draft.inReplyTo === null ? "New message" : "Reply"}
      titleIcon={draft.inReplyTo === null ? <MailIcon /> : <ReplyIcon />}
      closeHint={<Kbd>Esc</Kbd>}
      onClose={close}
      className="compose-dialog"
    >
      <div className="compose-fields" ref={fieldsRef}>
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
            <label>
              To
              <input
                autoFocus
                disabled={busy}
                type="text"
                inputMode="email"
                autoComplete="off"
                value={draft.to}
                onChange={(event) => controls.edit({ to: event.target.value })}
              />
            </label>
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
              <label>
                Cc
                <input
                  disabled={busy}
                  type="text"
                  inputMode="email"
                  autoComplete="off"
                  ref={(input) => {
                    if (input && focusCcOnOpen.current) {
                      focusCcOnOpen.current = false;
                      input.focus();
                    }
                  }}
                  value={draft.cc}
                  onChange={(event) => controls.edit({ cc: event.target.value })}
                />
              </label>
              <label>
                Bcc
                <input
                  disabled={busy}
                  type="text"
                  inputMode="email"
                  autoComplete="off"
                  value={draft.bcc}
                  onChange={(event) => controls.edit({ bcc: event.target.value })}
                />
              </label>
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
          />
        </Suspense>
      </div>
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
            <Button className="compose-send" disabled={busy} onClick={() => void send()}>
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
    </Dialog>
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
