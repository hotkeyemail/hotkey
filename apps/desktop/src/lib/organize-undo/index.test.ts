import { expect, test } from "bun:test";
import { QueryObserver } from "@tanstack/react-query";
import { mailKeys } from "../mail";
import { createQueryClient } from "../query";
import { appToasts } from "../toasts";
import {
  announceUndone,
  beginLastChangeUndo,
  canUpdateLastChange,
  type LastChange,
  organizeIcon,
  readLastChange,
  rememberLastChange,
} from "./index";

const change: LastChange = {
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

  expect(readLastChange(queryClient)).toEqual(change);
});

test("mail snapshot invalidations and removals do not erase the pending undo", async () => {
  const queryClient = createQueryClient();
  rememberLastChange(queryClient, change);

  await queryClient.invalidateQueries({ queryKey: ["mail"] });
  queryClient.removeQueries({ queryKey: mailKeys.account(1) });

  expect(readLastChange(queryClient)).toEqual(change);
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
  let expiredNotices = 0;
  const closeNotice = () => {
    expiredNotices += 1;
  };
  rememberLastChange(queryClient, change, schedule, closeNotice);
  const replacement = { ...change, summary: "Moved" };
  rememberLastChange(queryClient, replacement, schedule, closeNotice);
  expect(callbacks).toHaveLength(2);
  callbacks[0]?.();
  expect(readLastChange(queryClient)).toEqual(replacement);
  expect(expiredNotices).toBe(0);
  callbacks[1]?.();
  expect(readLastChange(queryClient)).toBeNull();
  expect(expiredNotices).toBe(1);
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
  expect(readLastChange(queryClient)).toEqual(change);
  callbacks[1]?.();
  expect(readLastChange(queryClient)).toBeNull();
});

test("a delayed dismissal cannot clear a replacement undo record", () => {
  const queryClient = createQueryClient();
  const dismissOlderToast = rememberLastChange(queryClient, change);
  const replacement = { ...change, summary: "Moved" };
  const dismissCurrentToast = rememberLastChange(queryClient, replacement);

  expect(dismissOlderToast?.()).toBe(false);
  expect(readLastChange(queryClient)).toEqual(replacement);
  expect(dismissCurrentToast?.()).toBe(true);
  expect(readLastChange(queryClient)).toBeNull();
});

test("an expired undo can offer a retry until a newer change supersedes it", () => {
  const queryClient = createQueryClient();
  const callbacks: (() => void)[] = [];
  const schedule = (callback: () => void) => {
    callbacks.push(callback);
    return () => {};
  };
  rememberLastChange(queryClient, change, schedule);
  const startedUndo = readLastChange(queryClient);
  if (!startedUndo) {
    throw new Error("Missing undo record");
  }

  const finishUndo = beginLastChangeUndo(startedUndo);
  expect(finishUndo).toBeDefined();
  expect(beginLastChangeUndo(startedUndo)).toBeUndefined();
  callbacks[0]?.();
  expect(readLastChange(queryClient)).toBeNull();
  expect(canUpdateLastChange(queryClient, startedUndo)).toBe(true);

  rememberLastChange(queryClient, { ...change, summary: "Moved" }, schedule);
  callbacks[1]?.();
  expect(readLastChange(queryClient)).toBeNull();
  expect(canUpdateLastChange(queryClient, startedUndo)).toBe(false);
  finishUndo?.();
});

test("dismissing an active Undo retains its retry without retaining a visible notice", () => {
  const queryClient = createQueryClient();
  const dismiss = rememberLastChange(queryClient, change);
  const startedUndo = readLastChange(queryClient);
  if (!startedUndo) {
    throw new Error("Missing undo record");
  }
  const finishUndo = beginLastChangeUndo(startedUndo);

  expect(dismiss?.()).toBe(true);
  expect(readLastChange(queryClient)).toBeNull();
  expect(canUpdateLastChange(queryClient, startedUndo)).toBe(true);
  finishUndo?.();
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
