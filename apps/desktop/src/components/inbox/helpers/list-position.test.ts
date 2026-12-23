import { describe, expect, test } from "bun:test";
import { threadKey } from "../../../lib/conversations";
import type { ListMove } from "../../../lib/list-step";
import { entryOf } from "./list-entry.fixture";
import {
  type InboxListing,
  type InboxView,
  type PositionStep,
  readPosition,
  startPosition,
  stepPosition,
} from "./list-position";

const allMail: InboxView = { searchText: undefined, unreadOnly: false };
const keyOf = (threadId: number) => threadKey(1, threadId);

const choose = (threadId: number, modifiers = { extend: false, toggle: false }): PositionStep => ({
  kind: "choose",
  key: keyOf(threadId),
  modifiers,
});

/** The Inbox of account 1 at time 1000, with no reminders. */
function listingOf(...threadIds: number[]): InboxListing {
  return {
    view: allMail,
    inboxOf: 1,
    isReminders: false,
    loaded: threadIds.map((id) => entryOf(id)),
    reminders: [],
    alert: undefined,
    usedAlerts: new Set(),
    now: 1000,
  };
}

/** An Inbox list on screen. Every answer is read from the latest listing, as a render does. */
function inboxListing(...threadIds: number[]) {
  const usedAlerts = new Set<string>();
  let listed = { ...listingOf(...threadIds), usedAlerts };
  let position = startPosition(allMail);
  let told: string[] = [];
  function read() {
    const answers = readPosition(position, listed);
    position = answers.position;
    if (answers.alertOutcome) {
      told = [...told, answers.alertOutcome];
    }
    if (position.usedAlert !== undefined) {
      usedAlerts.add(position.usedAlert);
    }
    return answers;
  }
  read();
  return {
    read,
    list(...ids: number[]) {
      listed = { ...listed, loaded: ids.map((id) => entryOf(id)) };
      read();
    },
    /** Changes anything else about the listing. */
    given(change: Partial<InboxListing>) {
      listed = { ...listed, ...change };
      read();
    },
    show(view: Partial<InboxView>, ...ids: number[]) {
      listed = {
        ...listed,
        view: { ...listed.view, ...view },
        loaded: ids.map((id) => entryOf(id)),
      };
    },
    do(step: PositionStep) {
      position = stepPosition(position, listed, step);
    },
    /** What became of each alert that acted, in order. */
    get alerts() {
      read();
      return told;
    },
    /** Opens another list and comes back to this one, which starts a new position. */
    reopen() {
      position = startPosition(allMail);
      read();
    },
    /** The listed threads, in order. */
    get rows() {
      return read().rows.map((entry) => entry.message.threadId);
    },
    /** The open thread, and the threads an action would change. */
    get now() {
      const { open, targets } = read();
      return {
        open: open?.message.threadId,
        targets: targets.map((entry) => entry.message.threadId),
      };
    },
  };
}

describe("the open conversation", () => {
  test("is the first one by default", () => {
    expect(inboxListing(1, 2, 3).now).toEqual({ open: 1, targets: [1] });
    expect(inboxListing().now).toEqual({ open: undefined, targets: [] });
  });

  test("stays open when new mail arrives, whether chosen or open by default", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.list(9, 1, 2, 3);
    expect(inbox.now.open).toBe(1);
    inbox.do(choose(2));
    inbox.list(10, 9, 1, 2, 3);
    expect(inbox.now.open).toBe(2);
  });

  test("gives way to the first one when it leaves the list, which then stays open", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do(choose(2));
    inbox.list(1, 3);
    expect(inbox.now).toEqual({ open: 1, targets: [1] });
    inbox.list(9, 1, 3);
    expect(inbox.now.open).toBe(1);
    inbox.list(2, 9, 1, 3);
    expect(inbox.now.open).toBe(1);
  });

  test("opens a chosen conversation once it is listed again", () => {
    // Undo chooses a conversation before the list has read it back.
    const inbox = inboxListing(1, 3);
    inbox.do(choose(2));
    expect(inbox.now.open).toBe(1);
    inbox.list(1, 2, 3);
    expect(inbox.now.open).toBe(2);
  });

  test("is none in an empty list, and the first one once mail arrives", () => {
    const inbox = inboxListing(1);
    inbox.list();
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
    inbox.list(4, 5);
    expect(inbox.now.open).toBe(4);
  });
});

const move = (to: ListMove, extend = false): PositionStep => ({ kind: "move", move: to, extend });
const extend = { extend: true, toggle: false };
const toggle = { extend: false, toggle: true };

