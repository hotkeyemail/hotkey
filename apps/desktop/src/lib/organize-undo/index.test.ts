import { expect, test } from "bun:test";
import { QueryObserver } from "@tanstack/react-query";
import { mailKeys } from "../mail";
import { createQueryClient } from "../query";
import {
  type LastChange,
  type RecordedChange,
  readLastChange,
  rememberLastChange,
  settleUndo,
} from "./index";

const change: RecordedChange = {
  summary: "Archived",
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
