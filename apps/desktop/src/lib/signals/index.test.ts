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
const { codeSuggestions, copyCode, signalsOfCategory, threadSignalsQuery } = await import(
  "./index"
);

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