describe("moving and selecting", () => {
  test("moves to the next, previous, first and last row as listed", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    const opened = (["next", "next", "previous", "last", "next", "first"] as const).map((to) => {
      inbox.do(move(to));
      return inbox.now.open;
    });
    expect(opened).toEqual([2, 3, 2, 4, 4, 1]);
  });

  test("moves on from the conversation that is open after the chosen one left", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(4));
    inbox.list(1, 2, 3);
    inbox.do(move("next"));
    expect(inbox.now).toEqual({ open: 2, targets: [2] });
  });

  test("extends to the same rows by keyboard and pointer", () => {
    const byKeyboard = inboxListing(1, 2, 3, 4);
    byKeyboard.do(choose(2));
    byKeyboard.do(move("next", true));
    byKeyboard.do(move("next"));
    const byPointer = inboxListing(1, 2, 3, 4);
    byPointer.do(choose(2));
    byPointer.do(choose(4, extend));
    expect(byKeyboard.now).toEqual({ open: 4, targets: [2, 3, 4] });
    expect(byPointer.now).toEqual(byKeyboard.now);
  });

  test("starts a selection on the same row by keyboard and pointer", () => {
    const byKeyboard = inboxListing(1, 2, 3);
    byKeyboard.do({ kind: "toggleMode" });
    byKeyboard.do(move("next"));
    const byPointer = inboxListing(1, 2, 3);
    byPointer.do(choose(2, toggle));
    expect(byKeyboard.now).toEqual({ open: 2, targets: [1, 2] });
    expect(byPointer.now).toEqual(byKeyboard.now);
  });

  test("selects every listed conversation and leaves later arrivals out", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do({ kind: "selectAll" });
    inbox.list(9, 1, 2, 3);
    expect(inbox.now).toEqual({ open: 1, targets: [1, 2, 3] });
  });

  test("focusing a row opens it, and keeps a selection as it is", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do({ kind: "focus", key: keyOf(3) });
    expect(inbox.now).toEqual({ open: 3, targets: [3] });
    inbox.do(choose(1, toggle));
    inbox.do({ kind: "focus", key: keyOf(2) });
    expect(inbox.now).toEqual({ open: 2, targets: [1, 3] });
  });

  test("opens and changes the one conversation a selection is reduced to", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(3));
    inbox.do(choose(4, toggle));
    inbox.list(1, 2, 3);
    expect(inbox.now).toEqual({ open: 3, targets: [3] });
    expect(inbox.read().selecting).toBe(true);
  });

  test("changes nothing once every selected conversation has left", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do(choose(2));
    inbox.do(choose(3, toggle));
    inbox.list(1);
    expect(inbox.now).toEqual({ open: 1, targets: [] });
    expect(inbox.read().selecting).toBe(true);
  });
});

describe("extending after the listing changed", () => {
  /** Thread 2 was chosen, left the list and came back, while thread 1 stood in for it. */
  function chosenOneReturned() {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(2));
    inbox.list(1, 3, 4);
    inbox.list(1, 2, 3, 4);
    expect(inbox.now).toEqual({ open: 1, targets: [1] });
    return inbox;
  }

  test.each([
    ["by keyboard", [move("next", true), move("next", true)]],
    ["by pointer", [choose(3, extend)]],
    ["in select mode", [{ kind: "toggleMode" }, move("next"), move("next")]],
    ["after selecting all", [{ kind: "selectAll" }, choose(3, extend)]],
  ] satisfies [string, PositionStep[]][])("starts from the open one %s", (_name, steps) => {
    const inbox = chosenOneReturned();
    for (const step of steps) {
      inbox.do(step);
    }
    expect(inbox.now).toEqual({ open: 3, targets: [1, 2, 3] });
  });

  test("toggling adds to the open one", () => {
    const inbox = chosenOneReturned();
    inbox.do(choose(3, toggle));
    expect(inbox.now).toEqual({ open: 3, targets: [1, 3] });
  });

  test("focusing the one that came back opens it", () => {
    const inbox = chosenOneReturned();
    inbox.do({ kind: "focus", key: keyOf(2) });
    expect(inbox.now).toEqual({ open: 2, targets: [2] });
  });

  test("starts from the one a selection was reduced to", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(2));
    inbox.do(choose(3, toggle));
    inbox.list(1, 2, 4);
    inbox.list(1, 2, 3, 4);
    expect(inbox.now).toEqual({ open: 2, targets: [2, 3] });
    inbox.do(move("next", true));
    expect(inbox.now).toEqual({ open: 3, targets: [2, 3] });
  });

  test("starts from the open one once the start of a range has left, even if it returns", () => {
    const inbox = inboxListing(1, 2, 3, 4, 5);
    inbox.do(choose(2));
    inbox.do(choose(4, extend));
    inbox.list(1, 3, 4, 5);
    inbox.list(1, 2, 3, 4, 5);
    inbox.do(move("next", true));
    expect(inbox.now).toEqual({ open: 5, targets: [4, 5] });
  });

  test("starts from the open one when another opens and the start of a range stays", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(2));
    inbox.do(choose(4, extend));
    inbox.list(1, 2, 3);
    expect(inbox.now).toEqual({ open: 1, targets: [2, 3] });
    inbox.do(move("next", true));
    expect(inbox.now).toEqual({ open: 2, targets: [1, 2] });
  });

  test("keeps the start of a range when new mail arrives", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(2));
    inbox.do(choose(4, extend));
    inbox.list(9, 1, 2, 3, 4);
    inbox.do(move("previous", true));
    expect(inbox.now).toEqual({ open: 3, targets: [2, 3] });
  });
});

