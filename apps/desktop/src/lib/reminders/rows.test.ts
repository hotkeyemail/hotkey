import { describe, expect, it } from "bun:test";
import type { ListEntry } from "../conversations";
import { inboxRows } from "./rows";

function entry(key: string): ListEntry {
  return {
    key,
    accountId: 1,
    message: {} as ListEntry["message"],
    messageCount: 1,
    unreadCount: 0,
  };
}

const reminded = [entry("1:1")];
const listed = [entry("1:5"), entry("1:6")];
const opened = entry("1:9");

function keys(rows: ListEntry[]): string[] {
  return rows.map((row) => row.key);
}

describe("inbox rows with reminders", () => {
  it("keeps an opened conversation that is not in the loaded page while it stays selected", () => {
    expect(keys(inboxRows(reminded, opened, "1:9", listed))).toEqual(["1:1", "1:9", "1:5", "1:6"]);
  });

  it("drops it once the selection moves on", () => {
    expect(keys(inboxRows([], opened, "1:5", listed))).toEqual(["1:5", "1:6"]);
  });

  it("does not repeat a conversation the page or the Reminded section already shows", () => {
    expect(keys(inboxRows([], entry("1:5"), "1:5", listed))).toEqual(["1:5", "1:6"]);
    expect(keys(inboxRows(reminded, entry("1:1"), "1:1", listed))).toEqual(["1:1", "1:5", "1:6"]);
  });

  it("adds nothing when nothing was opened", () => {
    expect(keys(inboxRows(reminded, null, "1:1", listed))).toEqual(["1:1", "1:5", "1:6"]);
  });
});
