import { expect, test } from "bun:test";
import type { RelaySnapshot } from "../../../lib/tauri/generated/bindings";
import { relayStatusText } from "./relay-status";

type State = RelaySnapshot["accounts"][number]["state"]["kind"];

function on(...states: State[]): RelaySnapshot {
  return {
    availability: { kind: "on" },
    accounts: states.map((kind, index) => ({ accountId: index + 1, state: { kind } })),
  };
}

test("a build without a relay and an off setting both say mail is checked on a schedule", () => {
  expect(relayStatusText({ availability: { kind: "notConfigured" }, accounts: [] })).toContain(
    "no relay",
  );
  expect(relayStatusText({ availability: { kind: "off" }, accounts: [] })).toStartWith("Off.");
});

test("connected accounts are counted out of the accounts push can serve", () => {
  expect(relayStatusText(on("connected", "connected"))).toBe("Connected for 2 of 2 accounts.");
  expect(relayStatusText(on("connected"))).toBe("Connected for 1 of 1 account.");
  expect(relayStatusText(on("connected", "retrying", "connecting"))).toContain(
    "Connected for 1 of 3 accounts.",
  );
  expect(relayStatusText(on("connected", "unavailable"))).toBe("Connected for 1 of 1 account.");
});

test("accounts push cannot serve and an empty list are described apart", () => {
  expect(relayStatusText(on())).toBe("No accounts are connected yet.");
  expect(relayStatusText(on("unavailable"))).toContain("isn't available");
  expect(relayStatusText(on("retrying"))).toContain("reconnecting");
});
