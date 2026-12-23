import { beforeEach, describe, expect, test } from "bun:test";
import { DesktopRequestError } from "../error";
import type { OrganizeRequest, RestoreReminderRequest } from "../tauri/generated/bindings";
import type { appToasts } from "../toasts";
import {
  createUndoOffer,
  organizeIcon,
  type RecordedChange,
  type Reversals,
  type RunningUndo,
  type UndoOffer,
} from "./index";

type Notification = Parameters<typeof appToasts.add>[0];

function reversal(messageId: number): OrganizeRequest {
  return { accountId: 1, messageId, change: { kind: "undo", operationId: `op-${messageId}` } };
}

const archived: RecordedChange = {
  summary: "Archived",
  icon: "archive",
  undo: [reversal(6), reversal(7), reversal(8)],
  threadKey: "1:4",
};

/** A reminder change, which sends no message reversals. */
function reminded(previousDueAt: string | null): RecordedChange {
  return {
    summary: "Reminder set",
    icon: "reminder",
    undo: [],
    reminder: { accountId: 1, threadId: 4, previousDueAt },
    threadKey: "1:4",
  };
}

const trashed: RecordedChange = {
  summary: "Moved to trash",
  icon: "trash",
  undo: [reversal(9)],
  threadKey: "1:5",
};

/** Time that passes only when a test says so. */
function fakeClock() {
  let now = 0;
  const timers = new Set<{ at: number; run: () => void }>();
  return {
    after(delay: number, run: () => void) {
      const timer = { at: now + delay, run };
      timers.add(timer);
      return () => {
        timers.delete(timer);
      };
    },
    pass(duration: number) {
      now += duration;
      for (const timer of [...timers]) {
        if (timer.at <= now) {
          timers.delete(timer);
          timer.run();
        }
      }
    },
  };
}

/** Like the real stack: closing an open notification, from code or by a person, calls `onClose`. */
function fakeNotifications() {
  const open = new Map<string, Notification>();
  return {
    add(notification: Notification) {
      open.set(notification.id, notification);
      return notification.id;
    },
    close(id: string) {
      const notification = open.get(id);
      open.delete(id);
      notification?.onClose?.();
    },
    titles: () => [...open.values()].map(({ title }) => title),
    newest(): Notification {
      const notification = [...open.values()].at(-1);
      if (notification === undefined) {
        throw new Error("No notification is open.");
      }
      return notification;
    },
  };
}

const UNAVAILABLE = "This mail change is no longer available.";

/** Rust, which reverses what it is asked to unless a test refuses it or holds its answers. */
function fakeRust() {
  const organized: OrganizeRequest[] = [];
  const restored: RestoreReminderRequest[] = [];
  const refusedMessages = new Set<number>();
  let refusesReminders = false;
  let held = Promise.resolve();
  async function answer(refused: () => boolean): Promise<void> {
    await held;
    if (refused()) {
      throw new DesktopRequestError(UNAVAILABLE);
    }
  }
  const reversals: Reversals = {
    organizeMessage: (request) => {
      organized.push(request);
      return answer(() => refusedMessages.has(request.messageId));
    },
    restoreReminder: (request) => {
      restored.push(request);
      return answer(() => refusesReminders);
    },
  };
  return {
    organized,
    restored,
    reversals,
    refuse(...messageIds: number[]) {
      for (const id of messageIds) {
        refusedMessages.add(id);
      }
    },
    refuseReminders() {
      refusesReminders = true;
    },
    acceptAll() {
      refusedMessages.clear();
      refusesReminders = false;
    },
    /** Keeps every answer back until the returned function is called. */
    hold(): () => void {
      const { promise, resolve } = Promise.withResolvers<void>();
      held = promise;
      return resolve;
    },
  };
}

let rust: ReturnType<typeof fakeRust>;
let clock: ReturnType<typeof fakeClock>;
let notifications: ReturnType<typeof fakeNotifications>;
let undoOffer: UndoOffer;

beforeEach(() => {
  rust = fakeRust();
  clock = fakeClock();
  notifications = fakeNotifications();
  undoOffer = createUndoOffer(notifications, clock.after);
});

describe("offering a change", () => {
  test("shows one notification with its summary, icon and Undo button", () => {
    undoOffer.offer(archived);
    expect(undoOffer.latest()).toEqual(archived);
    expect(notifications.titles()).toEqual(["Archived"]);
    expect(notifications.newest()).toMatchObject({
      timeout: 0,
      actionProps: { children: "Undo" },
      data: { icon: "archive" },
    });
  });
});

