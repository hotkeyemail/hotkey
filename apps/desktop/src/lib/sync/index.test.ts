import { expect, test } from "bun:test";
import type { AccountStatus, SyncSnapshot } from "../tauri/generated/bindings";
import { describeAccountSync, describeElapsed, describeFirstSync, isFirstSync } from "./index";

const NOW = 1_700_000_000_000;

function status(overrides: Partial<AccountStatus> = {}): AccountStatus {
  return {
    id: 1,
    email: "person@example.test",
    authentication: "authenticated",
    connection: "online",
    syncFailed: false,
    syncActivity: "waitingForNextCheck",
    lastSyncedAt: String(NOW - 5 * 60_000),
    remoteRevocationPending: false,
    ...overrides,
  };
}

function snapshot(overrides: Partial<SyncSnapshot> = {}): SyncSnapshot {
  return {
    coverage: "complete",
    storedMessages: 10,
    downloadsPaused: false,
    requestMetrics: {
      requests: 0,
      estimatedQuotaUnits: 0,
      throttled: 0,
      backoffMs: 0,
      budgetWaitMs: 0,
      latencyP50Ms: 0,
      latencyP95Ms: 0,
      lanes: {
        foreground: { requests: 0, estimatedQuotaUnits: 0, budgetWaitMs: 0 },
        incremental: { requests: 0, estimatedQuotaUnits: 0, budgetWaitMs: 0 },
        backfill: { requests: 0, estimatedQuotaUnits: 0, budgetWaitMs: 0 },
      },
    },
    ...overrides,
  };
}

test("an idle account reports when it last finished", () => {
  expect(describeAccountSync(status(), snapshot(), NOW)).toEqual({
    state: "idle",
    summary: "Up to date",
    label: "Up to date. Last checked 5 min ago.",
  });
});

test("elapsed time reads naturally and never goes negative", () => {
  expect(describeElapsed(String(NOW - 10_000), NOW)).toBe("just now");
  expect(describeElapsed(String(NOW + 10_000), NOW)).toBe("just now");
  expect(describeElapsed(String(NOW - 3 * 3_600_000), NOW)).toBe("3 h ago");
});

test("a stopped worker outranks every other state", () => {
  const indicator = describeAccountSync(
    status({ syncFailed: true, connection: "offline" }),
    snapshot({ downloadsPaused: true }),
    NOW,
  );
  expect(indicator.state).toBe("error");
});

test("a pause the person chose shows as idle, not as progress", () => {
  const indicator = describeAccountSync(
    status({ syncActivity: "downloadsPaused" }),
    snapshot({ downloadsPaused: true }),
    NOW,
  );
  expect(indicator.state).toBe("idle");
  expect(indicator.summary).toBe("Downloads paused");
});

test("work in progress spins and names what is happening", () => {
  const firstPass = status({ syncActivity: "downloadingInbox", lastSyncedAt: null });
  expect(describeAccountSync(firstPass, snapshot(), NOW).state).toBe("working");
  expect(
    describeAccountSync(status({ syncActivity: "downloadingOlderMail" }), snapshot(), NOW),
  ).toMatchObject({ state: "working", label: "Syncing: Downloading older message details" });
});

test("the first download explains that the mailbox is not complete yet", () => {
  const indicator = describeAccountSync(
    status({ syncActivity: "downloadingRecentHeaders" }),
    snapshot({ coverage: "recentHeaders", storedMessages: 1240 }),
    NOW,
  );
  expect(indicator.state).toBe("working");
  expect(indicator.summary).toBe("Setting up your mailbox");
  expect(indicator.label).toContain(`${(1240).toLocaleString()} messages listed so far`);
});

test("the summary does not change as the last pass ages", () => {
  const later = describeAccountSync(status(), snapshot(), NOW + 3_600_000);
  expect(later.summary).toBe("Up to date");
  expect(later.label).toContain("h ago");
});

test("sign-in problems and an unreachable provider are named", () => {
  expect(
    describeAccountSync(status({ authentication: "reconnectRequired" }), undefined, NOW).state,
  ).toBe("error");
  expect(describeAccountSync(status({ authentication: "connecting" }), undefined, NOW).state).toBe(
    "offline",
  );
  expect(describeAccountSync(status({ connection: "offline" }), undefined, NOW).state).toBe(
    "offline",
  );
});

test("a missing status is either still loading or unreadable", () => {
  expect(describeAccountSync(undefined, undefined, NOW).state).toBe("idle");
  expect(describeAccountSync(undefined, undefined, NOW, true).state).toBe("error");
});

test("the first-sync banner covers only the initial recent download", () => {
  expect(isFirstSync(status(), snapshot({ coverage: "notStarted" }))).toBe(true);
  expect(isFirstSync(status(), snapshot({ coverage: "recentHeaders" }))).toBe(true);
  expect(isFirstSync(status(), snapshot({ coverage: "history" }))).toBe(false);
  expect(isFirstSync(status(), snapshot({ coverage: "complete" }))).toBe(false);
  expect(isFirstSync(status({ syncFailed: true }), snapshot({ coverage: "notStarted" }))).toBe(
    false,
  );
  expect(isFirstSync(status(), undefined)).toBe(false);
});

test("first-sync progress is a count and says when downloading is paused", () => {
  expect(describeFirstSync(snapshot({ storedMessages: 0 }))).toBe(
    "Looking for your most recent mail…",
  );
  expect(describeFirstSync(snapshot({ storedMessages: 1240 }))).toContain("listed so far");
  expect(describeFirstSync(snapshot({ downloadsPaused: true }))).toContain("paused");
});
