import { beforeEach, describe, expect, mock, test } from "bun:test";
import type { Change, Folder, OrganizeRequest } from "../../../lib/tauri/generated/bindings";
import type { ConversationAction, InboxPorts } from "./conversation-actions";
import type { InboxListing, InboxPosition, InboxView, PositionStep } from "./list-position";

/** The mail Rust holds. A thread leaves `listed` when a change takes it out of the list. */
let listed: number[] = [];
let answer: (command: string, args: unknown) => Promise<unknown>;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: unknown) => answer(command, args),
}));

const { MutationObserver } = await import("@tanstack/react-query");
const { isListEmpty, organizeThreadMutation, organizeThreadsMutation, threadKey } = await import(
  "../../../lib/conversations"
);
const { organizeMessageMutation } = await import("../../../lib/mail");
const { createQueryClient } = await import("../../../lib/query");
const { clearReminder, restoreReminder, setReminder } = await import("../../../lib/reminders");
const { createUndoOffer } = await import("../../../lib/undo-offer");
const { entryOf } = await import("./list-entry.fixture");
const { runConversationAction } = await import("./conversation-actions");
const { landAfterAction, landAfterUndo, readPosition, startPosition, stepPosition } = await import(
  "./list-position"
);

type Request = {
  threadId: number;
  messageId: number;
  threads: { accountId: number; threadId: number }[];
};

const reversalOf = (threadId: number): OrganizeRequest => ({
  accountId: 1,
  messageId: entryOf(threadId).message.id,
  change: { kind: "undo", operationId: String(threadId) },
});

/** Rust when every change goes through, and takes its conversations out of the list or not. */
function rust({ leaves = true, refuses = [] as readonly number[] } = {}) {
  const before = listed;
  const takeOut = (threadIds: number[]) => {
    if (leaves) {
      listed = listed.filter((id) => !threadIds.includes(id));
    }
  };
  return async (command: string, args: unknown): Promise<unknown> => {
    const { request } = args as { request: Request };
    switch (command) {
      case "organize_thread":
        takeOut([request.threadId]);
        return { kind: "recorded", undo: [reversalOf(request.threadId)] };
      case "organize_threads": {
        const changed = request.threads
          .map(({ threadId }) => threadId)
          .filter((id) => !refuses.includes(id));
        takeOut(changed);
        return {
          undo: changed.map(reversalOf),
          failed: request.threads
            .filter(({ threadId }) => refuses.includes(threadId))
            .map((thread) => ({ ...thread, error: { kind: "sourceUnavailable" } })),
        };
      }
      case "set_reminder":
      case "clear_reminder":
        takeOut([request.threadId]);
        return { previousDueAt: null };
      case "conversation_page":
        return {
          conversations: listed.map((threadId) => ({
            accountId: 1,
            latest: entryOf(threadId).message,
            messageCount: 1,
            unreadCount: 0,
          })),
          total: listed.length,
          coverage: "complete",
          older: null,
          newer: null,
        };
      case "organize_message":
      case "restore_reminder":
        listed = before;
        return { kind: "undone", previousDueAt: null };
      default:
        throw new Error(`Unexpected command ${command}`);
    }
  };
}

type List = { inReminders?: boolean; unreadOnly?: boolean; moveSource?: Folder | undefined };

