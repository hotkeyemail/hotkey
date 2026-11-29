import { beforeEach, expect, mock, test } from "bun:test";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let requests: { command: string; args: Record<string, unknown> | undefined }[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    requests.push({ command, args });
    return handle(command, args);
  },
}));
const { createQueryClient } = await import("../query");
const { mailKeys } = await import("../mail");
const { threadUnsubscribeQuery, unsubscribe, unsubscribeSuggestion } = await import("./index");

beforeEach(() => {
  requests = [];
  handle = async () => null;
});

const outcomes =
  (outcome: unknown): Handler =>
  async () =>
    outcome;

test("an offer is read per conversation and sits under its account's mail key", async () => {
  handle = outcomes("oneClick");
  const queryClient = createQueryClient();

  const kind = await queryClient.ensureQueryData(threadUnsubscribeQuery(1, 7));
  await queryClient.ensureQueryData(threadUnsubscribeQuery(2, 7));
  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect(kind).toBe("oneClick");
  expect(requests[0]?.command).toBe("thread_unsubscribe");
  expect(requests[0]?.args).toEqual({ request: { accountId: 1, threadId: 7 } });
  expect(queryClient.getQueryState(threadUnsubscribeQuery(1, 7).queryKey)?.isInvalidated).toBe(
    true,
  );
  expect(queryClient.getQueryState(threadUnsubscribeQuery(2, 7).queryKey)?.isInvalidated).toBe(
    false,
  );
});

test("each kind of offer is one Unsubscribe row that says what it will do", () => {
  expect(unsubscribeSuggestion(undefined)).toBeUndefined();
  expect(unsubscribeSuggestion(null)).toBeUndefined();
  const rows = (["oneClick", "mailto", "link"] as const).map(unsubscribeSuggestion);

  expect(rows.map((row) => row?.title)).toEqual(["Unsubscribe", "Unsubscribe", "Unsubscribe"]);
  expect(rows.map((row) => row?.evidence)).toEqual([
    "Asks the sender to remove you",
    "Emails a removal request, with undo",
    "Opens the sender's unsubscribe page",
  ]);
  expect(rows[0]).toMatchObject({ id: "unsubscribe", icon: "unsubscribe", confidence: 30 });
});

test("running it sends only the conversation, never an address", async () => {
  handle = outcomes({ kind: "unsubscribed" });

  const result = await unsubscribe(1, 7);

  expect(requests[0]?.command).toBe("unsubscribe");
  expect(requests[0]?.args).toEqual({ request: { accountId: 1, threadId: 7 } });
  expect(result.notice).toBe("Unsubscribed. The sender accepted the request.");
});

test("every outcome has a notice that does not claim more than happened", async () => {
  const notices: Record<string, string> = {
    rejected: "The sender did not accept the request.",
    refused: "Hotkey will not contact that address.",
    unreachable: "The sender could not be reached. Try again.",
    notOffered: "This message has no unsubscribe option.",
  };
  for (const [kind, notice] of Object.entries(notices)) {
    handle = outcomes({ kind });
    expect((await unsubscribe(1, 7)).notice).toBe(notice);
  }
});

test("a link is opened in the browser through Rust", async () => {
  handle = async (command) =>
    command === "unsubscribe" ? { kind: "openLink", url: "https://l.example.test/u" } : null;

  const result = await unsubscribe(1, 7);

  expect(requests.map((request) => request.command)).toEqual(["unsubscribe", "open_link"]);
  expect(requests[1]?.args).toEqual({ url: "https://l.example.test/u" });
  expect(result.notice).toBe("Opened the sender's unsubscribe page.");
});

test("a queued mail hands back the outgoing message for the send toast and no notice", async () => {
  const outgoing = { id: "5", state: "scheduled" };
  handle = outcomes({ kind: "mailQueued", outgoing });

  const result = await unsubscribe(1, 7);

  expect(result).toEqual({ notice: "", queued: outgoing as never });
});

test("a failed command throws instead of reporting success", async () => {
  handle = async () => {
    throw new Error("secret address");
  };

  await expect(unsubscribe(1, 7)).rejects.toBeDefined();
});