describe("how long an offer lasts", () => {
  test("ends after 8 seconds, with its notification", () => {
    undoOffer.offer(archived);
    clock.pass(7999);
    expect(undoOffer.latest()).toEqual(archived);
    clock.pass(1);
    expect(undoOffer.latest()).toBeNull();
    expect(notifications.titles()).toEqual([]);
  });

  test("ends when a person dismisses the notification", () => {
    undoOffer.offer(archived);
    notifications.close(notifications.newest().id);
    expect(undoOffer.latest()).toBeNull();
  });

  for (const newer of [trashed, archived]) {
    test(`starts again when ${newer === archived ? "the same" : "a newer"} change replaces it`, () => {
      undoOffer.offer(archived);
      clock.pass(5000);
      undoOffer.offer(newer);
      expect(notifications.titles()).toEqual([newer.summary]);
      clock.pass(7999);
      expect(undoOffer.latest()).toEqual(newer);
      expect(notifications.titles()).toEqual([newer.summary]);
      clock.pass(1);
      expect(undoOffer.latest()).toBeNull();
      expect(notifications.titles()).toEqual([]);
    });
  }

  test("tells the screen when an offer is made, replaced and over", () => {
    const seen: (string | undefined)[] = [];
    const stop = undoOffer.subscribe(() => seen.push(undoOffer.latest()?.summary));
    undoOffer.offer(archived);
    undoOffer.offer(trashed);
    clock.pass(8000);
    stop();
    undoOffer.offer(archived);
    expect(seen).toEqual(["Archived", "Moved to trash", undefined]);
  });
});

describe("an old notification", () => {
  for (const newer of [trashed, archived]) {
    test(`does nothing to ${newer === archived ? "the same change made again" : "a newer offer"}`, () => {
      undoOffer.offer(archived);
      const old = notifications.newest();
      expect(old.data?.canUndo?.()).toBe(true);
      undoOffer.offer(newer);
      expect(old.data?.canUndo?.()).toBe(false);
      old.onClose?.();
      expect(undoOffer.latest()).toEqual(newer);
      expect(notifications.newest().data?.canUndo?.()).toBe(true);
      expect(notifications.titles()).toEqual([newer.summary]);
    });
  }

  test("cannot undo once its offer has ended", () => {
    undoOffer.offer(archived);
    const old = notifications.newest();
    clock.pass(8000);
    expect(old.data?.canUndo?.()).toBe(false);
  });
});

describe("undoing the latest change", () => {
  test("sends every reversal, ends the offer and confirms until a new change is made", async () => {
    undoOffer.offer(archived);
    expect(await undoOffer.undo(rust.reversals)).toEqual({ kind: "undone", threadKey: "1:4" });
    expect(rust.organized).toEqual([reversal(6), reversal(7), reversal(8)]);
    expect(undoOffer.latest()).toBeNull();
    expect(notifications.titles()).toEqual(["Restored"]);
    expect(notifications.newest()).toMatchObject({
      description: "Undone: Archived",
      timeout: 5000,
      data: { icon: "undo" },
    });
    undoOffer.offer(trashed);
    expect(notifications.titles()).toEqual(["Moved to trash"]);
  });

  test("confirms a change that moved nothing in its own words", async () => {
    undoOffer.offer({ ...archived, summary: "Starred", icon: "star" });
    await undoOffer.undo(rust.reversals);
    expect(notifications.titles()).toEqual(["Change undone"]);
  });

  for (const [does, previousDueAt] of [
    ["gives a reminder its earlier time back", "5000"],
    ["removes a reminder that had no earlier time", null],
  ] as const) {
    test(`${does}, without a confirmation`, async () => {
      undoOffer.offer(reminded(previousDueAt));
      expect(await undoOffer.undo(rust.reversals)).toEqual({ kind: "undone", threadKey: "1:4" });
      expect(rust.restored).toEqual([{ accountId: 1, threadId: 4, previousDueAt }]);
      expect(rust.organized).toEqual([]);
      expect(undoOffer.latest()).toBeNull();
      expect(notifications.titles()).toEqual([]);
    });
  }

  test("sends nothing without a change to undo", () => {
    expect(undoOffer.undo(rust.reversals)).toBeUndefined();
    undoOffer.offer(archived);
    clock.pass(8000);
    expect(undoOffer.undo(rust.reversals)).toBeUndefined();
    expect(rust.organized).toEqual([]);
  });
});

