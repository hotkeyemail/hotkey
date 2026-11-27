import { Button } from "@hotkey/ui";
import { attachmentStateLabel, formatBytes } from "../../lib/attachments";
import { describeError } from "../../lib/error";
import { isContextMenuKey, type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import type { AttachmentSummary } from "../../lib/tauri/generated/bindings";
import { useAttachmentActions } from "./hooks/use-attachment-actions";
import { useMessageAttachments } from "./hooks/use-message-attachments";

type MessageAttachmentsProps = {
  accountId: number;
  messageId: number;
  /** Attachments are listed once the message's body has downloaded. */
  ready: boolean;
};

/**
 * The files an open message carries, each with what is true of it on this device and
 * what can be done: open it (downloading first when needed), download it, keep it so it is
 * never removed to free space. Nothing is fetched until the person asks.
 */
export function MessageAttachments({ accountId, messageId, ready }: MessageAttachmentsProps) {
  const attachments = useMessageAttachments(accountId, messageId, ready);
  const actions = useAttachmentActions();
  if (!ready || !attachments.data || attachments.data.length === 0) {
    return null;
  }
  const failure = actions.open.error ?? actions.download.error ?? actions.keepOffline.error;
  return (
    <section className="attachments" aria-label="Attachments">
      <h2 className="attachments-title">
        {attachments.data.length === 1 ? "1 attachment" : `${attachments.data.length} attachments`}
      </h2>
      <ul className="attachment-list">
        {attachments.data.map((attachment) => (
          <AttachmentRow
            key={attachment.id}
            attachment={attachment}
            busy={
              actions.open.isPending || actions.download.isPending || actions.keepOffline.isPending
            }
            open={() => actions.open.mutate({ accountId, attachmentId: attachment.id })}
            download={() => actions.download.mutate({ accountId, attachmentId: attachment.id })}
            keepOffline={(keep) =>
              actions.keepOffline.mutate({ accountId, attachmentId: attachment.id, keep })
            }
          />
        ))}
      </ul>
      {failure && <p role="alert">{describeError(failure)}</p>}
    </section>
  );
}

type AttachmentRowProps = {
  attachment: AttachmentSummary;
  busy: boolean;
  open: () => void;
  download: () => void;
  keepOffline: (keep: boolean) => void;
};

function AttachmentRow({ attachment, busy, open, download, keepOffline }: AttachmentRowProps) {
  const offlineLabel = attachment.keepOffline ? "Remove offline copy" : "Keep offline";
  const toggleOffline = () => keepOffline(!attachment.keepOffline);
  function openMenu(anchor?: HTMLElement) {
    const items: NativeMenuItem[] = [
      { kind: "item", text: "Open", action: open, enabled: !busy },
      ...(!attachment.downloaded
        ? [{ kind: "item" as const, text: "Download", action: download, enabled: !busy }]
        : []),
      { kind: "item", text: offlineLabel, action: toggleOffline, enabled: !busy },
    ];
    void popUpMenu(items, anchor).catch(() => undefined);
  }

  function openMenuFromKeyboard(event: React.KeyboardEvent<HTMLButtonElement>) {
    if (isContextMenuKey(event)) {
      event.preventDefault();
      openMenu(event.currentTarget);
    }
  }

  return (
    <li
      className="attachment"
      data-downloaded={attachment.downloaded}
      onContextMenu={(event) => {
        event.preventDefault();
        openMenu();
      }}
    >
      <span className="attachment-details">
        <strong className="attachment-name" data-selectable>
          {attachment.fileName}
        </strong>
        <span className="attachment-meta">
          {formatBytes(attachment.size)} · {attachmentStateLabel(attachment)}
          {attachment.inline ? " · Embedded in the message" : ""}
        </span>
      </span>
      <span className="attachment-actions">
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={open}
          onKeyDown={openMenuFromKeyboard}
        >
          Open
        </Button>
        {!attachment.downloaded && (
          <Button
            variant="ghost"
            size="sm"
            disabled={busy}
            onClick={download}
            onKeyDown={openMenuFromKeyboard}
          >
            Download
          </Button>
        )}
        <Button
          variant="ghost"
          size="sm"
          disabled={busy}
          aria-pressed={attachment.keepOffline}
          title="Keep a copy on this device so it is never removed to free space"
          onClick={toggleOffline}
          onKeyDown={openMenuFromKeyboard}
        >
          {offlineLabel}
        </Button>
      </span>
    </li>
  );
}
