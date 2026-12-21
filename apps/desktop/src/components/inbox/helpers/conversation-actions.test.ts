import { beforeEach, describe, expect, test } from "bun:test";
import { type ListEntry, type OrganizedThreads, threadKey } from "../../../lib/conversations";
import { DesktopRequestError, DesktopTransportError } from "../../../lib/error";
import { extendTo } from "../../../lib/list-selection";
import type { RecordedChange } from "../../../lib/organize-undo";
import type { ReminderUndo } from "../../../lib/reminders";
import type {
  Mailbox_Serialize,
  OrganizeRequest,
  OrganizeThreadOutcome,
} from "../../../lib/tauri/generated/bindings";
import {
  type ActionFacts,
  describeConversationActions,
  describeRowMenu,
  describeSelectionPanel,
  type InboxPorts,
  type InboxSnapshot,
  runConversationAction,
} from "./conversation-actions";
import { type InboxSelection, selectOnly } from "./landing";

const view = "/false";
const reversal: OrganizeRequest = {
  accountId: 1,
  messageId: 10,
  change: { kind: "undo", operationId: "5" },
};
const archive = { kind: "move", folder: "archive" } as const;

function entryOf(threadId: number): ListEntry {
  return {
    key: threadKey(1, threadId),
    accountId: 1,
    messageCount: 1,
    unreadCount: 0,
    message: {
      id: threadId * 10,
      threadId,
      sender: { name: "Ada", address: "ada@example.com" },
      subject: `Subject ${threadId}`,
      snippet: "",
      bodyComplete: true,
      receivedAt: "0",
      unread: false,
      starred: false,
      mailboxIds: [1],
    },
  };
}

const [a, b, c] = [entryOf(1), entryOf(2), entryOf(3)];
const order = [a.key, b.key, c.key];

/** An Inbox listing a, b and c with the cursor on b. Engine replies are set by each test. */
function inboxOn(start: InboxSelection) {
  const screen = {
    selection: start,
    problem: "an earlier problem",
    recorded: [] as RecordedChange[],
    keptUnread: [] as string[],
    released: [] as (string | undefined)[],
    leftReminders: false,
    /** Every request the engine received, in order. */
    sent: [] as unknown[],
  };
  const ports: InboxPorts = {
    undoRunning: () => false,
    organizeThread: async (request) => {
      screen.sent.push(request);
      return { kind: "recorded", undo: [reversal] };
    },
    organizeThreads: async (request) => {
      screen.sent.push(request);
      return { undo: [reversal], failed: [], interrupted: null };
    },
    setReminder: async (thread, at) => {
      screen.sent.push({ ...thread, at });
      return { previousDueAt: "5000" };
    },
    clearReminder: async (thread) => {
      screen.sent.push(thread);
      return { previousDueAt: "5000" };
    },
    report: (problem) => {
      screen.problem = problem;
    },
    record: (change) => screen.recorded.push(change),
    keepUnread: (key) => screen.keptUnread.push(key),
    releaseOpened: (key) => screen.released.push(key),
    select: (update) => {
      screen.selection = update(screen.selection);
    },
    leaveReminders: () => {
      screen.leftReminders = true;
    },
  };
  const snapshot: InboxSnapshot = {
    order,
    cursor: start.key,
    selection: start,
    inReminders: false,
    unreadOnly: false,
    moveSource: "inbox",
  };
  return { screen, ports, snapshot };
}

const onB = selectOnly(b.key, view);
const range: InboxSelection = {
  ...onB,
  list: extendTo(selectOnly(a.key, view).list, order, a.key, b.key),
};
let inbox = inboxOn(onB);
beforeEach(() => {
  inbox = inboxOn(onB);
});

