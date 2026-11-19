import { describe, expect, test } from "bun:test";
import {
  describeAccountError,
  describeCommandError,
  describeDeveloperError,
  describeError,
  describeShortcutError,
  describeTransportError,
} from "./index";

describe("desktop error presentation", () => {
  test("reports actionable mail failures", () => {
    expect(describeCommandError({ kind: "unknownAccount" })).toBe("This account is unavailable.");
    expect(describeCommandError({ kind: "readUnavailable" })).toContain("does not support");
    expect(describeCommandError({ kind: "messageNotFound" })).toContain("message is unavailable");
  });

  test("explains why a message could not be queued without exposing its content", () => {
    expect(describeCommandError({ kind: "invalidRecipients" })).toContain("at least one");
    expect(describeCommandError({ kind: "sendUnavailable" })).toBe(
      "This account cannot send mail.",
    );
    expect(describeCommandError({ kind: "messageTooLarge" })).toContain("too large");
    const withRecipient = { kind: "invalidRecipients", recipient: "secret@example.test" };
    expect(describeError(withRecipient)).not.toContain("secret");
  });

  test("distinguishes an uncertain save from a confirmed failure", () => {
    expect(describeShortcutError({ kind: "commitUncertain" })).toContain("Restart Hotkey");
    expect(describeShortcutError({ kind: "writeFailed" })).toContain("have not changed");
  });

  test("account failures separate provider rejection from local credential-store failure", () => {
    expect(describeAccountError({ kind: "identityMismatch" })).toContain("original account");
    expect(describeAccountError({ kind: "credentialStoreUnavailable" })).toContain(
      "credential store",
    );
    expect(describeAccountError({ kind: "providerFailed" })).not.toContain("credential store");
    expect(describeError({ kind: "authorizationTimedOut" })).toContain("too long");
  });

  test("unknown transport failures expose no raw diagnostics", () => {
    expect(describeError(new Error("secret@example.test token=private"))).not.toContain("secret");
    expect(describeError({ kind: "unknownAccount", token: "private" })).toBe(
      "This account is unavailable.",
    );
    expect(describeTransportError()).toBe("The desktop request failed. Retry to reconnect.");
    expect(describeDeveloperError({ kind: "debugBuildRequired" })).toContain("debug build");
  });
});

test("native integration failures use safe copy and ignore native diagnostics", async () => {
  const { describeIntegrationError } = await import("./index");
  expect(describeIntegrationError({ kind: "startupUnconfirmed" })).toContain("Refresh");
  expect(describeError({ kind: "startupUpdateFailed", detail: "private app path" })).not.toContain(
    "private app path",
  );
});
