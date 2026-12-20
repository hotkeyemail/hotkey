import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { QueryClient } from "@tanstack/react-query";
import { DesktopRequestError } from "../../../lib/error";
import {
  hasPendingUndo,
  type LastChange,
  type RecordedChange,
  readLastChange,
  rememberLastChange,
  UNDONE_TOAST_ID,
} from "../../../lib/organize-undo";
import { createQueryClient } from "../../../lib/query";
import type {
  OrganizeRequest,
  RestoreReminderRequest,
} from "../../../lib/tauri/generated/bindings";
import { appToasts } from "../../../lib/toasts";
import { type InboxSelection, selectOnly } from "./landing";
import { type UndoPorts, undoChange } from "./undo-change";

const view = "/false";
const elsewhere = selectOnly("1:9", view);

function reversal(messageId: number): OrganizeRequest {
  return { accountId: 1, messageId, change: { kind: "undo", operationId: `op-${messageId}` } };
}

const archived: RecordedChange = {
  summary: "Archived",
  icon: "archive",
  undo: [reversal(6), reversal(7), reversal(8)],
  threadKey: "1:4",
};
const trashed: RecordedChange = { ...archived, summary: "Moved to trash", threadKey: "1:5" };
const reminded: RecordedChange = {
  summary: "Reminder set",
  icon: "reminder",
  undo: [],
  reminder: { accountId: 1, threadId: 4, previousDueAt: "5000" },
  threadKey: "1:4",
};

let queryClient: QueryClient;
let screen: {
  selection: InboxSelection;
  problem: string;
  reversed: OrganizeRequest[];
  restored: RestoreReminderRequest[];
};
let ports: UndoPorts;

/** Remembers a change without starting its eight-second expiry. */
function remember(change: RecordedChange | null): void {
  rememberLastChange(queryClient, change, () => () => undefined);
}

function offered(): LastChange {
  const change = readLastChange(queryClient);
  if (change === null) {
    throw new Error("No change can be undone.");
  }
  return change;
}

beforeEach(() => {
  queryClient = createQueryClient();
  screen = { selection: elsewhere, problem: "an earlier problem", reversed: [], restored: [] };
  ports = {
    report: (problem) => {
      screen.problem = problem;
    },
    select: (update) => {
      screen.selection = update(screen.selection);
    },
    organizeMessage: async (request) => screen.reversed.push(request),
    restoreReminder: async (request) => screen.restored.push(request),
    record: remember,
  };
});

afterEach(() => {
  appToasts.close(UNDONE_TOAST_ID);
  // A claim that is never released would disable the row menu for the rest of the session.
  expect(hasPendingUndo()).toBe(false);
});

/** Whether the notice that confirms an undo is on screen. */
function announced(): boolean {
  return appToasts.keyTarget(false) === UNDONE_TOAST_ID;
}

describe("undoing a message change", () => {
  test("reverses every message, clears Undo and selects the conversation again", async () => {
    remember(archived);
    await undoChange(ports, offered());
    expect(screen.reversed).toEqual(archived.undo);
    expect(screen.problem).toBe("");
    expect(announced()).toBe(true);
    expect(screen.selection).toEqual(selectOnly("1:4", view));
    expect(readLastChange(queryClient)).toBeNull();
  });

  test("tries every message and keeps only the refused one for another attempt", async () => {
    remember(archived);
    const refuseSeven: UndoPorts = {
      ...ports,
      organizeMessage: async (request) => {
        if (request.messageId === 7) {
          throw new DesktopRequestError("This mail change is no longer available.");
        }
        screen.reversed.push(request);
      },
    };
    await undoChange(refuseSeven, offered());
    expect(screen.reversed).toEqual([reversal(6), reversal(8)]);
    expect(screen.problem).toBe(
      "1 of 3 changes could not be undone. This mail change is no longer available.",
    );
    expect(offered()).toMatchObject({ summary: "Archived", undo: [reversal(7)] });
    expect(screen.selection).toBe(elsewhere);
    expect(announced()).toBe(false);

    await undoChange(ports, offered());
    expect(screen.reversed.at(-1)).toEqual(reversal(7));
    expect(readLastChange(queryClient)).toBeNull();
  });

  for (const refused of [false, true]) {
    test(`keeps a newer change when an older undo ${refused ? "is refused" : "finishes"}`, async () => {
      remember({ ...archived, undo: [reversal(6)] });
      const answer = Promise.withResolvers<void>();
      const undoing = undoChange({ ...ports, organizeMessage: () => answer.promise }, offered());
      remember(trashed);
      if (refused) {
        answer.reject(new DesktopRequestError("This mail change is no longer available."));
      } else {
        answer.resolve();
      }
      await undoing;
      expect(offered()).toMatchObject(trashed);
      expect(screen.selection).toBe(elsewhere);
    });
  }

  test("does not undo the same change twice at once", async () => {
    remember(archived);
    const change = offered();
    await Promise.all([undoChange(ports, change), undoChange(ports, change)]);
    expect(screen.reversed).toEqual(archived.undo);
  });
});

describe("undoing a reminder change", () => {
  test("gives the engine the earlier time, or none to remove the reminder", async () => {
    for (const previousDueAt of ["5000", null]) {
      remember({ ...reminded, reminder: { accountId: 1, threadId: 4, previousDueAt } });
      await undoChange(ports, offered());
      expect(announced()).toBe(false);
      expect(screen.restored.at(-1)).toEqual({ accountId: 1, threadId: 4, previousDueAt });
      expect(readLastChange(queryClient)).toBeNull();
      expect(screen.selection).toEqual(selectOnly("1:4", view));
    }
  });

  test("keeps it for another attempt when it is refused", async () => {
    remember(reminded);
    const refusing: UndoPorts = {
      ...ports,
      restoreReminder: () => Promise.reject(new DesktopRequestError("The mailbox is unavailable.")),
    };
    await undoChange(refusing, offered());
    expect(screen.problem).toBe("The mailbox is unavailable.");
    expect(offered()).toMatchObject(reminded);
    expect(screen.selection).toBe(elsewhere);
  });

  for (const refused of [false, true]) {
    test(`keeps a newer change when an older undo ${refused ? "is refused" : "finishes"}`, async () => {
      remember(reminded);
      const answer = Promise.withResolvers<void>();
      const undoing = undoChange({ ...ports, restoreReminder: () => answer.promise }, offered());
      remember(trashed);
      if (refused) {
        answer.reject(new DesktopRequestError("The mailbox is unavailable."));
      } else {
        answer.resolve();
      }
      await undoing;
      expect(offered()).toMatchObject(trashed);
      expect(screen.selection).toBe(elsewhere);
    });
  }
});
