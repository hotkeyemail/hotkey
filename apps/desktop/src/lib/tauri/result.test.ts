import { expect, test } from "bun:test";
import { describeCommandError } from "../error";
import { readCommand } from "./result";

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