describe("organizing one conversation", () => {
  const archiveB = {
    kind: "organize",
    entries: [b],
    change: archive,
    summary: "Archived",
  } as const;

  test("offers Undo, clears the last problem and selects the next row", async () => {
    expect(await runConversationAction(inbox.ports, inbox.snapshot, archiveB)).toBe(true);
    expect(inbox.screen).toMatchObject({
      selection: selectOnly(c.key, view),
      problem: "",
      sent: [{ accountId: 1, threadId: 2, change: archive }],
      recorded: [{ summary: "Archived", icon: "archive", undo: [reversal], threadKey: b.key }],
      released: [b.key],
    });
  });

  test("keeps a conversation selected while it was saving", async () => {
    const saving = Promise.withResolvers<OrganizeThreadOutcome>();
    const running = runConversationAction(
      { ...inbox.ports, organizeThread: () => saving.promise },
      inbox.snapshot,
      archiveB,
    );
    const newer = selectOnly(a.key, view);
    inbox.screen.selection = newer;
    saving.resolve({ kind: "recorded", undo: [reversal] });
    expect(await running).toBe(true);
    expect(inbox.screen.selection).toBe(newer);
    expect(inbox.screen.recorded).toHaveLength(1);
  });

  test("reports a failure and changes nothing else", async () => {
    const ports: InboxPorts = {
      ...inbox.ports,
      organizeThread: () => Promise.reject(new DesktopRequestError("The account is offline.")),
    };
    expect(await runConversationAction(ports, inbox.snapshot, archiveB)).toBe(false);
    expect(inbox.screen).toMatchObject({
      selection: onB,
      problem: "The account is offline.",
      recorded: [],
      released: [],
    });
  });

  test("offers no Undo when nothing changed, and ends a selection of one", async () => {
    const picked: InboxSelection = { ...onB, list: { anchor: b.key, picked: new Set([b.key]) } };
    const { screen, ports, snapshot } = inboxOn(picked);
    const unchanged: InboxPorts = {
      ...ports,
      organizeThread: async () => ({ kind: "unchanged" }),
    };
    expect(await runConversationAction(unchanged, snapshot, archiveB)).toBe(true);
    expect(screen.recorded).toEqual([]);
    expect(screen.selection).toEqual(onB);
  });

  test("leaves the selection alone for a row the reader does not show", async () => {
    await runConversationAction(inbox.ports, inbox.snapshot, { ...archiveB, entries: [a] });
    expect(inbox.screen).toMatchObject({ selection: onB, released: [] });
    expect(inbox.screen.recorded[0]?.threadKey).toBe(a.key);
  });

  test("stays in a list that does not lose the conversation", async () => {
    await runConversationAction(
      inbox.ports,
      { ...inbox.snapshot, moveSource: undefined },
      archiveB,
    );
    expect(inbox.screen.selection).toBe(onB);
  });

  test("stays after a move to the folder it is in, and moves on after one to a mailbox", async () => {
    const organize = { kind: "organize", entries: [b], summary: "" } as const;
    await runConversationAction(inbox.ports, inbox.snapshot, {
      ...organize,
      change: { kind: "move", folder: "inbox" },
    });
    expect(inbox.screen.selection).toBe(onB);
    await runConversationAction(inbox.ports, inbox.snapshot, {
      ...organize,
      change: { kind: "moveToMailbox", mailboxId: 7 },
    });
    expect(inbox.screen.selection).toEqual(selectOnly(c.key, view));
  });

  test("keeps a conversation unread, and reading it leaves the unread filter", async () => {
    const organize = { kind: "organize", entries: [b], summary: "" } as const;
    const unreadOnly = { ...inbox.snapshot, unreadOnly: true };
    await runConversationAction(inbox.ports, unreadOnly, {
      ...organize,
      change: { kind: "setUnread", unread: true },
    });
    expect(inbox.screen.keptUnread).toEqual([b.key]);
    expect(inbox.screen.selection).toBe(onB);
    await runConversationAction(inbox.ports, unreadOnly, {
      ...organize,
      change: { kind: "setUnread", unread: false },
    });
    expect(inbox.screen.selection.key).toBe(c.key);
  });

  test("leaves Reminders when its last conversation goes", async () => {
    const last = { ...inbox.snapshot, inReminders: true, order: [b.key] };
    await runConversationAction(inbox.ports, last, archiveB);
    expect(inbox.screen.leftReminders).toBe(true);
    expect(inbox.screen.selection).toBe(onB);
  });
});