/** A list on screen, with the real actions and Undo running on it. Only Rust is faked. */
function screenOf(threadIds: number[], list: List = {}) {
  const { inReminders = false, unreadOnly = false } = list;
  const moveSource = "moveSource" in list ? list.moveSource : "inbox";
  listed = threadIds;
  answer = rust();
  const queryClient = createQueryClient();
  const offer = createUndoOffer({ add: () => "", close: () => undefined }, () => () => undefined);
  const keptUnread: string[] = [];
  let problem = "";
  let given: Partial<InboxListing> = {};
  let view: InboxView = { searchText: undefined, unreadOnly };
  let position: InboxPosition = startPosition(view);
  let address = inReminders ? "/reminders" : "/inbox";

  const listing = (): InboxListing => ({
    view,
    inboxOf: inReminders ? undefined : 1,
    loaded: listed.map((id) => entryOf(id)),
    reminders: [],
    alert: undefined,
    usedAlerts: new Set(),
    now: 1000,
    ...given,
  });
  function read() {
    const answers = readPosition(position, listing());
    position = answers.position;
    return answers;
  }
  function run(action: ConversationAction): Promise<boolean> {
    const began = read();
    const ports: InboxPorts = {
      undoRunning: offer.isUndoRunning,
      organizeThread: (request) =>
        new MutationObserver(queryClient, organizeThreadMutation(queryClient)).mutate(request),
      organizeThreads: (request) =>
        new MutationObserver(queryClient, organizeThreadsMutation(queryClient)).mutate(request),
      setReminder: (thread, at) => setReminder(queryClient, thread.accountId, thread.threadId, at),
      clearReminder: (thread) => clearReminder(queryClient, thread.accountId, thread.threadId),
      report: (text) => {
        problem = text;
      },
      record: offer.offer,
      keepUnread: (key) => keptUnread.push(key),
      land: (outcome) => {
        // The list is read back before a change resolves, so it is shown without its rows.
        read();
        position = landAfterAction(position, began, outcome);
      },
      address: () => address,
      isRemindersEmpty: () => isListEmpty({ kind: "reminders" }, unreadOnly),
      openInbox: () => {
        address = "/inbox";
      },
    };
    const facts = { address, open: began.open?.key, inReminders, unreadOnly, moveSource };
    return runConversationAction(ports, facts, action);
  }
  read();
  return {
    keptUnread,
    read,
    do(step: PositionStep) {
      position = stepPosition(position, listing(), step);
    },
    choose(threadId: number, modifiers = { extend: false, toggle: false }) {
      this.do({ kind: "choose", key: threadKey(1, threadId), modifiers });
    },
    given(change: Partial<InboxListing>) {
      given = { ...given, ...change };
      read();
    },
    search(searchText: string) {
      view = { ...view, searchText };
      address = `/reminders?q=${searchText}`;
      read();
    },
    /** Opens another screen, which takes this list off it. */
    leaveFor(next: string) {
      address = next;
    },
    get address() {
      return address;
    },
    organize(threadIds: readonly number[], change: Change) {
      return run({
        kind: "organize",
        entries: threadIds.map((id) => entryOf(id)),
        change,
        summary: "Done",
      });
    },
    /** Archives what an action would change now. */
    archive() {
      return run({ kind: "organize", entries: read().targets, change: archive, summary: "Done" });
    },
    remind: (threadId: number) =>
      run({ kind: "remind", entry: entryOf(threadId), at: new Date(9000), summary: "Set" }),
    clearReminder: (threadId: number) => run({ kind: "clearReminder", entry: entryOf(threadId) }),
    async undo() {
      const began = read();
      const result = await offer.undo({
        organizeMessage: (request) =>
          new MutationObserver(queryClient, organizeMessageMutation(queryClient)).mutate(request),
        restoreReminder: (request) => restoreReminder(queryClient, request),
      });
      read();
      if (result?.kind === "undone") {
        position = landAfterUndo(position, began, result.threadKey);
      }
      return result?.kind;
    },
    /** A change saved while an Undo runs, which becomes the newest one. */
    replaceOffer: () =>
      offer.offer({ summary: "Newer", icon: "star", undo: [], threadKey: threadKey(1, 4) }),
    get problem() {
      return problem;
    },
    get rows() {
      return read().rows.map((entry) => entry.message.threadId);
    },
    /** The open thread, the threads an action would change, and whether a selection is on. */
    get now() {
      const { open, targets, selecting } = read();
      return {
        open: open?.message.threadId,
        targets: targets.map((entry) => entry.message.threadId),
        selecting,
      };
    },
  };
}

const archive: Change = { kind: "move", folder: "archive" };
const extend = { extend: true, toggle: false };
const toggle = { extend: false, toggle: true };
const only = (threadId: number) => ({ open: threadId, targets: [threadId], selecting: false });

/** Makes Rust wait before it changes anything. */
function slowly(): { finish: () => void } {
  const waiting = Promise.withResolvers<void>();
  const wrapped = answer;
  answer = async (command, args) => {
    await waiting.promise;
    return wrapped(command, args);
  };
  return { finish: waiting.resolve };
}

