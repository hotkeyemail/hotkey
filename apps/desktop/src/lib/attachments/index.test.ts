import { beforeEach, expect, mock, test } from "bun:test";
import { QueryClient } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: { command: string; args: Record<string, unknown> | undefined }[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push({ command, args });
    return handle(command, args);
  },
}));
const {
  attachmentStateLabel,
  attachmentSuggestions,
  draftAttachmentsQuery,
  FileTooLargeError,
  formatBytes,
  MAX_ATTACHED_FILE_BYTES,
  messageAttachmentsQuery,
  readAsBase64,
} = await import("./index");

beforeEach(() => {
  calls = [];
  handle = async () => null;
});

const attachment = {
  id: "7",
  fileName: "plan.pdf",
  contentType: "application/pdf",
  size: 1234,
  inline: false,
  downloaded: false,
  keepOffline: false,
  availableOffline: false,
};

test("sizes read as people write them", () => {
  expect(formatBytes(0)).toBe("0 B");
  expect(formatBytes(999)).toBe("999 B");
  expect(formatBytes(1000)).toBe("1 KB");
  expect(formatBytes(12_400)).toBe("12.4 KB");
  expect(formatBytes(3_100_000)).toBe("3.1 MB");
  expect(formatBytes(250_000_000)).toBe("250 MB");
});

test("the state label says what is on this device, most specific first", () => {
  expect(attachmentStateLabel(attachment)).toBe("Not downloaded");
  expect(attachmentStateLabel({ ...attachment, availableOffline: true })).toBe("Available offline");
  expect(attachmentStateLabel({ ...attachment, downloaded: true, availableOffline: true })).toBe(
    "Downloaded",
  );
  expect(attachmentStateLabel({ ...attachment, downloaded: true, keepOffline: true })).toBe(
    "Kept offline",
  );
});

test("a file is sent as standard base64, even a large one", async () => {
  expect(await readAsBase64(new Blob([new Uint8Array([102, 111, 111, 98, 97, 114])]))).toBe(
    "Zm9vYmFy",
  );
  expect(await readAsBase64(new Blob([]))).toBe("");
  const large = new Uint8Array(200_000).map((_, index) => index % 251);
  const encoded = await readAsBase64(new Blob([large]));
  expect(Uint8Array.from(atob(encoded), (character) => character.charCodeAt(0))).toEqual(large);
});

test("a file Rust would refuse is not read", () => {
  expect(MAX_ATTACHED_FILE_BYTES).toBe(10 * 1024 * 1024);
  expect(new FileTooLargeError("huge.iso").message).toBe(
    "huge.iso is too large to attach. Files can be up to 10 MB.",
  );
});

test("a message's attachments are one account-scoped command", async () => {
  handle = async () => [attachment];
  const queryClient = new QueryClient();
  const listed = await queryClient.fetchQuery(messageAttachmentsQuery(3, 12));
  expect(listed).toEqual([attachment]);
  expect(calls).toEqual([
    { command: "message_attachments", args: { accountId: 3, messageId: 12 } },
  ]);
});

test("a draft that is not stored has no attachments and asks Rust nothing", async () => {
  const queryClient = new QueryClient();
  expect(await queryClient.fetchQuery(draftAttachmentsQuery(3, null))).toEqual([]);
  expect(calls).toEqual([]);
});

test("an attachment not yet on this device is offered to open or download", () => {
  const suggestions = attachmentSuggestions([attachment]);

  expect(suggestions.map((suggestion) => suggestion.title)).toEqual([
    "Open plan.pdf",
    "Download plan.pdf",
  ]);
  expect(suggestions[0]).toMatchObject({
    id: "attachment-open:7",
    evidence: "1.2 KB · Not downloaded",
    icon: "attachment",
    attachmentId: "7",
    action: "open",
  });
  expect(suggestions[1]?.action).toBe("download");
});

test("a downloaded attachment is offered only to open", () => {
  const suggestions = attachmentSuggestions([{ ...attachment, downloaded: true }]);

  expect(suggestions.map((suggestion) => suggestion.action)).toEqual(["open"]);
});

test("embedded images are not offered and at most four attachments are", () => {
  const files = ["a", "b", "c", "d", "e"].map((id) => ({ ...attachment, id, downloaded: true }));
  const embedded = { ...attachment, id: "logo", inline: true };

  expect(attachmentSuggestions([embedded, ...files])).toHaveLength(4);
  expect(attachmentSuggestions([embedded])).toEqual([]);
  expect(attachmentSuggestions(undefined)).toEqual([]);
});
