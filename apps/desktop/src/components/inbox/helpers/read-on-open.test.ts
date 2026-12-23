import { expect, test } from "bun:test";
import { createReadOnOpen } from "./read-on-open";

/** Read-on-open with a clock the test moves by hand, and the conversations it marked read. */
function opening() {
  const pending = new Set<() => void>();
  const marked: string[] = [];
  const readOnOpen = createReadOnOpen((_delay, callback) => {
    pending.add(callback);
    return () => pending.delete(callback);
  });
  return {
    marked,
    keepUnread: readOnOpen.keepUnread,
    open: (key: string) => readOnOpen.open(key, () => marked.push(key)),
    pass() {
      const due = [...pending];
      pending.clear();
      for (const callback of due) {
        callback();
      }
    },
  };
}

test("a conversation that stays open is marked read, and one passed over is not", () => {
  const reader = opening();
  const close = reader.open("a");
  close();
  reader.open("b");
  expect(reader.marked).toEqual([]);
  reader.pass();
  expect(reader.marked).toEqual(["b"]);
});

test("a conversation marked unread just after it was opened stays unread", () => {
  const reader = opening();
  reader.open("a");
  reader.keepUnread("a");
  reader.pass();
  expect(reader.marked).toEqual([]);
});

test("a conversation marked unread stays unread when it is opened again", () => {
  const reader = opening();
  const close = reader.open("a");
  reader.pass();
  close();
  reader.keepUnread("a");
  reader.open("a");
  reader.pass();
  expect(reader.marked).toEqual(["a"]);
});