beforeEach(() => {
  listed = [];
});

describe("after the open conversation leaves the list", () => {
  test("the next one opens, or the previous one at the end", async () => {
    const screen = screenOf([1, 2, 3]);
    screen.choose(2);
    expect(await screen.archive()).toBe(true);
    expect(screen.rows).toEqual([1, 3]);
    expect(screen.now).toEqual(only(3));
    await screen.archive();
    expect(screen.now).toEqual(only(1));
  });

  test("nothing is open once the list is empty, and mail that arrives opens", async () => {
    const screen = screenOf([1]);
    await screen.archive();
    expect(screen.now).toEqual({ open: undefined, targets: [], selecting: false });
    listed = [5, 6];
    expect(screen.now).toEqual(only(5));
  });

  test("reading it moves on where only unread mail is listed", async () => {
    const screen = screenOf([1, 2, 3], { unreadOnly: true });
    screen.choose(2);
    await screen.organize([2], { kind: "setUnread", unread: false });
    expect(screen.now).toEqual(only(3));
  });

  test("a reminder moves on in the Inbox", async () => {
    const screen = screenOf([1, 2, 3]);
    screen.choose(2);
    await screen.remind(2);
    expect(screen.now).toEqual(only(3));
  });

  test("an opened reminder goes with it, and does not come back", async () => {
    const screen = screenOf([1, 2]);
    screen.given({ reminders: [{ entry: entryOf(8), dueAt: 900 }] });
    screen.choose(8);
    screen.given({ reminders: [] });
    expect(screen.rows).toEqual([8, 1, 2]);
    const saving = slowly();
    const archiving = screen.archive();
    screen.choose(8);
    saving.finish();
    await archiving;
    expect(screen.rows).toEqual([1, 2]);
  });
});

describe("after a change that keeps the list as it is", () => {
  const star: Change = { kind: "setStarred", starred: true };

  test("the same conversation stays open", async () => {
    const screen = screenOf([1, 2, 3], { moveSource: undefined });
    answer = rust({ leaves: false });
    screen.choose(2);
    await screen.organize([2], star);
    await screen.archive();
    expect(screen.now).toEqual(only(2));
  });

  test("a selection reduced to one ends with that one open", async () => {
    const screen = screenOf([1, 2, 3]);
    answer = rust({ leaves: false });
    screen.choose(2);
    screen.choose(3, toggle);
    listed = [1, 2];
    expect(screen.now).toEqual({ open: 2, targets: [2], selecting: true });
    await screen.organize([2], star);
    expect(screen.now).toEqual(only(2));
  });

  test("a selection of several ends with the same one open", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    answer = rust({ leaves: false });
    screen.choose(2);
    screen.choose(3, extend);
    await screen.organize([2, 3], star);
    expect(screen.now).toEqual(only(3));
  });

  test("a conversation marked unread stays open and unread, alone or in a batch", async () => {
    const unread: Change = { kind: "setUnread", unread: true };
    const screen = screenOf([1, 2, 3]);
    answer = rust({ leaves: false, refuses: [3] });
    screen.choose(2);
    await screen.organize([2], unread);
    expect(screen.keptUnread).toEqual([threadKey(1, 2)]);
    expect(screen.now).toEqual(only(2));
    screen.choose(3, extend);
    await screen.organize([2, 3], unread);
    expect(screen.keptUnread).toEqual([threadKey(1, 2), threadKey(1, 2)]);
    await screen.organize([2], { kind: "setUnread", unread: false });
    expect(screen.keptUnread).toHaveLength(2);
  });

  test("a change that is refused leaves the position alone", async () => {
    const screen = screenOf([1, 2, 3]);
    screen.choose(1);
    screen.choose(2, extend);
    answer = () => Promise.reject({ kind: "sourceUnavailable" });
    const before = screen.now;
    expect(await screen.archive()).toBe(false);
    expect(screen.problem).not.toBe("");
    expect(screen.now).toEqual(before);
  });
});

