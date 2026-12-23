import { beforeEach, describe, expect, test } from "bun:test";
import type { appToasts } from "../toasts";
import {
  createUndoOffer,
  organizeIcon,
  type RecordedChange,
  type RunningUndo,
  type UndoOffer,
} from "./index";

type Notification = Parameters<typeof appToasts.add>[0];

const archived: RecordedChange = {
  summary: "Archived",
  icon: "archive",
  undo: [
    { accountId: 1, messageId: 6, change: { kind: "undo", operationId: "op-6" } },
    { accountId: 1, messageId: 7, change: { kind: "undo", operationId: "op-7" } },
  ],
  threadKey: "1:4",
};

const trashed: RecordedChange = { ...archived, summary: "Moved to trash", icon: "trash" };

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

let clock: ReturnType<typeof fakeClock>;
let notifications: ReturnType<typeof fakeNotifications>;
let undoOffer: UndoOffer;

beforeEach(() => {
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