describe("organizing a selection", () => {
  const archiveAB = {
    kind: "organize",
    entries: [a, b],
    change: archive,
    summary: "Archived",
  } as const;

  async function runWith(outcome: OrganizedThreads) {
    const { screen, ports, snapshot } = inboxOn(range);
    const organizeThreads = async () => outcome;
    const done = await runConversationAction({ ...ports, organizeThreads }, snapshot, archiveAB);
    return { screen, done };
  }

  test("offers one Undo for all of it and selects what is left", async () => {
    const { screen, done } = await runWith({ undo: [reversal], failed: [], interrupted: null });
    expect(done).toBe(true);
    expect(screen).toMatchObject({
      selection: selectOnly(c.key, view),
      problem: "",
      recorded: [{ summary: "Archived (2 conversations)", threadKey: b.key }],
      released: [undefined],
    });
  });

  test("asks for every chosen conversation at once", async () => {
    const { screen, ports, snapshot } = inboxOn(range);
    await runConversationAction(ports, snapshot, archiveAB);
    expect(screen.sent).toEqual([
      {
        threads: [
          { accountId: 1, threadId: 1 },
          { accountId: 1, threadId: 2 },
        ],
        change: archive,
      },
    ]);
  });

  test("keeps unread only the conversations that changed", async () => {
    const { screen, ports, snapshot } = inboxOn(range);
    const organizeThreads: InboxPorts["organizeThreads"] = async () => ({
      undo: [reversal],
      failed: [{ accountId: 1, threadId: 2, error: { kind: "sourceUnavailable" } }],
      interrupted: null,
    });
    await runConversationAction({ ...ports, organizeThreads }, snapshot, {
      ...archiveAB,
      change: { kind: "setUnread", unread: true },
    });
    expect(screen.keptUnread).toEqual([a.key]);
  });

  test("leaves Reminders when the selection was all of it", async () => {
    const { screen, ports, snapshot } = inboxOn(range);
    const all = { ...snapshot, inReminders: true, order: [a.key, b.key] };
    await runConversationAction(ports, all, archiveAB);
    expect(screen.leftReminders).toBe(true);
    expect(screen.selection.key).toBeNull();
  });

  test("counts and lands around the conversations that failed", async () => {
    const { screen } = await runWith({
      undo: [reversal],
      failed: [{ accountId: 1, threadId: 2, error: { kind: "sourceUnavailable" } }],
      interrupted: null,
    });
    expect(screen.problem).toStartWith("1 conversations could not be changed. ");
    expect(screen.recorded[0]?.summary).toBe("Archived (1 conversations)");
    expect(screen.selection).toEqual(selectOnly(b.key, view));
  });

  test("says what is unknown and what was not tried when a batch is interrupted", async () => {
    const { screen } = await runWith({
      undo: [],
      failed: [],
      interrupted: {
        error: new DesktopTransportError("The app did not answer."),
        uncertain: [{ accountId: 1, threadId: 1 }],
        unsent: [{ accountId: 1, threadId: 2 }],
      },
    });
    expect(screen.problem).toBe(
      "Of 2 conversations, 1 may not have changed because their request failed and 1 were not changed. The app did not answer.",
    );
    expect(screen.recorded).toEqual([]);
    expect(screen.released).toEqual([]);
    expect(screen.selection).toEqual(onB);
  });

  test("keeps a selection made while it was saving", async () => {
    const { screen, ports, snapshot } = inboxOn(range);
    const saving = Promise.withResolvers<OrganizedThreads>();
    const running = runConversationAction(
      { ...ports, organizeThreads: () => saving.promise },
      snapshot,
      archiveAB,
    );
    const newer = selectOnly(c.key, view);
    screen.selection = newer;
    saving.resolve({ undo: [reversal], failed: [], interrupted: null });
    await running;
    expect(screen.selection).toBe(newer);
  });
});

describe("reminders", () => {
  const remindB = {
    kind: "remind",
    entry: b,
    at: new Date(9000),
    summary: "Reminder set",
  } as const;

  test("setting one offers Undo to the earlier time and selects the next row", async () => {
    expect(await runConversationAction(inbox.ports, inbox.snapshot, remindB)).toBe(true);
    expect(inbox.screen).toMatchObject({
      selection: selectOnly(c.key, view),
      released: [b.key],
      sent: [{ accountId: 1, threadId: 2, at: new Date(9000) }],
      recorded: [
        {
          summary: "Reminder set",
          undo: [],
          reminder: { accountId: 1, threadId: 2, previousDueAt: "5000" },
          threadKey: b.key,
        },
      ],
    });
  });

  test("setting one keeps a conversation selected while it was saving", async () => {
    const saving = Promise.withResolvers<ReminderUndo>();
    const running = runConversationAction(
      { ...inbox.ports, setReminder: () => saving.promise },
      inbox.snapshot,
      remindB,
    );
    const newer = selectOnly(a.key, view);
    inbox.screen.selection = newer;
    saving.resolve({ previousDueAt: null });
    await running;
    expect(inbox.screen.selection).toBe(newer);
  });

  test("setting a new time in Reminders keeps the conversation selected", async () => {
    await runConversationAction(inbox.ports, { ...inbox.snapshot, inReminders: true }, remindB);
    expect(inbox.screen).toMatchObject({ selection: onB, released: [] });
  });

  test("removing one moves on in Reminders, and leaves it when it was the last", async () => {
    const reminders = { ...inbox.snapshot, inReminders: true };
    const clearB = { kind: "clearReminder", entry: b } as const;
    await runConversationAction(inbox.ports, reminders, clearB);
    expect(inbox.screen).toMatchObject({
      sent: [{ accountId: 1, threadId: 2 }],
      selection: selectOnly(c.key, view),
      leftReminders: false,
    });
    await runConversationAction(inbox.ports, { ...reminders, order: [b.key] }, clearB);
    expect(inbox.screen.leftReminders).toBe(true);
  });

  test("removing one in the Inbox leaves the selection alone", async () => {
    await runConversationAction(inbox.ports, inbox.snapshot, { kind: "clearReminder", entry: b });
    expect(inbox.screen.selection).toBe(onB);
    expect(inbox.screen.recorded).toHaveLength(1);
  });
});

