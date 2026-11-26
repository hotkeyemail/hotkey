import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  type AddRequest,
  FileTooLargeError,
  MAX_ATTACHED_FILE_BYTES,
  readAsBase64,
  reloadAttachments,
} from "../../../lib/attachments";
import { describeCommandError } from "../../../lib/error";
import { commands } from "../../../lib/tauri/generated/bindings";
import { readCommand } from "../../../lib/tauri/result";

/** Attaches a file to a stored draft, and removes one. Each reloads the account's list. */
export function useDraftAttachmentActions() {
  const queryClient = useQueryClient();
  const add = useMutation({
    mutationFn: async ({ accountId, draftId, file }: AddRequest) => {
      if (file.size > MAX_ATTACHED_FILE_BYTES) {
        throw new FileTooLargeError(file.name);
      }
      return readCommand(
        commands.addDraftAttachment({
          accountId,
          draftId,
          fileName: file.name,
          contentType: file.type,
          data: await readAsBase64(file),
        }),
        describeCommandError,
      );
    },
    onSettled: (_data, _error, { accountId }) => reloadAttachments(queryClient, accountId),
  });
  const remove = useMutation({
    mutationFn: ({
      accountId,
      draftId,
      attachmentId,
    }: {
      accountId: number;
      draftId: string;
      attachmentId: string;
    }) =>
      readCommand(
        commands.removeDraftAttachment(accountId, draftId, attachmentId),
        describeCommandError,
      ),
    onSettled: (_data, _error, { accountId }) => reloadAttachments(queryClient, accountId),
  });
  return { add, remove };
}
