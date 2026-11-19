import {
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { describeCommandError } from "../error";
import { mailKeys } from "../mail";
import { type AttachmentSummary, commands } from "../tauri/generated/bindings";
import { readCommand } from "../tauri/result";

/**
 * Rust's attachments: what a message carries and what a draft has attached.
 *
 * Rust owns the bytes, the files on disk and every rule about them. A command that
 * resolves means Rust finished: a downloaded attachment is stored on this device, an
 * attached file is copied into the account's storage.
 */

/**
 * The largest file the interface reads for attaching. It mirrors Rust's
 * `MAX_ATTACHED_FILE_BYTES` only to avoid reading a file Rust would refuse; Rust
 * decides.
 */
export const MAX_ATTACHED_FILE_BYTES = 10 * 1024 * 1024;

function attachmentsKey(accountId: number) {
  return [...mailKeys.account(accountId), "attachments"];
}

/** The attachments a message lists. Only downloaded messages list any. */
export function messageAttachmentsQuery(accountId: number, messageId: number) {
  return queryOptions({
    queryKey: [...attachmentsKey(accountId), "message", messageId],
    queryFn: () =>
      readCommand(commands.messageAttachments(accountId, messageId), describeCommandError),
    // Rust's change events invalidate everything under the account's mail key.
    staleTime: 30_000,
  });
}

/** The files attached to a stored draft. A draft that is not stored has none. */
export function draftAttachmentsQuery(accountId: number, draftId: string | null) {
  return queryOptions({
    queryKey: [...attachmentsKey(accountId), "draft", draftId],
    queryFn: () =>
      draftId === null
        ? Promise.resolve([])
        : readCommand(commands.listDraftAttachments(accountId, draftId), describeCommandError),
    enabled: draftId !== null,
    staleTime: 30_000,
  });
}

function reloadAttachments(queryClient: QueryClient, accountId: number): Promise<void> {
  return queryClient.invalidateQueries({ queryKey: attachmentsKey(accountId) });
}

type AttachmentRequest = { accountId: number; attachmentId: string };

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

type AddRequest = { accountId: number; draftId: string; file: File };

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

/** A file the interface will not read because Rust would refuse it. */
export class FileTooLargeError extends Error {
  constructor(name: string) {
    super(
      `${name} is too large to attach. Files can be up to ${MAX_ATTACHED_FILE_BYTES / (1024 * 1024)} MB.`,
    );
  }
}

/** The file's bytes as base64, read without blocking the page for long. */
export async function readAsBase64(file: Blob): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const chunk = 0x8000;
  const parts: string[] = [];
  for (let start = 0; start < bytes.length; start += chunk) {
    parts.push(String.fromCharCode(...bytes.subarray(start, start + chunk)));
  }
  return btoa(parts.join(""));
}

/** A size for people: `812 B`, `12.4 KB`, `3.1 MB`. */
export function formatBytes(size: number): string {
  if (size < 1000) {
    return `${size} B`;
  }
  const units = ["KB", "MB", "GB"];
  let value = size / 1000;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const rounded = value >= 100 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${units[unit]}`;
}

/** What is true of a received attachment's bytes right now, in words. */
export function attachmentStateLabel(attachment: AttachmentSummary): string {
  if (attachment.keepOffline) {
    return "Kept offline";
  }
  if (attachment.downloaded) {
    return "Downloaded";
  }
  return attachment.availableOffline ? "Available offline" : "Not downloaded";
}

/** The attachments of an open message; waits until `enabled` (its body has downloaded). */
export function useMessageAttachments(accountId: number, messageId: number, enabled: boolean) {
  return useQuery({ ...messageAttachmentsQuery(accountId, messageId), enabled });
}