describe("ending a selection", () => {
  test("Escape keeps the same conversation open", () => {
    const inbox = inboxListing(1, 2, 3, 4);
    inbox.do(choose(2));
    inbox.do(choose(4, extend));
    inbox.do({ kind: "endSelection" });
    expect(inbox.now).toEqual({ open: 4, targets: [4] });
    expect(inbox.read().selecting).toBe(false);
  });

  test("Escape keeps the conversation a selection was reduced to", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do(choose(2));
    inbox.do(choose(3, toggle));
    inbox.list(1, 2);
    inbox.do({ kind: "endSelection" });
    expect(inbox.now).toEqual({ open: 2, targets: [2] });
  });

  test.each([
    ["search", { searchText: "ada" }],
    ["unread filter", { unreadOnly: true }],
  ])("changing the %s ends it in the same step", (_name, view) => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do(choose(2));
    inbox.do(choose(3, toggle));
    inbox.show(view, 1, 2, 3);
    const first = inbox.read();
    expect(first.selecting).toBe(false);
    expect(first.targets.map((entry) => entry.message.threadId)).toEqual([3]);
  });

  test("changing the view keeps a listed conversation open and returns to the chosen one", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do(choose(2));
    inbox.show({ searchText: "ada" }, 3, 2);
    expect(inbox.now.open).toBe(2);
    inbox.show({ searchText: "adam" }, 3);
    expect(inbox.now.open).toBe(3);
    inbox.show({ searchText: undefined }, 1, 2, 3);
    expect(inbox.now.open).toBe(2);
  });
});

let clicks = 0;
/** A click on a notification about a thread. Every click is a request of its own. */
const alertFor = (threadId: number, accountId = 1) => {
  clicks += 1;
  return { accountId, key: threadKey(accountId, threadId), requestId: `click ${clicks}` };
};

describe("nothing open", () => {
  function nothingOpen(...threadIds: number[]) {
    const inbox = inboxListing(...threadIds);
    inbox.given({ alert: alertFor(99) });
    return inbox;
  }

  test("opens and changes nothing, whatever the list and view do", () => {
    const inbox = nothingOpen(1, 2, 3);
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
    inbox.list(9, 1, 2);
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
    inbox.show({ unreadOnly: true }, 1, 2);
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
  });

  test("lets the movement keys enter the list", () => {
    const entered = (["next", "first", "previous", "last"] as const).map((to) => {
      const inbox = nothingOpen(1, 2, 3);
      inbox.do(move(to));
      return inbox.now.open;
    });
    expect(entered).toEqual([1, 1, 3, 3]);
  });

  test("stays while selecting starts and ends", () => {
    const inbox = nothingOpen(1, 2, 3);
    inbox.do({ kind: "toggleMode" });
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
    inbox.do({ kind: "selectAll" });
    expect(inbox.now).toEqual({ open: undefined, targets: [1, 2, 3] });
    inbox.do({ kind: "endSelection" });
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
  });
});

