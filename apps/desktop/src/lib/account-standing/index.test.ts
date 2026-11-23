import { describe, expect, it } from "bun:test";
import type { AccountStatus } from "../tauri/generated/bindings";
import { standingOf } from "./index";

const status = (authentication: AccountStatus["authentication"]) =>
  ({ authentication }) as AccountStatus;
const indicator = (state: "idle" | "working" | "offline" | "error") => ({
  state,
  summary: state,
  label: state,
});
const none = { accountId: 1, failedOperations: 0, failedMessages: 0, uncertainMessages: 0 };

describe("standingOf", () => {
  it("puts work waiting on the person above everything", () => {
    const stuck = { ...none, failedMessages: 1 };
    expect(standingOf(status("authenticated"), indicator("working"), stuck, null)).toBe(
      "attention",
    );
    expect(
      standingOf(status("authenticated"), indicator("idle"), none, {
        kind: "storageUnavailable",
      } as never),
    ).toBe("attention");
  });

  it("calls a rejected sign-in attention and a chosen disconnection disconnected", () => {
    expect(standingOf(status("reconnectRequired"), indicator("error"), none, null)).toBe(
      "attention",
    );
    expect(standingOf(status("disconnected"), indicator("offline"), none, null)).toBe(
      "disconnected",
    );
  });

  it("follows the sync indicator otherwise", () => {
    expect(standingOf(status("authenticated"), indicator("working"), none, null)).toBe("syncing");
    expect(standingOf(status("authenticated"), indicator("offline"), none, null)).toBe("offline");
    expect(standingOf(status("authenticated"), indicator("idle"), none, null)).toBe("synced");
  });
});