/** Account 1 can do everything: it organizes, has stars, and has Inbox, Spam and a red star. */
const inboxBox = mailbox(1, "inbox");
const spamBox = mailbox(2, "spam");
const redStarBox = mailbox(3, null, { kind: "star", color: "red" });

function mailbox(
  id: number,
  role: Mailbox_Serialize["role"],
  kind: Mailbox_Serialize["kind"] = { kind: "system" },
): Mailbox_Serialize {
  return { id, name: `Mailbox ${id}`, role, kind, color: null };
}

function factsOn(targets: readonly ListEntry[], overrides: Partial<ActionFacts> = {}): ActionFacts {
  return {
    targets,
    selecting: false,
    accounts: [{ id: 1, canOrganize: true, supportsStars: true }],
    mailboxes: new Map([[1, [inboxBox, spamBox, redStarBox]]]),
    replying: false,
    undoRunning: false,
    saving: false,
    waitsForSave: false,
    ...overrides,
  };
}

function describedFor(targets: readonly ListEntry[], overrides: Partial<ActionFacts> = {}) {
  return describeConversationActions(factsOn(targets, overrides));
}

function withMessage(
  entry: ListEntry,
  message: Partial<ListEntry["message"]>,
  unreadCount = entry.unreadCount,
): ListEntry {
  return { ...entry, unreadCount, message: { ...entry.message, ...message } };
}

const unreadA = withMessage(a, {}, 2);
const starredA = withMessage(a, { starred: true });
const redStarredB = withMessage(b, { mailboxIds: [1, 3] });
const spamA = withMessage(a, { mailboxIds: [2] });
const spamB = withMessage(b, { mailboxIds: [2] });

describe("describing actions", () => {
  test("hands the keyboard, the panel and a row menu the same change and summary", () => {
    const targets = [a, b];
    const expected = {
      archive: { change: archive, summary: "Archived" },
      trash: { change: { kind: "move", folder: "trash" }, summary: "Moved to trash" },
      spam: { change: { kind: "move", folder: "spam" }, summary: "Reported as spam" },
      toggleRead: { change: { kind: "setUnread", unread: true }, summary: "Marked as unread" },
    } as const;
    const keyboard = describedFor(targets);
    const panel = describeSelectionPanel(factsOn(targets));
    const menu = describeRowMenu(a, () => factsOn(targets));
    for (const name of ["archive", "trash", "spam", "toggleRead"] as const) {
      const run = { kind: "organize", entries: targets, ...expected[name] } as const;
      expect(keyboard[name].action).toEqual(run);
      expect(panel.actions[name].action).toEqual(run);
      expect(menu.choose(name)).toEqual(run);
    }
  });

  test("marks as read until every chosen conversation is read", () => {
    for (const targets of [[unreadA], [unreadA, b]]) {
      expect(describedFor(targets).toggleRead).toMatchObject({
        direction: "markRead",
        title: "Mark as read",
        action: { change: { kind: "setUnread", unread: false }, summary: "Marked as read" },
      });
    }
    for (const targets of [[a], [a, b]]) {
      expect(describedFor(targets).toggleRead).toMatchObject({
        direction: "markUnread",
        title: "Mark as unread",
        action: { change: { kind: "setUnread", unread: true }, summary: "Marked as unread" },
      });
    }
  });

  test("stars until every chosen conversation has a star, plain or colored", () => {
    for (const targets of [[a], [starredA, c]]) {
      expect(describedFor(targets).star).toMatchObject({
        title: "Star",
        action: { change: { kind: "setStarred", starred: true }, summary: "Starred" },
      });
    }
    for (const targets of [[starredA], [redStarredB], [starredA, redStarredB]]) {
      expect(describedFor(targets).star).toMatchObject({
        title: "Unstar",
        action: { change: { kind: "setStarred", starred: false }, summary: "Removed the star" },
      });
    }
  });

  test("reports spam until every chosen conversation is in Spam", () => {
    for (const targets of [[a], [spamA, b]]) {
      expect(describedFor(targets).spam).toMatchObject({
        title: "Report spam",
        action: { change: { kind: "move", folder: "spam" }, summary: "Reported as spam" },
      });
    }
    for (const targets of [[spamA], [spamA, spamB]]) {
      expect(describedFor(targets).spam).toMatchObject({
        title: "Not spam",
        action: { change: { kind: "move", folder: "inbox" }, summary: "Marked as not spam" },
      });
    }
  });
});