describe("a refused Undo", () => {
  test("tries every reversal, then offers only the refused ones for a full 8 seconds", async () => {
    undoOffer.offer(archived);
    clock.pass(5000);
    rust.refuse(7);
    expect(await undoOffer.undo(rust.reversals)).toEqual({
      kind: "refused",
      problem: `1 of 3 changes could not be undone. ${UNAVAILABLE}`,
    });
    expect(rust.organized).toEqual([reversal(6), reversal(7), reversal(8)]);
    expect(notifications.titles()).toEqual(["Archived"]);

    clock.pass(7999);
    rust.acceptAll();
    expect(await undoOffer.undo(rust.reversals)).toEqual({ kind: "undone", threadKey: "1:4" });
    expect(rust.organized.slice(3)).toEqual([reversal(7)]);
    expect(notifications.titles()).toEqual(["Restored"]);
  });

  test("ends 8 seconds after it is offered again", async () => {
    undoOffer.offer(archived);
    rust.refuse(6, 7, 8);
    expect(await undoOffer.undo(rust.reversals)).toEqual({
      kind: "refused",
      problem: `3 of 3 changes could not be undone. ${UNAVAILABLE}`,
    });
    clock.pass(8000);
    expect(undoOffer.latest()).toBeNull();
    expect(notifications.titles()).toEqual([]);
  });

  test("of a reminder can be tried again", async () => {
    undoOffer.offer(reminded("5000"));
    rust.refuseReminders();
    expect(await undoOffer.undo(rust.reversals)).toEqual({ kind: "refused", problem: UNAVAILABLE });
    expect(notifications.titles()).toEqual(["Reminder set"]);
    rust.acceptAll();
    expect(await undoOffer.undo(rust.reversals)).toEqual({ kind: "undone", threadKey: "1:4" });
    const request = { accountId: 1, threadId: 4, previousDueAt: "5000" };
    expect(rust.restored).toEqual([request, request]);
  });

  for (const [over, endOwn] of [
    ["was dismissed", () => notifications.close(notifications.newest().id)],
    ["expired", () => clock.pass(8000)],
  ] as const) {
    test(`is offered again when its own offer ${over} meanwhile`, async () => {
      undoOffer.offer(archived);
      rust.refuse(6);
      const undoing = undoOffer.undo(rust.reversals);
      endOwn();
      expect(notifications.titles()).toEqual([]);
      expect(await undoing).toMatchObject({ kind: "refused" });
      expect(notifications.titles()).toEqual(["Archived"]);
      expect(undoOffer.latest()).toMatchObject({ undo: [reversal(6)] });
    });
  }
});

describe("while an Undo runs", () => {
  test("a second Undo sends nothing, even for a newer offer", async () => {
    undoOffer.offer(archived);
    const release = rust.hold();
    const undoing = undoOffer.undo(rust.reversals);
    expect(undoOffer.undo(rust.reversals)).toBeUndefined();
    undoOffer.offer(trashed);
    expect(undoOffer.undo(rust.reversals)).toBeUndefined();
    release();
    await undoing;
    expect(rust.organized).toEqual(archived.undo);

    await undoOffer.undo(rust.reversals);
    expect(rust.organized.slice(3)).toEqual(trashed.undo);
  });

  test("the screen is told when it starts and when it is over", async () => {
    undoOffer.offer(archived);
    const heard: boolean[] = [];
    undoOffer.subscribe(() => heard.push(undoOffer.isUndoRunning()));
    const undoing = undoOffer.undo(rust.reversals);
    expect(heard).toEqual([true]);
    await undoing;
    expect(heard.at(-1)).toBe(false);
  });

  test("an unexpected failure still ends it", async () => {
    undoOffer.offer(archived);
    notifications.add = () => {
      throw new Error("No notification can be shown.");
    };
    const undoing = undoOffer.undo(rust.reversals);
    expect(undoOffer.isUndoRunning()).toBe(true);
    await expect(undoing).rejects.toThrow("No notification can be shown.");
    expect(undoOffer.isUndoRunning()).toBe(false);
  });
});

