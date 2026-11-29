import { beforeEach, expect, mock, test } from "bun:test";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let requests: { command: string; args: Record<string, unknown> | undefined }[] = [];
let handle: Handler = async () => [];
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
const {
  codeSuggestions,
  copyCode,
  dateSuggestions,
  joinMeeting,
  meetingSuggestions,
  signalsOfCategory,
  threadSignalsQuery,
} = await import("./index");

beforeEach(() => {
  requests = [];
  handle = async () => [];
});

const code = {
  kind: "verificationCode",
  value: "482913",
  evidence: "Your code is 482913",
  confidence: 90,
} as const;

test("a conversation's signals are requested by account and thread", async () => {
  handle = async () => [code];
  const queryClient = createQueryClient();

  const signals = await queryClient.ensureQueryData(threadSignalsQuery(1, 7));

  expect(signals).toEqual([code]);
  expect(requests[0]?.command).toBe("thread_signals");
  expect(requests[0]?.args).toEqual({ request: { accountId: 1, threadId: 7 } });
});

test("signals sit under their account so that account's change events refresh them", async () => {
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(threadSignalsQuery(1, 7));
  await queryClient.ensureQueryData(threadSignalsQuery(2, 7));

  await queryClient.invalidateQueries({ queryKey: mailKeys.account(1) });

  expect(queryClient.getQueryState(threadSignalsQuery(1, 7).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(threadSignalsQuery(2, 7).queryKey)?.isInvalidated).toBe(false);
});

test("a failed read throws and caches nothing", async () => {
  handle = async () => {
    throw new Error("secret mailbox path");
  };
  const queryClient = createQueryClient();

  await expect(queryClient.fetchQuery(threadSignalsQuery(1, 7))).rejects.toThrow();
  expect(queryClient.getQueryData(threadSignalsQuery(1, 7).queryKey)).toBeUndefined();
});

test("signals are picked out by category, and missing data has none", () => {
  expect(signalsOfCategory([code], "verificationCode")).toEqual([code]);
  expect(signalsOfCategory(undefined, "verificationCode")).toEqual([]);
});

test("verification codes become copy suggestions, most confident first and at most two", () => {
  const weaker = { ...code, value: "111111", confidence: 65 };
  const third = { ...code, value: "222222", confidence: 60 };
  const suggestions = codeSuggestions([code, weaker, third]);

  expect(suggestions.map((suggestion) => suggestion.title)).toEqual([
    "Copy OTP code 482913",
    "Copy OTP code 111111",
  ]);
  expect(suggestions[0]).toMatchObject({
    id: "verification-code:482913",
    evidence: code.evidence,
    confidence: 90,
    value: "482913",
  });
  expect(codeSuggestions(undefined)).toEqual([]);
  expect(codeSuggestions([])).toEqual([]);
});

test("copying a code hands only the code to Rust, which clears it later", async () => {
  handle = async () => null;

  const notice = await copyCode("482913");

  expect(requests[0]?.command).toBe("copy_sensitive_text");
  expect(requests[0]?.args).toEqual({ text: "482913" });
  expect(notice).toBe("Copied the OTP code");
});

test("a copy Rust could not make fails instead of reporting success", async () => {
  handle = async () => {
    throw new Error("clipboard path");
  };

  await expect(copyCode("482913")).rejects.toThrow();
});

const meeting = {
  kind: "meetingLink",
  value: "https://us02web.zoom.us/j/81234567890?pwd=abc",
  evidence: "Zoom · us02web.zoom.us",
  confidence: 90,
} as const;

test("a meeting link becomes one join suggestion that carries its address", () => {
  const other = { ...meeting, value: "https://meet.google.com/abc-defg-hij" };
  const suggestions = meetingSuggestions([code, meeting, other]);

  expect(suggestions).toHaveLength(1);
  expect(suggestions[0]).toMatchObject({
    title: "Join meeting",
    evidence: "Zoom · us02web.zoom.us",
    icon: "meeting",
    url: meeting.value,
  });
  expect(meetingSuggestions(undefined)).toEqual([]);
  expect(meetingSuggestions([code])).toEqual([]);
});

test("joining opens the address in the browser through Rust", async () => {
  handle = async () => null;

  const notice = await joinMeeting(meeting.value);

  expect(requests[0]?.command).toBe("open_link");
  expect(requests[0]?.args).toEqual({ url: meeting.value });
  expect(notice).toBe("Opened the meeting in your browser");
});

test("a link the browser could not open fails instead of reporting success", async () => {
  handle = async () => {
    throw "linkNotOpenable";
  };

  await expect(joinMeeting(meeting.value)).rejects.toBeDefined();
});

const dated = (value: string, evidence: string) =>
  ({ kind: "date", value, evidence, confidence: 40 }) as const;

test("detected dates become reminder suggestions, soonest first, never in the past and at most two", () => {
  const received = new Date(2026, 10, 20);
  const now = new Date(2026, 10, 28, 10);
  const suggestions = dateSuggestions(
    [
      dated("--12-20", "by Dec 20"),
      dated("2026-11-21", "on 2026-11-21"),
      dated("--12-03", "on Dec 3"),
      dated("2026-12-30", "until Dec 30, 2026"),
    ],
    received,
    now,
  );

  expect(suggestions.map((suggestion) => suggestion.id)).toEqual(["date:--12-03", "date:--12-20"]);
  expect(suggestions[0]).toMatchObject({
    evidence: "on Dec 3",
    icon: "reminder",
    confidence: 40,
    at: new Date(2026, 11, 3, 9),
  });
  expect(suggestions[0]?.title.startsWith("Remind me on ")).toBe(true);
  expect(dateSuggestions(undefined, received, now)).toEqual([]);
  expect(dateSuggestions([code], received, now)).toEqual([]);
});

test("the same day written two ways is one suggestion and does not take a second slot", () => {
  const received = new Date(2026, 10, 20);
  const now = new Date(2026, 10, 28, 10);
  const suggestions = dateSuggestions(
    [
      dated("--12-03", "on Dec 3"),
      dated("2026-12-03", "by December 3, 2026"),
      dated("2026-12-10", "until December 10, 2026"),
    ],
    received,
    now,
  );

  expect(suggestions.map((suggestion) => suggestion.at)).toEqual([
    new Date(2026, 11, 3, 9),
    new Date(2026, 11, 10, 9),
  ]);
});