describe("availability", () => {
  const account = { id: 1, canOrganize: true, supportsStars: true };
  const second = { ...account, id: 2 };
  const onSecond: ListEntry = { ...c, key: threadKey(2, 3), accountId: 2 };
  const organizing = [
    "archive",
    "trash",
    "markRead",
    "markUnread",
    "toggleRead",
    "star",
    "spam",
    "move",
  ] as const;

  function reasons(described: ReturnType<typeof describedFor>) {
    return Object.fromEntries(
      [...organizing, "remind" as const].map((name) => [name, described[name].unavailable]),
    );
  }
  const all = (reason: string | undefined) =>
    Object.fromEntries(organizing.map((name) => [name, reason]));

  test("offers everything for one Inbox conversation of an able account", () => {
    expect(reasons(describedFor([a]))).toEqual({ ...all(undefined), remind: undefined });
  });

  test("offers everything but a reminder for several", () => {
    expect(reasons(describedFor([a, b]))).toEqual({
      ...all(undefined),
      remind: "Remind me works on one conversation at a time.",
    });
  });

  test("needs a conversation", () => {
    expect(reasons(describedFor([]))).toEqual({
      ...all("No conversation is selected."),
      remind: "No conversation is selected.",
    });
    expect(reasons(describedFor([], { selecting: true }))).toEqual({
      ...all("None of the selected conversations is listed any more."),
      remind: "No conversation is selected.",
    });
  });

  test("waits for a reply to be closed", () => {
    const reason = "Close the message you are writing first.";
    for (const targets of [[a], [a, b], []]) {
      expect(reasons(describedFor(targets, { replying: true }))).toEqual({
        ...all(reason),
        remind: reason,
      });
    }
  });

  test("needs every chosen account to organize, but not to set a reminder", () => {
    const accounts = [{ ...account, canOrganize: false }];
    expect(reasons(describedFor([a], { accounts }))).toEqual({
      ...all("This account does not support organizing messages."),
      remind: undefined,
    });
    const mixed = describedFor([a, onSecond], {
      accounts: [account, { ...second, canOrganize: false }],
    });
    expect(mixed.archive.unavailable).toBe(
      "An account of the selected conversations cannot be organized.",
    );
  });

  test("needs every chosen account to have stars for Star", () => {
    const reason = "Stars are not available for this account yet.";
    const one = describedFor([a], { accounts: [{ ...account, supportsStars: false }] });
    const several = describedFor([a, onSecond], {
      accounts: [account, { ...second, supportsStars: false }],
    });
    for (const described of [one, several]) {
      expect(described.star.unavailable).toBe(reason);
      expect(described.archive.unavailable).toBeUndefined();
    }
  });

  test("needs every chosen account to have a Spam mailbox for Report spam", () => {
    const one = describedFor([a], { mailboxes: new Map([[1, [inboxBox]]]) });
    expect(one.spam.unavailable).toBe("This account has no Spam mailbox.");
    expect(one.archive.unavailable).toBeUndefined();
    const several = describedFor([a, onSecond], { accounts: [account, second] });
    expect(several.spam.unavailable).toBe(
      "An account of the selected conversations has no Spam mailbox.",
    );
  });

  test("reminds only Inbox conversations", () => {
    expect(describedFor([spamA]).remind.unavailable).toBe(
      "Only Inbox conversations can be reminded.",
    );
  });

  test("makes every action wait while an undo runs, on every surface", () => {
    const reason = "Wait for the undo to finish.";
    for (const waitsForSave of [false, true]) {
      for (const targets of [[a], [a, b]]) {
        expect(reasons(describedFor(targets, { undoRunning: true, waitsForSave }))).toEqual({
          ...all(reason),
          remind: reason,
        });
      }
    }
  });

  test("keeps the keyboard available while a change is being saved", () => {
    expect(reasons(describedFor([a], { saving: true }))).toEqual({
      ...all(undefined),
      remind: undefined,
    });
  });

  test("makes the row menu and panel wait while a change is being saved", () => {
    const reason = "A message change is in progress.";
    expect(reasons(describedFor([a], { saving: true, waitsForSave: true }))).toEqual({
      ...all(reason),
      remind: reason,
    });
  });
});

