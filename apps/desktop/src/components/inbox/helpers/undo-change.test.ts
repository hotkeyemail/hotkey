import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { DesktopRequestError } from "../../../lib/error";
import type {
  OrganizeRequest,
  RestoreReminderRequest,
} from "../../../lib/tauri/generated/bindings";
import type { AppToastData } from "../../../lib/toasts";
import { createUndoOffer, type RecordedChange, type UndoOffer } from "../../../lib/undo-offer";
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

let undoOffer: UndoOffer;
let notifications: Map<string, AppToastData | undefined>;
let screen: {
  selection: InboxSelection;
  problem: string;
  reversed: OrganizeRequest[];
  restored: RestoreReminderRequest[];
};
let ports: UndoPorts;

beforeEach(() => {
  notifications = new Map();
  undoOffer = createUndoOffer(
    {
      add: ({ id, data }) => {
        notifications.set(id, data);
        return id;
      },
      close: (id) => {
        notifications.delete(id);
      },
    },
    () => () => undefined,
  );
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
    startUndo: undoOffer.startUndo,
  };
});

afterEach(() => {
  // A claim that is never released would disable the row menu for the rest of the session.
  expect(undoOffer.isUndoRunning()).toBe(false);
});

/** Whether the notice that confirms an undo is on screen. */
function announced(): boolean {
  return [...notifications.values()].some((data) => data?.icon === "undo");
}

describe("undoing a message change", () => {
  test("reverses every message, clears Undo and selects the conversation again", async () => {
    undoOffer.offer(archived);
    await undoChange(ports);
    expect(screen.reversed).toEqual(archived.undo);
    expect(screen.problem).toBe("");
    expect(announced()).toBe(true);
    expect(screen.selection).toEqual(selectOnly("1:4", view));
    expect(undoOffer.latest()).toBeNull();
  });

  test("tries every message and keeps only the refused one for another attempt", async () => {
    undoOffer.offer(archived);
    const refuseSeven: UndoPorts = {
      ...ports,
      organizeMessage: async (request) => {
        if (request.messageId === 7) {
          throw new DesktopRequestError("This mail change is no longer available.");
        }
        screen.reversed.push(request);
      },
    };
    await undoChange(refuseSeven);
    expect(screen.reversed).toEqual([reversal(6), reversal(8)]);
    expect(screen.problem).toBe(
      "1 of 3 changes could not be undone. This mail change is no longer available.",
    );
    expect(undoOffer.latest()).toMatchObject({ summary: "Archived", undo: [reversal(7)] });
    expect(screen.selection).toBe(elsewhere);
    expect(announced()).toBe(false);

    await undoChange(ports);
    expect(screen.reversed.at(-1)).toEqual(reversal(7));
    expect(undoOffer.latest()).toBeNull();
  });

  for (const refused of [false, true]) {
    test(`keeps a newer change when an older undo ${refused ? "is refused" : "finishes"}`, async () => {
      undoOffer.offer({ ...archived, undo: [reversal(6)] });
      const answer = Promise.withResolvers<void>();
      const undoing = undoChange({ ...ports, organizeMessage: () => answer.promise });
      undoOffer.offer(trashed);
      if (refused) {
        answer.reject(new DesktopRequestError("This mail change is no longer available."));
      } else {
        answer.resolve();
      }
      await undoing;
      expect(undoOffer.latest()).toMatchObject(trashed);
      expect(screen.selection).toBe(elsewhere);
    });
  }

  test("does not undo the same change twice at once", async () => {
    undoOffer.offer(archived);
    await Promise.all([undoChange(ports), undoChange(ports)]);
    expect(screen.reversed).toEqual(archived.undo);
  });
});

describe("undoing a reminder change", () => {
  test("gives the engine the earlier time, or none to remove the reminder", async () => {
    for (const previousDueAt of ["5000", null]) {
      undoOffer.offer({ ...reminded, reminder: { accountId: 1, threadId: 4, previousDueAt } });
      await undoChange(ports);
      expect(announced()).toBe(false);
      expect(screen.restored.at(-1)).toEqual({ accountId: 1, threadId: 4, previousDueAt });
      expect(undoOffer.latest()).toBeNull();
      expect(screen.selection).toEqual(selectOnly("1:4", view));
    }
  });

  test("keeps it for another attempt when it is refused", async () => {
    undoOffer.offer(reminded);
    const refusing: UndoPorts = {
      ...ports,
      restoreReminder: () => Promise.reject(new DesktopRequestError("The mailbox is unavailable.")),
    };
    await undoChange(refusing);
    expect(screen.problem).toBe("The mailbox is unavailable.");
    expect(undoOffer.latest()).toMatchObject(reminded);
    expect(screen.selection).toBe(elsewhere);
  });

  for (const refused of [false, true]) {
    test(`keeps a newer change when an older undo ${refused ? "is refused" : "finishes"}`, async () => {
      undoOffer.offer(reminded);
      const answer = Promise.withResolvers<void>();
      const undoing = undoChange({ ...ports, restoreReminder: () => answer.promise });
      undoOffer.offer(trashed);
      if (refused) {
        answer.reject(new DesktopRequestError("The mailbox is unavailable."));
      } else {
        answer.resolve();
      }
      await undoing;
      expect(undoOffer.latest()).toMatchObject(trashed);
      expect(screen.selection).toBe(elsewhere);
    });
  }
});
