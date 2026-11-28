import { expect, test } from "bun:test";
import { monitorRestart } from "./restart";

test("IPC failure keeps editing blocked; Rust rollback releases it even if saving is stalled", async () => {
  let poll = async (): Promise<void> => {};
  let closed = 0;
  let cancelled = 0;
  let state = "transportFailure";
  monitorRestart(
    async () => {
      if (state === "transportFailure") {
        throw new Error("IPC unavailable");
      }
      return { kind: state };
    },
    () => closed++,
    (next) => {
      poll = next;
      return () => cancelled++;
    },
  );
  await poll();
  expect(closed).toBe(0);
  state = "preparingRestart";
  await poll();
  expect(closed).toBe(0);
  state = "restartBlocked";
  await poll();
  expect(closed).toBe(1);
  expect(cancelled).toBe(1);
});

test("a late poll from a disposed attempt cannot dismiss a later dialog", async () => {
  let poll = async (): Promise<void> => {};
  let resolve!: (state: { kind: string }) => void;
  const pending = new Promise<{ kind: string }>((done) => {
    resolve = done;
  });
  let closed = false;
  const stop = monitorRestart(
    () => pending,
    () => {
      closed = true;
    },
    (next) => {
      poll = next;
      return () => {};
    },
  );
  const running = poll();
  stop();
  resolve({ kind: "restartBlocked" });
  await running;
  expect(closed).toBe(false);
});

test("restart polling waits for the current snapshot before reading again", async () => {
  let poll = async (): Promise<void> => {};
  let reads = 0;
  const stop = monitorRestart(
    async () => {
      reads++;
      return { kind: "preparingRestart" };
    },
    () => {},
    (next) => {
      poll = next;
      return () => {};
    },
  );
  await Promise.all([poll(), poll()]);
  expect(reads).toBe(1);
  await poll();
  expect(reads).toBe(2);
  stop();
});
