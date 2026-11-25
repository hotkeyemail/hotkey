import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type AttachmentRequest, reloadAttachments } from "../../../lib/attachments";
import { describeCommandError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Downloads, opens and keeps a received attachment. Each reloads the account's list. */
export function useAttachmentActions() {
  const queryClient = useQueryClient();
  const settled = (_data: unknown, _error: Error | null, { accountId }: { accountId: number }) =>
    reloadAttachments(queryClient, accountId);
  const download = useMutation({
    mutationFn: ({ accountId, attachmentId }: AttachmentRequest) =>
      readCommand(commands.downloadAttachment(accountId, attachmentId), describeCommandError),
    // Also after a failure: the file may have been stored before the transport failed.
    onSettled: settled,
  });
  const open = useMutation({
    mutationFn: ({ accountId, attachmentId }: AttachmentRequest) =>
      readCommand(commands.openAttachment(accountId, attachmentId), describeCommandError),
    onSettled: settled,
  });
  const keepOffline = useMutation({
    mutationFn: ({ accountId, attachmentId, keep }: AttachmentRequest & { keep: boolean }) =>
      readCommand(
        commands.keepAttachmentOffline(accountId, attachmentId, keep),
        describeCommandError,
      ),
    onSettled: settled,
  });
  return { download, open, keepOffline };
}
