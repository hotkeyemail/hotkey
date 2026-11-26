import { Button } from "@hotkey/ui";
import { CloseIcon, DraftIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useRef, useState } from "react";
import { draftAttachmentsQuery, formatBytes } from "../../lib/attachments";
import type { ComposerSnapshot } from "../../lib/composer";
import { describeError } from "../../lib/error";
import { ComposerPaperclipIcon } from "./composer-icons";
import { useComposerControls } from "./hooks/use-composer-controls";
import { useDraftAttachmentActions } from "./hooks/use-draft-attachment-actions";

type ComposerAttachmentsProps = {
  composer: ComposerSnapshot;
  /** The message is being sent, discarded or moved: nothing may change. */
  busy: boolean;
  before: ReactNode;
  after: ReactNode;
};

/**
 * The files attached to the message being written, and the control that attaches more.
 *
 * A file counts as attached only when Rust has copied it into the account's storage, so
 * the person's original can be moved or deleted at once. Attaching stores the draft first,
 * because the files belong to a stored draft.
 */
export function ComposerAttachments({ composer, busy, before, after }: ComposerAttachmentsProps) {
  const controls = useComposerControls();
  const attached = useQuery(draftAttachmentsQuery(composer.accountId, composer.draftId));
  const actions = useDraftAttachmentActions();
  const input = useRef<HTMLInputElement>(null);
  const [error, setError] = useState("");
  const [attaching, setAttaching] = useState(false);
  const files = attached.data ?? [];
  const disabled = busy || attaching;

  async function attach(selected: FileList | null) {
    if (!selected || selected.length === 0) {
      return;
    }
    const chosen = Array.from(selected);
    // The same file can be chosen again straight after.
    if (input.current) {
      input.current.value = "";
    }
    setError("");
    setAttaching(true);
    try {
      const draftId = await controls.prepareToSend();
      if (draftId === null) {
        setError("Nothing was attached: the message could not be saved first.");
        return;
      }
      for (const file of chosen) {
        await actions.add.mutateAsync({ accountId: composer.accountId, draftId, file });
      }
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : describeError(failure));
    } finally {
      setAttaching(false);
    }
  }

  async function remove(attachmentId: string) {
    if (composer.draftId === null) {
      return;
    }
    setError("");
    try {
      await actions.remove.mutateAsync({
        accountId: composer.accountId,
        draftId: composer.draftId,
        attachmentId,
      });
    } catch (failure) {
      setError(describeError(failure));
    }
  }

  return (
    <>
      <section className="compose-attachments" aria-label="Attachments">
        {files.length > 0 && (
          <ul className="attachment-list">
            {files.map((file) => (
              <li className="attachment" key={file.id}>
                <DraftIcon />
                <span className="attachment-details">
                  <strong className="attachment-name">{file.fileName}</strong>
                  <span className="attachment-meta">{formatBytes(file.size)}</span>
                </span>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  disabled={disabled}
                  aria-label={`Remove ${file.fileName}`}
                  onClick={() => void remove(file.id)}
                >
                  <CloseIcon />
                </Button>
              </li>
            ))}
          </ul>
        )}
        {error && <p role="alert">{error}</p>}
      </section>
      <div className="compose-footer-bar">
        {before}
        <input
          ref={input}
          type="file"
          multiple
          hidden
          tabIndex={-1}
          aria-hidden="true"
          onChange={(event) => void attach(event.target.files)}
        />
        <Button variant="outline" disabled={disabled} onClick={() => input.current?.click()}>
          <ComposerPaperclipIcon /> {attaching ? "Attaching…" : "Attach"}
        </Button>
        {after}
      </div>
    </>
  );
}