describe("the selection panel", () => {
  test("waits for a change still being saved without a note", () => {
    const panel = describeSelectionPanel(factsOn([a, b], { saving: true }));
    expect(panel.actions.archive.unavailable).toBe("A message change is in progress.");
    expect(panel.actions.spam.unavailable).toBe("A message change is in progress.");
    expect(panel.note).toBeUndefined();
    expect(panel.spamNote).toBeUndefined();
  });

  test("says why nothing, or only Report spam, can be used", () => {
    const undoing = describeSelectionPanel(factsOn([a, b], { undoRunning: true, saving: true }));
    expect(undoing.note).toBe("Wait for the undo to finish.");
    const noSpam = describeSelectionPanel(
      factsOn([a, b], { mailboxes: new Map([[1, [inboxBox]]]) }),
    );
    expect(noSpam.note).toBeUndefined();
    expect(noSpam.spamNote).toBe("An account of the selected conversations has no Spam mailbox.");
  });
});

describe("a row menu", () => {
  test("acts on the selection when opened on a selected row", () => {
    const menu = describeRowMenu(a, () => factsOn([a, b]));
    expect(menu.choose("archive")).toEqual({
      kind: "organize",
      entries: [a, b],
      change: archive,
      summary: "Archived",
    });
  });

  test("acts on that row alone when opened on any other row", () => {
    const menu = describeRowMenu(spamB, () => factsOn([a, c]));
    expect(menu.actions.spam.title).toBe("Not spam");
    expect(menu.choose("spam")).toEqual({
      kind: "organize",
      entries: [spamB],
      change: { kind: "move", folder: "inbox" },
      summary: "Marked as not spam",
    });
  });

  test("waits for a change still being saved", () => {
    const menu = describeRowMenu(a, () => factsOn([a], { saving: true }));
    expect(menu.actions.archive.unavailable).toBe("A message change is in progress.");
    expect(menu.choose("archive")).toBeNull();
  });

  test("checks an item again when it is chosen", () => {
    const changes: Partial<ActionFacts>[] = [
      { undoRunning: true },
      { saving: true },
      { replying: true },
      { accounts: [{ id: 1, canOrganize: false, supportsStars: true }] },
    ];
    for (const change of changes) {
      let facts = factsOn([a]);
      const menu = describeRowMenu(a, () => facts);
      expect(menu.actions.archive.unavailable).toBeUndefined();
      facts = factsOn([a], change);
      expect(menu.choose("archive")).toBeNull();
    }
  });

  test("does what the item said, on the conversations it was opened on", () => {
    let facts = factsOn([unreadA, b]);
    const menu = describeRowMenu(unreadA, () => facts);
    facts = factsOn([c]);
    expect(menu.choose("toggleRead")).toEqual({
      kind: "organize",
      entries: [unreadA, b],
      change: { kind: "setUnread", unread: false },
      summary: "Marked as read",
    });
  });
});

describe("running an action during an undo", () => {
  test("changes nothing and says why", async () => {
    const ports: InboxPorts = { ...inbox.ports, undoRunning: () => true };
    const actions = [
      { kind: "organize", entries: [b], change: archive, summary: "Archived" },
      { kind: "organize", entries: [a, b], change: archive, summary: "Archived" },
      { kind: "remind", entry: b, at: new Date(9000), summary: "Reminder set" },
      { kind: "clearReminder", entry: b },
    ] as const;
    for (const action of actions) {
      expect(await runConversationAction(ports, inbox.snapshot, action)).toBe(false);
    }
    expect(inbox.screen).toMatchObject({
      sent: [],
      recorded: [],
      selection: onB,
      problem: "Wait for the undo to finish.",
    });
  });
});