describe("what to prepare next", () => {
  const prepared = (inbox: ReturnType<typeof inboxListing>) =>
    inbox.read().neighbours.map((target) => target.threadId);

  test("is both sides of a chosen conversation, and what lies ahead of a move", () => {
    const inbox = inboxListing(1, 2, 3, 4, 5, 6, 7, 8);
    inbox.do(choose(4));
    expect(prepared(inbox)).toEqual([5, 3, 6, 2]);
    expect(inbox.read().stepping).toBe(false);
    inbox.do(move("next"));
    expect(prepared(inbox)).toEqual([6, 7, 8]);
    expect(inbox.read().stepping).toBe(true);
    inbox.do(move("previous"));
    expect(prepared(inbox)).toEqual([3, 2, 1]);
    inbox.do(move("last"));
    expect(prepared(inbox)).toEqual([7, 6, 5, 4]);
    expect(inbox.read().stepping).toBe(false);
    inbox.do(move("first"));
    expect(prepared(inbox)).toEqual([2, 3, 4, 5]);
  });

  test("keeps its identity until its contents change", () => {
    const inbox = inboxListing(1, 2, 3, 4, 5, 6);
    const { neighbours } = inbox.read();
    inbox.list(1, 2, 3, 4, 5, 6, 7);
    expect(inbox.read().neighbours).toBe(neighbours);
    inbox.list(1, 3, 4, 5);
    expect(inbox.read().neighbours).not.toBe(neighbours);
    expect(prepared(inbox)).toEqual([3, 4]);
  });

  test("asks for older mail within ten rows of the end, unless nothing is open", () => {
    const inbox = inboxListing(...Array.from({ length: 30 }, (_, index) => index + 1));
    inbox.do(choose(20));
    expect(inbox.read().needsOlder).toBe(false);
    inbox.do(move("next"));
    expect(inbox.read().needsOlder).toBe(true);
    inbox.given({ alert: alertFor(99) });
    expect(inbox.read().needsOlder).toBe(false);
  });
});

const reminder = (threadId: number, dueAt: number, accountId = 1) => ({
  entry: entryOf(threadId, accountId),
  dueAt,
});

describe("due reminders", () => {
  test("come first once their time has come", () => {
    const inbox = inboxListing(1, 2);
    inbox.given({ reminders: [reminder(8, 900), reminder(9, 1500)] });
    expect(inbox.rows).toEqual([8, 1, 2]);
    inbox.given({ now: 1500 });
    expect(inbox.rows).toEqual([8, 9, 1, 2]);
    expect(inbox.read().due.map((entry) => entry.message.threadId)).toEqual([8, 9]);
  });

  test("are listed once when the loaded list has them too", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.given({ reminders: [reminder(2, 900)] });
    expect(inbox.rows).toEqual([2, 1, 3]);
  });

  test("are those of the viewed account, of every account when merged, and none elsewhere", () => {
    const inbox = inboxListing(1);
    inbox.given({ reminders: [reminder(8, 800, 2), reminder(9, 900, 1)] });
    expect(inbox.rows).toEqual([9, 1]);
    inbox.given({ inboxOf: "everyAccount" });
    expect(inbox.rows).toEqual([8, 9, 1]);
    inbox.given({ inboxOf: undefined });
    expect(inbox.rows).toEqual([1]);
  });

  test("keep the open conversation open as they arrive", () => {
    const inbox = inboxListing(1, 2);
    inbox.do(choose(2));
    inbox.given({ reminders: [reminder(8, 900)] });
    expect(inbox.now.open).toBe(2);
  });

  test("give the same rows while nothing has changed", () => {
    const inbox = inboxListing(1, 2);
    inbox.given({ reminders: [reminder(8, 900)] });
    const { rows } = inbox.read();
    inbox.given({ now: 1001 });
    expect(inbox.read().rows).toBe(rows);
    inbox.do(choose(1));
    expect(inbox.read().rows).toBe(rows);
  });
});

describe("an opened reminder", () => {
  /** Thread 8 was due and has been opened, which takes its reminder away. */
  function openedReminder() {
    const inbox = inboxListing(1, 2);
    inbox.given({ reminders: [reminder(8, 900), reminder(9, 900)] });
    inbox.do(choose(8));
    inbox.given({ reminders: [reminder(9, 900)] });
    return inbox;
  }

  test("stays listed after the due ones while it is open", () => {
    const inbox = openedReminder();
    expect(inbox.rows).toEqual([9, 8, 1, 2]);
    expect(inbox.now).toEqual({ open: 8, targets: [8] });
    inbox.list(3, 1, 2);
    expect(inbox.rows).toEqual([9, 8, 3, 1, 2]);
    expect(inbox.now.open).toBe(8);
  });

  test("goes once the person moves on", () => {
    const inbox = openedReminder();
    inbox.do(move("next"));
    expect(inbox.now.open).toBe(1);
    expect(inbox.rows).toEqual([9, 1, 2]);
  });

  test("is listed only in its own place once the list has it", () => {
    const inbox = openedReminder();
    inbox.list(1, 8, 2);
    expect(inbox.rows).toEqual([9, 1, 8, 2]);
    inbox.do(choose(2));
    expect(inbox.rows).toEqual([9, 1, 8, 2]);
  });

  test.each([
    ["search", { searchText: "ada" }],
    ["unread filter", { unreadOnly: true }],
  ])("is left out by the %s, as due ones are", (_name, view) => {
    const inbox = openedReminder();
    inbox.show(view, 1);
    expect(inbox.rows).toEqual([1]);
    expect(inbox.read().due).toEqual([]);
    expect(inbox.now.open).toBe(1);
  });
});

