import { expect, test } from "bun:test";
import { describeCommandError } from "../error";
import { readCommand, settleCommand } from "./result";

test("read commands preserve a safe explanation of application failures", async () => {
  const request = Promise.resolve({ status: "error", error: { kind: "unknownAccount" } } as const);
  await expect(readCommand(request, describeCommandError)).rejects.toThrow(
    "This account is unavailable.",
  );
});

test("read commands replace unknown transport diagnostics with a safe retry message", async () => {
  const request = Promise.reject(new Error("credentials=private"));
  await expect(readCommand(request, describeCommandError)).rejects.toThrow(
    "The desktop request failed. Retry to reconnect.",
  );
});

test("settled commands keep a typed failure for the caller to handle", async () => {
  const request = Promise.resolve({ status: "error", error: { kind: "unknownAccount" } } as const);
  expect(await settleCommand(request)).toEqual({
    status: "error",
    error: { kind: "unknownAccount" },
  });
});

test("settled commands sanitize transport diagnostics too", async () => {
  const request = Promise.reject(new Error("credentials=private"));
  await expect(settleCommand(request)).rejects.toThrow(
    "The desktop request failed. Retry to reconnect.",
  );
});
