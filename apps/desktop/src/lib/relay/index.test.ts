import { expect, mock, test } from "bun:test";

type Listener = (event: { payload: null }) => void;
let listener: Listener | null = null;
let unlistened = 0;
let snapshot = { availability: { kind: "on" }, accounts: [] as unknown[] };
let reads = 0;

const core = { ...(await import("@tauri-apps/api/core")) };
const events = { ...(await import("@tauri-apps/api/event")) };
mock.module("@tauri-apps/api/core", () => ({
  ...core,
  invoke: async (command: string) => {
    if (command === "relay_status") {
      reads++;
      return snapshot;
    }
    return null;
  },
}));
mock.module("@tauri-apps/api/event", () => ({
  ...events,
  listen: async (name: string, callback: Listener) => {
    if (name === "relay-status-changed") {
      listener = callback;
    }
    return () => {
      unlistened++;
    };
  },
}));
const { createQueryClient } = await import("../query");
const { observeRelayStatus, relayStatusQuery } = await import("./index");

test("a status event re-reads the snapshot and stopping releases the listener", async () => {
  const client = createQueryClient();
  await client.fetchQuery(relayStatusQuery);
  const stop = observeRelayStatus(client);
  await Promise.resolve();
  await Promise.resolve();
  const readsBefore = reads;

  snapshot = {
    availability: { kind: "on" },
    accounts: [{ accountId: 1, state: { kind: "connected" } }],
  };
  listener?.({ payload: null });
  await client.refetchQueries({ queryKey: relayStatusQuery.queryKey });

  expect(reads).toBeGreaterThan(readsBefore);
  expect(client.getQueryData(relayStatusQuery.queryKey)?.accounts).toHaveLength(1);

  stop();
  await Promise.resolve();
  await Promise.resolve();
  expect(unlistened).toBe(1);
});
