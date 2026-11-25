import { Button, Dialog, Input, Label } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { draftAttachmentsQuery } from "../../lib/attachments";
import { type ComposerSnapshot, saveStatusLabel } from "../../lib/composer";
import { draftsQuery, isOnProvider } from "../../lib/drafts";
import { describeOutgoingError } from "../../lib/outgoing";
import { type CommandId, catalog } from "../../lib/shortcuts/core";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { ComposerAttachments } from "./attachments";
import { useComposerControls } from "./hooks/use-composer-controls";
import { useComposerState } from "./hooks/use-composer-state";
import { useSendDraft } from "./hooks/use-send-draft";
import { MarkdownPreview } from "./markdown-preview";

// The editor library is only needed once someone composes, so it stays out of startup.
const MarkdownEditor = lazy(async () => {
  const module = await import("./markdown-editor");
  return { default: module.MarkdownEditor };
});

/** Shown under the editor. Commands the user has left unbound are omitted. */
const hintedCommands: CommandId[] = [
  "toggleBold",
  "toggleItalic",
  "toggleInlineCode",
  "insertLink",
];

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
  const [showCopies, setShowCopies] = useState(draft.cc !== "" || draft.bcc !== "");
  // The editor starts from the text at the time the dialog opens and owns it from then on.
  const [initialBody] = useState(draft.body);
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
      title="New message"
      onClose={() => {
        if (!busy) {
          void controls.close();
        }
      }}
      className="compose-dialog"
    >
      <div className="compose-fields" ref={fieldsRef}>
        {canChooseSender ? (
          <Label className="compose-sender-choice">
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
          </Label>
        ) : (
          <p className="compose-sender">
            From{" "}
            <span className="compose-sender-name">
              {sender ? `${sender.appearance.name} · ${sender.label}` : "this account"}
            </span>
          </p>
        )}
        <Label>
          To
          <Input
            autoFocus
            disabled={busy}
            type="text"
            inputMode="email"
            autoComplete="off"
            placeholder="name@example.test, other@example.test"
            value={draft.to}
            onChange={(event) => controls.edit({ to: event.target.value })}
          />
        </Label>
        {!showCopies && (
          <Button
            className="compose-copies-toggle"
            variant="ghost"
            size="sm"
            disabled={busy}
            onClick={() => setShowCopies(true)}
          >
            Add Cc or Bcc
          </Button>
        )}
        {showCopies && (
          <>
            <Label>
              Cc
              <Input
                disabled={busy}
                type="text"
                inputMode="email"
                autoComplete="off"
                value={draft.cc}
                onChange={(event) => controls.edit({ cc: event.target.value })}
              />
            </Label>
            <Label>
              Bcc
              <Input
                disabled={busy}
                type="text"
                inputMode="email"
                autoComplete="off"
                value={draft.bcc}
                onChange={(event) => controls.edit({ bcc: event.target.value })}
              />
            </Label>
          </>
        )}
        <Label>
          Subject
          <Input
            disabled={busy}
            placeholder="A good place to start"
            value={draft.subject}
            onChange={(event) => controls.edit({ subject: event.target.value })}
          />
        </Label>
        <Suspense fallback={<div className="compose-editor compose-editor-loading">Loading…</div>}>
          <MarkdownEditor
            initialSource={initialBody}
            disabled={busy}
            onChange={(body) => controls.edit({ body })}
          />
        </Suspense>
        <MarkdownPreview source={draft.body} />
        <ComposerAttachments composer={composer} busy={busy} />
        <FormattingHint />
      </div>
      {error && <p role="alert">{error} Your text is still here.</p>}
      <footer className="compose-footer">
        <div>
          <Button variant="ghost" size="sm" disabled={busy} onClick={() => void discard()}>
            Discard
          </Button>
          <SaveStatus composer={composer} />
        </div>
        <Button disabled={busy} title={shortcuts.label("send")} onClick={() => void send()}>
          {sending ? "Sending…" : "Send"} <ArrowUpRight />
        </Button>
      </footer>
    </Dialog>
  );
}

function FormattingHint() {
  const shortcuts = useShortcuts();
  const hints = hintedCommands.flatMap((id) => {
    const title = catalog.find((command) => command.id === id)?.title;
    const keys = shortcuts.label(id);
    return title && keys ? [`${title} ${keys}`] : [];
  });
  return <p className="compose-hint">{["Markdown", ...hints].join(" · ")}</p>;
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
  return <p className="compose-save-status">{saveStatusLabel(composer.status, onProvider)}</p>;
}
