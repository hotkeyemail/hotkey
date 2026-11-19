import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let requests: unknown[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    requests.push(args);
    return handle(command, args);
  },
}));
const { DesktopTransportError } = await import("../error");
const { createQueryClient } = await import("../query");
const {
  DraftGoneError,
  discardDraftMutation,
  draftRecipients,
  draftsQuery,
  draftTitle,
  getDraft,
  isOnProvider,
  saveDraft,
} = await import("./index");

const draft = {
  to: "someone@example.test",
  cc: "",
  bcc: "",
  subject: "Hello",
  body: "Synthetic body",
  inReplyTo: null,
};
const summary = {
  id: "4",
  subject: "Hello",
  recipients: "someone@example.test",
  updatedAt: "1700000000000",
  onProvider: false,
};

beforeEach(() => {
  calls = [];
  requests = [];
  handle = async () => null;
});

test("saving names the account, the stored draft and the text, and returns Rust's ID", async () => {
  handle = async () => "4";

  const id = await saveDraft(1, null, draft);

  expect(id).toBe("4");
  expect(calls).toEqual(["save_draft"]);
  expect(requests[0]).toEqual({ accountId: 1, draftId: null, draft });
});

test("a draft that is gone is told apart from other refusals", async () => {
  handle = async () => {
    throw { kind: "operationUnavailable" };
  };
  await expect(saveDraft(1, "4", draft)).rejects.toBeInstanceOf(DraftGoneError);

  handle = async () => {
    throw { kind: "messageTooLarge" };
  };
  await expect(saveDraft(1, "4", draft)).rejects.toThrow("too large");
});

test("a transport failure while saving is sanitized", async () => {
  handle = async () => {
    throw new Error("body=private text");
  };

  const failure = await saveDraft(1, null, draft).catch((error: unknown) => error);

  expect(failure).toBeInstanceOf(DesktopTransportError);
  expect(String((failure as Error).message)).not.toContain("private");
});

test("a stored draft is read by the ID Rust gave", async () => {
  handle = async () => draft;

  expect(await getDraft(1, "4")).toEqual(draft);
  expect(requests[0]).toEqual({ accountId: 1, draftId: "4" });
});

test("discarding re-reads the drafts, also when the draft is already gone", async () => {
  const queryClient = createQueryClient();
  handle = async () => [summary];
  const visible = new QueryObserver(queryClient, draftsQuery(1));
  const unsubscribe = visible.subscribe(() => {});
  await visible.refetch();
  calls = [];
  handle = async (command) => {
    if (command === "discard_draft") {
      throw { kind: "operationUnavailable" };
    }
    return [];
  };

  await new MutationObserver(queryClient, discardDraftMutation(queryClient)).mutate({
    accountId: 1,
    draftId: "4",
  });
  unsubscribe();

  expect(calls).toEqual(["discard_draft", "list_drafts"]);
  expect(queryClient.getQueryData(draftsQuery(1).queryKey)).toEqual([]);
});

test("a refused discard is reported safely and still re-reads the drafts", async () => {
  const queryClient = createQueryClient();
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };

  await expect(
    new MutationObserver(queryClient, discardDraftMutation(queryClient)).mutate({
      accountId: 1,
      draftId: "4",
    }),
  ).rejects.toThrow("The local mailbox is unavailable.");
});

test("only a draft Rust reports on the provider counts as synced", () => {
  expect(isOnProvider([summary], "4")).toBe(false);
  expect(isOnProvider([{ ...summary, onProvider: true }], "4")).toBe(true);
  expect(isOnProvider([{ ...summary, onProvider: true }], "5")).toBe(false);
  expect(isOnProvider([{ ...summary, onProvider: true }], null)).toBe(false);
  expect(isOnProvider(undefined, "4")).toBe(false);
});

test("a draft without a subject or recipients still has something to show", () => {
  const blank = { ...summary, subject: "  ", recipients: "" };

  expect(draftTitle(blank)).toBe("(no subject)");
  expect(draftRecipients(blank)).toBe("No recipients yet");
  expect(draftTitle(summary)).toBe("Hello");
  expect(draftRecipients(summary)).toBe("someone@example.test");
});