describe("a newer change made while an older Undo runs", () => {
  /** Starts undoing `older`, lets `meanwhile` happen before Rust answers, and gives the result. */
  async function undoWhile(older: RecordedChange, meanwhile: () => void) {
    undoOffer.offer(older);
    const release = rust.hold();
    const undoing = undoOffer.undo(rust.reversals);
    meanwhile();
    release();
    return await undoing;
  }

  const reminder = reminded("5000");
  for (const [answer, older, refuse, problem] of [
    ["finishes", archived, () => undefined, undefined],
    [
      "is refused in part",
      archived,
      () => rust.refuse(7),
      `1 of 3 changes could not be undone. ${UNAVAILABLE}`,
    ],
    [
      "is refused in full",
      archived,
      () => rust.refuse(6, 7, 8),
      `3 of 3 changes could not be undone. ${UNAVAILABLE}`,
    ],
    ["of a reminder finishes", reminder, () => undefined, undefined],
    ["of a reminder is refused", reminder, () => rust.refuseReminders(), UNAVAILABLE],
  ] as const) {
    for (const newer of [trashed, older]) {
      const name = newer === older ? "the same change made again" : "the newer offer";

      test(`keeps ${name} and its time when the older Undo ${answer}`, async () => {
        refuse();
        const result = await undoWhile(older, () => undoOffer.offer(newer));
        expect(result).toEqual({ kind: "replaced", problem });
        expect(notifications.titles()).toContain(newer.summary);
        clock.pass(7999);
        expect(undoOffer.latest()).toEqual(newer);
        clock.pass(1);
        expect(undoOffer.latest()).toBeNull();
      });
    }

    for (const [over, endNewer] of [
      ["dismissed", () => notifications.close(notifications.newest().id)],
      ["expired", () => clock.pass(8000)],
    ] as const) {
      test(`offers nothing when the older Undo ${answer} after it was ${over}`, async () => {
        refuse();
        const result = await undoWhile(older, () => {
          undoOffer.offer(trashed);
          endNewer();
        });
        expect(result).toEqual({ kind: "replaced", problem });
        expect(undoOffer.latest()).toBeNull();
        expect(notifications.titles()).not.toContain(older.summary);
      });
    }
  }
});

function start(): RunningUndo {
  const running = undoOffer.startUndo();
  if (running === undefined) {
    throw new Error("No change can be undone.");
  }
  return running;
}

describe("running an Undo", () => {
  test("ends the offer and confirms, until a new change is made", () => {
    undoOffer.offer(archived);
    expect(start().finish()).toBe("latest");
    expect(undoOffer.latest()).toBeNull();
    expect(notifications.titles()).toEqual(["Restored"]);
    expect(notifications.newest()).toMatchObject({
      description: "Undone: Archived",
      timeout: 5000,
      data: { icon: "undo" },
    });
    undoOffer.offer(trashed);
    expect(notifications.titles()).toEqual(["Moved to trash"]);
  });

  test("confirms a change that moved nothing in its own words", () => {
    undoOffer.offer({ ...archived, summary: "Starred", icon: "star" });
    start().finish();
    expect(notifications.titles()).toEqual(["Change undone"]);
  });

  test("ends a reminder's offer without a confirmation", () => {
    const reminder = { accountId: 1, threadId: 4, previousDueAt: null };
    undoOffer.offer({ ...archived, summary: "Reminder set", icon: "reminder", undo: [], reminder });
    start().finish();
    expect(undoOffer.latest()).toBeNull();
    expect(notifications.titles()).toEqual([]);
  });

  test("starts once for an offer, and tells the screen while it runs", () => {
    expect(undoOffer.startUndo()).toBeUndefined();
    undoOffer.offer(archived);
    const heard: boolean[] = [];
    undoOffer.subscribe(() => heard.push(undoOffer.isUndoRunning()));
    const running = start();
    expect(undoOffer.startUndo()).toBeUndefined();
    running.finish();
    expect(heard).toEqual([true, false]);
  });

  test("offers what was refused again, for a full 8 seconds", () => {
    undoOffer.offer(archived);
    clock.pass(5000);
    const refused = { ...archived, undo: archived.undo.slice(0, 1) };
    expect(start().finish(refused)).toBe("latest");
    clock.pass(7999);
    expect(undoOffer.latest()).toEqual(refused);
    expect(notifications.titles()).toEqual(["Archived"]);
    start().finish();
    expect(undoOffer.latest()).toBeNull();
  });

  test("offers what was refused again when its own offer ended meanwhile", () => {
    undoOffer.offer(archived);
    const running = start();
    clock.pass(8000);
    expect(undoOffer.isUndoRunning()).toBe(true);
    expect(running.finish(archived)).toBe("latest");
    expect(undoOffer.latest()).toEqual(archived);
  });

  for (const refused of [undefined, archived]) {
    const ends = refused ? "is refused" : "finishes";

    test(`keeps a newer offer when an older Undo ${ends}`, () => {
      undoOffer.offer(archived);
      const running = start();
      undoOffer.offer(trashed);
      expect(running.finish(refused)).toBe("replaced");
      expect(undoOffer.latest()).toEqual(trashed);
      expect(notifications.titles()).toContain("Moved to trash");
      expect(undoOffer.isUndoRunning()).toBe(false);
    });

    for (const [over, endNewer] of [
      ["dismissed", () => notifications.close(notifications.newest().id)],
      ["expired", () => clock.pass(8000)],
    ] as const) {
      test(`offers nothing when an older Undo ${ends} after a newer offer was ${over}`, () => {
        undoOffer.offer(archived);
        const running = start();
        undoOffer.offer(trashed);
        endNewer();
        expect(running.finish(refused)).toBe("replaced");
        expect(undoOffer.latest()).toBeNull();
      });
    }
  }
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
