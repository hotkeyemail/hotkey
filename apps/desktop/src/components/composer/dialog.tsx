import { Button, Dialog, Input, Label } from "@hotkey/ui";
import { ArrowUpRightIcon as ArrowUpRight } from "@hotkey/ui/icons";
import { lazy, Suspense, useEffect, useState } from "react";
import type { ComposerBuffer } from "../../lib/composer";
import { useAccounts } from "../../lib/mail";
import { MarkdownPreview } from "../../lib/markdown-editor/preview";
import { describeOutgoingError, useSendMessage } from "../../lib/outgoing";
import { type CommandId, catalog } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { useComposerControls, useComposerState } from "./provider";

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
  const { buffer } = useComposerState();
  const { setOverlay } = useUiPreferences();
  if (!buffer) {
    return (
      <Dialog open title="New message" onClose={() => setOverlay(null)}>
        <p role="alert">There is no message to write. Close this and start a new one.</p>
      </Dialog>
    );
  }
  return <Composer buffer={buffer} />;
}

function Composer({ buffer }: { buffer: ComposerBuffer }) {
  const { draft } = buffer;
  const { accounts } = useAccounts();
  const controls = useComposerControls();
  const shortcuts = useShortcuts();
  const { setOverlay } = useUiPreferences();
  const sendMessage = useSendMessage();
  const sending = sendMessage.isPending;
  const [error, setError] = useState("");
  // Cc and Bcc stay out of the way until the message uses them or the person asks.
  const [showCopies, setShowCopies] = useState(draft.cc !== "" || draft.bcc !== "");
  // The editor starts from the text at the time the dialog opens and owns it from then on.
  const [initialBody] = useState(draft.body);
  const sender = accounts.find((account) => account.id === buffer.accountId);

  async function send() {
    if (sending) {
      return;
    }
    setError("");
    try {
      const queued = await sendMessage.mutateAsync({ accountId: buffer.accountId, draft });
      controls.completeSend(buffer.accountId, queued);
    } catch (failure) {
      // The text stays in the buffer, so nothing is lost by a refusal.
      setError(describeOutgoingError(failure));
    }
  }

  useEffect(() =>
    shortcuts.register("send", {
      run: () => void send(),
      unavailable: sending ? "This message is already being sent." : undefined,
    }),
  );

  return (
    <Dialog
      open
      title="New message"
      onClose={() => {
        if (!sending) {
          setOverlay(null);
        }
      }}
      className="compose-dialog"
    >
      <div className="compose-fields">
        <p className="compose-sender">
          From <span className="compose-sender-name">{sender?.label ?? "this account"}</span>
        </p>
        <Label>
          To
          <Input
            autoFocus
            disabled={sending}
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
            disabled={sending}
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
                disabled={sending}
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
                disabled={sending}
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
            disabled={sending}
            placeholder="A good place to start"
            value={draft.subject}
            onChange={(event) => controls.edit({ subject: event.target.value })}
          />
        </Label>
        <Suspense fallback={<div className="compose-editor compose-editor-loading">Loading…</div>}>
          <MarkdownEditor
            initialSource={initialBody}
            disabled={sending}
            onChange={(body) => controls.edit({ body })}
          />
        </Suspense>
        <MarkdownPreview source={draft.body} />
        <FormattingHint />
      </div>
      {error && <p role="alert">{error} Your text is still here.</p>}
      <footer className="compose-footer">
        <div>
          <Button variant="ghost" size="sm" disabled={sending} onClick={controls.discard}>
            Discard
          </Button>
          <p>Kept while Hotkey is open. Not saved on quit.</p>
        </div>
        <Button disabled={sending} title={shortcuts.label("send")} onClick={() => void send()}>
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