describe("an alert", () => {
  test("waits for the list to load, then opens its conversation", () => {
    const inbox = inboxListing();
    inbox.given({ loaded: undefined, alert: alertFor(2) });
    expect(inbox.now.open).toBeUndefined();
    expect(inbox.alerts).toEqual([]);
    inbox.list(1, 2, 3);
    expect(inbox.now).toEqual({ open: 2, targets: [2] });
    expect(inbox.alerts).toEqual(["opened"]);
  });

  test("opens its conversation in the first answer that can, so no other shows before it", () => {
    const listing = { ...listingOf(1, 2, 3), alert: alertFor(3) };
    const first = readPosition(startPosition(allMail), listing);
    expect(first.open?.key).toBe(keyOf(3));
    expect(first.alertOutcome).toBe("opened");
    // The same render reads again before the position is on screen.
    const again = readPosition(first.position, listing);
    expect(again.position).toBe(first.position);
    expect(again.alertOutcome).toBeUndefined();
  });

  test("opens nothing when its conversation is not listed, even if it arrives later", () => {
    const inbox = inboxListing(1, 2);
    inbox.do(choose(2));
    inbox.given({ alert: alertFor(7) });
    expect(inbox.now).toEqual({ open: undefined, targets: [] });
    expect(inbox.alerts).toEqual(["notListed"]);
    inbox.list(7, 1, 2);
    expect(inbox.now.open).toBeUndefined();
    expect(inbox.alerts).toEqual(["notListed"]);
  });

  test("ends a selection", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.do({ kind: "selectAll" });
    inbox.given({ alert: alertFor(2) });
    expect(inbox.now).toEqual({ open: 2, targets: [2] });
    expect(inbox.read().selecting).toBe(false);
  });

  test("acts once, so a later choice stays, even after another list was opened", () => {
    const inbox = inboxListing(1, 2, 3);
    inbox.given({ alert: alertFor(2) });
    inbox.do(choose(3));
    inbox.list(4, 1, 2, 3);
    expect(inbox.now.open).toBe(3);
    inbox.reopen();
    expect(inbox.now.open).toBe(4);
    expect(inbox.alerts).toEqual(["opened"]);
  });

  test("acts again for a second notification about the same conversation, but not a third time", () => {
    const inbox = inboxListing(1, 2, 3);
    const first = alertFor(2);
    inbox.given({ alert: first });
    inbox.do(choose(3));
    inbox.given({ alert: alertFor(2) });
    expect(inbox.now.open).toBe(2);
    inbox.do(choose(3));
    inbox.given({ alert: first });
    expect(inbox.now.open).toBe(3);
    expect(inbox.alerts).toEqual(["opened", "opened"]);
  });

  test("waits while the list left behind is still on screen", () => {
    const inbox = inboxListing(1, 2);
    inbox.do(choose(2));
    inbox.given({ inboxOf: 7, alert: alertFor(3) });
    inbox.given({ inboxOf: "everyAccount" });
    inbox.given({ inboxOf: undefined });
    inbox.given({ inboxOf: 1, view: { searchText: "ada", unreadOnly: false } });
    inbox.given({ view: { searchText: undefined, unreadOnly: true } });
    expect(inbox.now.open).toBe(2);
    expect(inbox.alerts).toEqual([]);
    inbox.show(allMail, 1, 2, 3);
    expect(inbox.now.open).toBe(3);
    expect(inbox.alerts).toEqual(["opened"]);
  });

  test("opens a conversation listed as a due reminder", () => {
    const inbox = inboxListing(1, 2);
    inbox.given({ reminders: [reminder(8, 900), reminder(9, 900)], alert: alertFor(9) });
    expect(inbox.now.open).toBe(9);
  });
});
