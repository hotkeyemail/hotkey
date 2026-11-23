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

describe("summarizeStandings", () => {
  const of = (...standings: AccountStanding["standing"][]): AccountStanding[] =>
    standings.map((standing, index) => ({
      accountId: index + 1,
      standing,
      phrase: "",
      summary: "",
    }));

  it("counts connected accounts when nothing else needs saying", () => {
    expect(summarizeStandings(of("synced", "synced")).text).toBe("2 accounts connected");
    expect(summarizeStandings(of("synced")).text).toBe("1 account connected");
  });

  it("says syncing, and pulses only for work in progress", () => {
    const summary = summarizeStandings(of("syncing", "synced"));
    expect(summary).toEqual({ text: "1 account syncing", tone: "normal", active: true });
    expect(summarizeStandings(of("syncing", "syncing")).text).toBe("2 accounts syncing");
  });

  it("lets attention win, without pulsing", () => {
    expect(summarizeStandings(of("syncing", "attention", "offline"))).toEqual({
      text: "1 account needs attention",
      tone: "attention",
      active: false,
    });
    expect(summarizeStandings(of("attention", "attention")).text).toBe("2 accounts need attention");
  });

  it("ranks offline above connected and never warns about a disconnected account", () => {
    expect(summarizeStandings(of("offline", "synced")).text).toBe("1 account offline");
    expect(summarizeStandings(of("disconnected", "synced"))).toEqual({
      text: "1 account connected",
      tone: "normal",
      active: false,
    });
    expect(summarizeStandings(of("disconnected")).text).toBe("No accounts connected");
    expect(summarizeStandings([]).text).toBe("");
  });
});