describe("after a batch", () => {
  test("the person lands below the conversations that left, or above at the end", async () => {
    const screen = screenOf([1, 2, 3, 4, 5]);
    screen.choose(2);
    screen.choose(3, extend);
    await screen.archive();
    expect(screen.now).toEqual(only(4));
    screen.choose(5, extend);
    await screen.archive();
    expect(screen.now).toEqual(only(1));
  });

  test("those that failed stay listed, and the person lands beside the ones that left", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    answer = rust({ refuses: [2] });
    screen.choose(1);
    screen.choose(2, extend);
    await screen.archive();
    expect(screen.rows).toEqual([2, 3, 4]);
    expect(screen.now).toEqual(only(2));
    expect(screen.problem).toStartWith("1 conversations could not be changed. ");
  });

  test("an opened reminder that failed stays listed", async () => {
    const screen = screenOf([1]);
    screen.given({ reminders: [{ entry: entryOf(8), dueAt: 900 }] });
    screen.choose(8);
    screen.given({ reminders: [] });
    screen.do({ kind: "selectAll" });
    answer = rust({ refuses: [8] });
    await screen.archive();
    expect(screen.rows).toEqual([8]);
    expect(screen.now).toEqual(only(8));
  });
});

describe("acting on a row that is not open", () => {
  test("leaves the open conversation alone", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(2);
    await screen.organize([3], archive);
    expect(screen.rows).toEqual([1, 2, 4]);
    expect(screen.now).toEqual(only(2));
    await screen.remind(1);
    expect(screen.rows).toEqual([2, 4]);
    expect(screen.now).toEqual(only(2));
  });

  test("leaves a selection alone", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(1);
    screen.choose(2, extend);
    await screen.organize([4], archive);
    expect(screen.now).toEqual({ open: 2, targets: [1, 2], selecting: true });
  });
});

describe("a choice made while a change is saving", () => {
  type Screen = ReturnType<typeof screenOf>;
  const changes: [string, (screen: Screen) => Promise<unknown>][] = [
    ["one conversation", (screen) => screen.organize([2], archive)],
    ["a batch", (screen) => screen.organize([1, 2], archive)],
    ["a reminder", (screen) => screen.remind(2)],
  ];

  test.each(changes)("stays after %s", async (_name, change) => {
    const screen = screenOf([1, 2, 3, 4, 5]);
    screen.choose(2);
    const saving = slowly();
    const running = change(screen);
    screen.choose(5);
    saving.finish();
    await running;
    expect(screen.now).toEqual(only(5));
  });

  test.each(changes)("stays after %s when it is the same conversation", async (_name, change) => {
    const screen = screenOf([1, 2, 3, 4, 5]);
    answer = rust({ leaves: false });
    screen.choose(2);
    const saving = slowly();
    const running = change(screen);
    screen.choose(2);
    saving.finish();
    await running;
    expect(screen.now).toEqual(only(2));
  });

  test("stays when it is a selection around the same conversation", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    answer = rust({ leaves: false });
    screen.choose(2);
    const saving = slowly();
    const running = screen.organize([2], archive);
    screen.do({ kind: "toggleMode" });
    saving.finish();
    await running;
    expect(screen.now).toEqual({ open: 2, targets: [2], selecting: true });
  });

  test("stays when it is a search", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    answer = rust({ leaves: false });
    screen.choose(2);
    const saving = slowly();
    const running = screen.organize([2], archive);
    screen.search("ada");
    saving.finish();
    await running;
    expect(screen.now).toEqual(only(2));
  });

  test("is not one that new mail makes", async () => {
    const screen = screenOf([1, 2, 3]);
    screen.choose(2);
    const saving = slowly();
    const running = screen.archive();
    listed = [9, 1, 2, 3];
    screen.read();
    saving.finish();
    await running;
    expect(screen.now).toEqual(only(3));
  });
});

