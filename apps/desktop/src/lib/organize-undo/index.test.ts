import { expect, test } from "bun:test";
import { QueryObserver } from "@tanstack/react-query";
import { mailKeys } from "../mail";
import { createQueryClient } from "../query";
import { appToasts } from "../toasts";
import {
  announceUndone,
  beginLastChangeUndo,
  hasPendingUndo,
  type LastChange,
  organizeIcon,
  type RecordedChange,
  readLastChange,
  rememberLastChange,
  settleUndo,
  subscribePendingUndo,
} from "./index";

const change: RecordedChange = {
  summary: "Archived",
  icon: "archive",
  undo: [
    { accountId: 1, messageId: 6, change: { kind: "undo", operationId: "op-2" } },
    { accountId: 1, messageId: 7, change: { kind: "undo", operationId: "op-3" } },
  ],
  threadKey: "1:4",
};

test("a remembered change is available to a new reader, as after the inbox remounts", () => {
  const queryClient = createQueryClient();
  expect(readLastChange(queryClient)).toBeNull();

  rememberLastChange(queryClient, change);

  expect(readLastChange(queryClient)).toMatchObject(change);
});

test("mail snapshot invalidations and removals do not erase the pending undo", async () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);

  await queryClient.invalidateQueries({ queryKey: ["mail"] });
  queryClient.removeQueries({ queryKey: mailKeys.account(1) });

  expect(readLastChange(queryClient)).toMatchObject(change);
});

test("undoing clears it for every observer", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);
  const seen: unknown[] = [];
  const observer = new QueryObserver(queryClient, {
    queryKey: ["organize-undo"],
    enabled: false,
  });
  const unsubscribe = observer.subscribe((result) => seen.push(result.data));

  rememberLastChange(queryClient, null);
  unsubscribe();

  expect(readLastChange(queryClient)).toBeNull();
  expect(seen.at(-1)).toBeNull();
});

test("a notice expires, while an older timer cannot clear its replacement", () => {
  const queryClient = createQueryClient();
  const callbacks: (() => void)[] = [];
  const schedule = (callback: () => void) => {
    callbacks.push(callback);
    return () => {};
  };
  rememberLastChange(queryClient, change, schedule);
  const replacement = { ...change, summary: "Moved" };
  rememberLastChange(queryClient, replacement, schedule);
  expect(callbacks).toHaveLength(2);
  callbacks[0]?.();
  expect(readLastChange(queryClient)).toMatchObject(replacement);
  callbacks[1]?.();
  expect(readLastChange(queryClient)).toBeNull();
});

test("repeating an identical change restarts the notice lifetime", () => {
  const queryClient = createQueryClient();
  const callbacks: (() => void)[] = [];
  const schedule = (callback: () => void) => {
    callbacks.push(callback);
    return () => {};
  };
  rememberLastChange(queryClient, change, schedule);
  rememberLastChange(queryClient, change, schedule);
  callbacks[0]?.();
  expect(readLastChange(queryClient)).toMatchObject(change);
  callbacks[1]?.();
  expect(readLastChange(queryClient)).toBeNull();
});

test("an undo that ends after a newer change was recorded leaves that record alone", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);
  const attempted = readLastChange(queryClient) as LastChange;
  expect(settleUndo(attempted, 2)).toBe("retry");
  expect(settleUndo(attempted, 0)).toBe("done");

  rememberLastChange(queryClient, change);

  expect(settleUndo(attempted, 0)).toBe("superseded");
  expect(settleUndo(attempted, 2)).toBe("superseded");
});

test("a newer change stays newer after its notice is dismissed", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);
  const attempted = readLastChange(queryClient) as LastChange;
  rememberLastChange(queryClient, { ...change, summary: "Moved to trash" });

  rememberLastChange(queryClient, null);

  expect(readLastChange(queryClient)).toBeNull();
  expect(settleUndo(attempted, 2)).toBe("superseded");
});

test("an undo is still retried when only its own notice expired", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);
  const attempted = readLastChange(queryClient) as LastChange;

  rememberLastChange(queryClient, null);

  expect(settleUndo(attempted, 2)).toBe("retry");
});

test("dismissing a stale notice leaves the replacement record in place", () => {
  const queryClient = createQueryClient();
  const dismissFirst = rememberLastChange(queryClient, change, () => () => {});
  rememberLastChange(queryClient, { ...change, summary: "Moved" }, () => () => {});

  expect(dismissFirst?.()).toBe(false);
  expect(readLastChange(queryClient)?.summary).toBe("Moved");
});

test("only the current notice reports its expiry", () => {
  const queryClient = createQueryClient();
  const callbacks: (() => void)[] = [];
  const expired: string[] = [];
  const schedule = (callback: () => void) => {
    callbacks.push(callback);
    return () => {};
  };
  rememberLastChange(queryClient, change, schedule, () => expired.push("first"));
  rememberLastChange(queryClient, change, schedule, () => expired.push("second"));

  callbacks[0]?.();
  callbacks[1]?.();

  expect(expired).toEqual(["second"]);
});

test("one record is reversed by one undo at a time", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change, () => () => {});
  const attempted = readLastChange(queryClient) as LastChange;

  const finish = beginLastChangeUndo(attempted);
  expect(hasPendingUndo()).toBe(true);
  expect(beginLastChangeUndo(attempted)).toBeUndefined();
  finish?.();

  expect(hasPendingUndo()).toBe(false);
  const retry = beginLastChangeUndo(attempted);
  expect(retry).toBeDefined();
  retry?.();
});

test("subscribers hear an undo start and finish", () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change, () => () => {});
  const heard: boolean[] = [];
  const unsubscribe = subscribePendingUndo(() => heard.push(hasPendingUndo()));

  const finish = beginLastChangeUndo(readLastChange(queryClient) as LastChange);
  finish?.();
  unsubscribe();
  beginLastChangeUndo(readLastChange(queryClient) as LastChange)?.();

  expect(heard).toEqual([true, false]);
});

test("each organizing action gets the icon that matches it", () => {
  expect(organizeIcon({ kind: "move", folder: "archive" })).toBe("archive");
  expect(organizeIcon({ kind: "move", folder: "trash" })).toBe("trash");
  expect(organizeIcon({ kind: "move", folder: "spam" })).toBe("spam");
  expect(organizeIcon({ kind: "move", folder: "inbox" })).toBe("inbox");
  expect(organizeIcon({ kind: "setUnread", unread: false })).toBe("read");
  expect(organizeIcon({ kind: "setUnread", unread: true })).toBe("unread");
  expect(organizeIcon({ kind: "setStarred", starred: true })).toBe("star");
  expect(organizeIcon({ kind: "moveToMailbox", mailboxId: 3 })).toBe("folder");
});

test("a completed undo is confirmed, and the dismiss command can close it", () => {
  announceUndone(change);

  expect(appToasts.keyTarget(false)).toBe("organize-undone");

  appToasts.close("organize-undone");
});
