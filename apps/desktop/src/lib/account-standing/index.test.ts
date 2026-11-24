import { describe, expect, it } from "bun:test";
import type { AccountStatus } from "../tauri/generated/bindings";
import { type AccountStanding, standingOf, summarizeStandings } from "./index";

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

const standing = (
  accountId: number,
  kind: AccountStanding["standing"],
  summary: string = kind,
) => ({
  accountId,
  standing: kind,
  phrase: summary,
  summary,
});

describe("summarizeStandings", () => {
  it("reads a single account in its own words", () => {
    expect(summarizeStandings([standing(1, "synced", "Up to date")])).toEqual({
      text: "Up to date",
      tone: "normal",
      active: false,
    });
    expect(summarizeStandings([standing(1, "syncing", "Syncing")]).active).toBe(true);
    expect(summarizeStandings([standing(1, "attention", "Sync stopped")]).tone).toBe("attention");
  });

  it("counts several accounts, most urgent first", () => {
    const all = [standing(1, "synced"), standing(2, "syncing"), standing(3, "offline")];
    expect(summarizeStandings(all).text).toBe("1 account syncing");
    expect(summarizeStandings([...all, standing(4, "attention")])).toEqual({
      text: "1 account needs attention",
      tone: "attention",
      active: false,
    });
    expect(summarizeStandings([standing(1, "synced"), standing(2, "synced")]).text).toBe(
      "2 accounts connected",
    );
  });

  it("never warns about an account the person disconnected", () => {
    expect(
      summarizeStandings([standing(1, "disconnected"), standing(2, "disconnected")]).tone,
    ).toBe("normal");
  });
});