describe("emptying Reminders", () => {
  const reminders = { inReminders: true, moveSource: "inbox" } as const;

  test("returns to the Inbox once its last conversation is gone", async () => {
    const screen = screenOf([1, 2], reminders);
    await screen.clearReminder(1);
    expect(screen.now).toEqual(only(2));
    expect(screen.address).toBe("/reminders");
    await screen.clearReminder(2);
    expect(screen.address).toBe("/inbox");
  });

  test.each([
    ["cleared", (screen: ReturnType<typeof screenOf>) => screen.clearReminder(1)],
    ["archived", (screen: ReturnType<typeof screenOf>) => screen.archive()],
  ])("stays while a reminder that arrived as the last was %s is listed", async (_name, act) => {
    const screen = screenOf([1], reminders);
    const saving = slowly();
    const acting = act(screen);
    listed = [1, 2];
    saving.finish();
    await acting;
    expect(screen.address).toBe("/reminders");
    expect(screen.now).toEqual(only(2));
  });

  test("returns after two changes that emptied it between them", async () => {
    const screen = screenOf([1, 2], reminders);
    const saving = slowly();
    const both = [screen.clearReminder(1), screen.clearReminder(2)];
    saving.finish();
    await Promise.all(both);
    expect(screen.address).toBe("/inbox");
  });

  test("stays, and says why, when it cannot tell whether the list is empty", async () => {
    const screen = screenOf([1], reminders);
    const working = answer;
    answer = (command, args) =>
      command === "conversation_page"
        ? Promise.reject({ kind: "sourceUnavailable" })
        : working(command, args);
    expect(await screen.clearReminder(1)).toBe(true);
    expect(screen.address).toBe("/reminders");
    expect(screen.problem).not.toBe("");
  });

  test("returns after one or several are archived, even if chosen again meanwhile", async () => {
    for (const threadIds of [[1], [1, 2]]) {
      const screen = screenOf(threadIds, reminders);
      screen.do({ kind: "selectAll" });
      const saving = slowly();
      const archiving = screen.archive();
      screen.choose(1);
      saving.finish();
      await archiving;
      expect(screen.address).toBe("/inbox");
    }
  });

  test.each([
    ["a search", "/reminders?q=ada", (screen) => screen.search("ada")],
    ["another screen", "/drafts", (screen) => screen.leaveFor("/drafts")],
  ] satisfies [string, string, (screen: ReturnType<typeof screenOf>) => void][])(
    "does not take away %s opened meanwhile",
    async (_name, address, moveOn) => {
      const screen = screenOf([1], reminders);
      const saving = slowly();
      const archiving = screen.archive();
      moveOn(screen);
      saving.finish();
      await archiving;
      expect(screen.address).toBe(address);
    },
  );

  test("does not follow from a new time, which keeps the conversation there", async () => {
    const screen = screenOf([1], reminders);
    answer = rust({ leaves: false });
    await screen.remind(1);
    expect(screen.now).toEqual(only(1));
    expect(screen.address).toBe("/reminders");
  });
});

describe("a finished Undo", () => {
  test.each([
    ["a change", (screen: ReturnType<typeof screenOf>) => screen.archive()],
    ["a reminder", (screen: ReturnType<typeof screenOf>) => screen.remind(2)],
  ])("opens the conversation of %s again", async (_name, change) => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(2);
    await change(screen);
    screen.choose(4);
    expect(await screen.undo()).toBe("undone");
    expect(screen.rows).toEqual([1, 2, 3, 4]);
    expect(screen.now).toEqual(only(2));
  });

  test("opens the conversation that was open when a batch began", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(1);
    screen.choose(2, extend);
    await screen.archive();
    await screen.undo();
    expect(screen.now).toEqual(only(2));
  });

  test("keeps a choice made while it ran", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(2);
    await screen.archive();
    const saving = slowly();
    const undoing = screen.undo();
    screen.choose(4);
    saving.finish();
    expect(await undoing).toBe("undone");
    expect(screen.now).toEqual(only(4));
  });

  test("opens nothing when it was refused or a newer change was made", async () => {
    const screen = screenOf([1, 2, 3, 4]);
    screen.choose(2);
    await screen.archive();
    const working = answer;
    answer = () => Promise.reject({ kind: "sourceUnavailable" });
    expect(await screen.undo()).toBe("refused");
    expect(screen.now).toEqual(only(3));

    answer = working;
    const saving = slowly();
    const undoing = screen.undo();
    screen.replaceOffer();
    saving.finish();
    expect(await undoing).toBe("replaced");
    expect(screen.now).toEqual(only(3));
  });
});
