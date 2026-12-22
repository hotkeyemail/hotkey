import { beforeEach, describe, expect, mock, test } from "bun:test";
import { type QueryKey, QueryObserver, type QueryObserverOptions } from "@tanstack/react-query";
import { type ListEntry, threadKey } from "../../../lib/conversations";
import { type ListSelection, selectedKeys, unselected } from "../../../lib/list-selection";
import type { RecordedChange } from "../../../lib/organize-undo";
import type { QueuedSend } from "../../../lib/send-handoff";
import { createSuggestionStore } from "../../../lib/shortcuts/suggestions";
import type {
  AttachmentSummary,
  IntentSummary,
  InviteSummary,
  OutgoingMessage,
  SignalSummary,
} from "../../../lib/tauri/generated/bindings";
import { type InboxPorts, runConversationAction } from "./conversation-actions";
import type { SuggestionScreen } from "./conversation-suggestions";
import { selectOnly } from "./landing";

type Handler = (args?: Record<string, unknown>) => unknown;

/** What each Tauri command answers. A command without an answer fails the test that calls it. */
let engine: Record<string, Handler> = {};
let requests: { command: string; args: Record<string, unknown> | undefined }[] = [];
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: Record<string, unknown>) => {
    requests.push({ command, args });
    const answer = engine[command];
    if (!answer) {
      throw new Error(`unexpected command ${command}`);
    }
    return answer(args);
  },
}));
const { commands } = await import("../../../lib/tauri/generated/bindings");
const { readCommand } = await import("../../../lib/tauri/result");
const { describeCommandError } = await import("../../../lib/error");
const { createQueryClient } = await import("../../../lib/query");
const {
  choiceForPalette,
  conversationFactQueries,
  describeConversationSuggestions,
  nothingChosen,
} = await import("./conversation-suggestions");

const now = new Date(2026, 10, 28, 10);

function entryOf(accountId: number, threadId: number, bodyComplete = true): ListEntry {
  return {
    key: threadKey(accountId, threadId),
    accountId,
    messageCount: 1,
    unreadCount: 0,
    message: {
      id: threadId * 10,
      threadId,
      sender: { name: "Ada", address: "ada@example.test" },
      subject: `Subject ${threadId}`,
      snippet: "",
      bodyComplete,
      receivedAt: String(new Date(2026, 10, 20).getTime()),
      unread: false,
      starred: false,
      mailboxIds: [1],
    },
  };
}

const [a, b] = [entryOf(1, 1), entryOf(2, 7)];

/** The conversations an Inbox listing a and b would act on. */
function targetsOf(selection: ListSelection, cursor: ListEntry | undefined): ListEntry[] {
  const listed = cursor === undefined ? [] : [a, b];
  const keys = selectedKeys(
    selection,
    listed.map((entry) => entry.key),
    cursor?.key,
  );
  return listed.filter((entry) => keys.includes(entry.key));
}

function picked(...keys: string[]): ListSelection {
  return { anchor: keys[0] ?? null, picked: new Set(keys) };
}

const signal = (kind: SignalSummary["kind"], value: string, confidence = 40): SignalSummary => ({
  kind,
  value,
  evidence: `about ${value}`,
  confidence,
});

const invite: InviteSummary = {
  attachmentId: "invite-1",
  summary: "Planning",
  location: "",
  startsAt: "1800000000000",
  time: "utc",
  canReply: true,
};

function file(id: string, overrides: Partial<AttachmentSummary> = {}): AttachmentSummary {
  return {
    id,
    fileName: `${id}.pdf`,
    contentType: "application/pdf",
    size: 812,
    inline: false,
    downloaded: false,
    keepOffline: false,
    availableOffline: false,
    ...overrides,
  };
}

const outgoing: OutgoingMessage = {
  id: "5",
  state: "scheduled",
  subject: "Re: Planning",
  recipients: "ada@example.test",
  sendAfter: "0",
  canUndo: true,
  canSendAgain: false,
  canMarkSent: false,
  canDiscard: false,
};

const intent = (summary: IntentSummary | null, pending = false) => ({ intent: summary, pending });

beforeEach(() => {
  requests = [];
  // A conversation that offers every kind of suggestion.
  engine = {
    thread_signals: () => [
      signal("verificationCode", "482913", 90),
      signal("meetingLink", "https://meet.example.test/x", 60),
      signal("date", "2026-12-03"),
    ],
    thread_unsubscribe: () => "mailto",
    thread_invite: () => invite,
    thread_intent: () =>
      intent({ kind: "openLink", value: "https://app.example.test/in", evidence: "Sign in" }, true),
    analyze_thread: () => null,
    message_attachments: () => [file("notes")],
    // What the screen's own actions request.
    open_attachment: () => null,
    download_attachment: () => null,
    set_reminder: () => ({ previousDueAt: "5000" }),
  };
});

/** What a screen would show while its rows are open, and what the suggestions asked of it. */
function screenOn(targets: readonly ListEntry[]) {
  const asked = {
    searches: [] as string[],
    sends: [] as QueuedSend[],
    opened: [] as unknown[],
    downloaded: [] as unknown[],
    reminders: [] as unknown[],
    recorded: [] as RecordedChange[],
    problems: [] as string[],
  };
  const refuse = () => Promise.reject(new Error("not a suggestion"));
  const inbox: InboxPorts = {
    undoRunning: () => false,
    organizeThread: refuse,
    organizeThreads: refuse,
    clearReminder: refuse,
    setReminder: (thread, at) => {
      asked.reminders.push({ ...thread, at });
      const request = { ...thread, dueAt: String(at.getTime()) };
      return readCommand(commands.setReminder(request), describeCommandError);
    },
    report: (problem) => asked.problems.push(problem),
    record: (change) => asked.recorded.push(change),
    keepUnread: () => undefined,
    releaseOpened: () => undefined,
    select: () => undefined,
    leaveReminders: () => undefined,
  };
  const cursor = targets[0]?.key ?? null;
  const screen: SuggestionScreen = {
    targets,
    run: (action) =>
      runConversationAction(
        inbox,
        {
          order: [a.key, b.key],
          cursor,
          selection: selectOnly(cursor, ""),
          inReminders: false,
          unreadOnly: false,
          moveSource: "inbox",
        },
        action,
      ),
    search: (text) => asked.searches.push(text),
    showQueuedSend: (send) => asked.sends.push(send),
    openFile: ({ accountId, attachmentId }) => {
      asked.opened.push({ accountId, attachmentId });
      return readCommand(commands.openAttachment(accountId, attachmentId), describeCommandError);
    },
    downloadFile: ({ accountId, attachmentId }) => {
      asked.downloaded.push({ accountId, attachmentId });
      return readCommand(
        commands.downloadAttachment(accountId, attachmentId),
        describeCommandError,
      );
    },
  };
  return { screen, asked };
}

/** Reads the facts as the Inbox does and returns what the palette would offer. */
async function offer(targets: readonly ListEntry[], { canRemind = true } = {}) {
  const client = createQueryClient();
  const queries = conversationFactQueries(targets);
  async function read<T, K extends QueryKey>(options: QueryObserverOptions<T, Error, T, T, K>) {
    const observer = new QueryObserver(client, options);
    const stop = observer.subscribe(() => undefined);
    await observer.getCurrentQuery().promise;
    stop();
    return observer.getCurrentResult().data;
  }
  const facts = {
    signals: await read(queries.signals),
    unsubscribe: await read(queries.unsubscribe),
    invite: await read(queries.invite),
    intent: await read(queries.intent),
    attachments: await read(queries.attachments),
  };
  await read(queries.analysis);
  const shown = screenOn(targets);
  const latest = { screen: shown.screen, now };
  /** Describes the facts read, as each render does. */
  const describeOffer = () =>
    describeConversationSuggestions({
      targets,
      facts,
      canRemind,
      now: () => latest.now,
      screen: latest.screen,
    });
  const offered = describeOffer();
  function choose(title: string, { suggestions } = offered): Promise<string> {
    const suggestion = suggestions.find((item) => item.title.startsWith(title));
    if (!suggestion) {
      throw new Error(`${title} is not offered`);
    }
    requests = [];
    return suggestion.run();
  }
  return {
    ...offered,
    titles: offered.suggestions.map((item) => item.title),
    choose,
    describeOffer,
    latest,
    ...shown,
  };
}

describe("when suggestions apply", () => {
  test.each([
    ["no conversation is listed", targetsOf(unselected, undefined)],
    ["several are selected", targetsOf(picked(a.key, b.key), a)],
    ["nothing is left of a selection", targetsOf(picked("9:9"), a)],
  ])("none is offered and nothing is read when %s", async (_, targets) => {
    engine.thread_intent = () =>
      intent({ kind: "remindToReply", value: null, evidence: "Can you reply?" }, true);

    const offered = await offer(targets);

    expect(offered).toMatchObject({ suggestions: [], actionBoosts: {}, reading: false });
    expect(requests).toEqual([]);
  });

  test("facts already read for one conversation are not offered for several", async () => {
    const { screen } = screenOn([a, b]);
    const offered = describeConversationSuggestions({
      targets: [a, b],
      facts: {
        signals: [signal("verificationCode", "482913")],
        unsubscribe: "link",
        invite,
        intent: intent({ kind: "forward", value: null, evidence: "" }, true),
        attachments: [file("notes")],
      },
      canRemind: true,
      now: () => now,
      screen,
    });

    expect(offered).toEqual({ suggestions: [], actionBoosts: {}, reading: false });
  });

  test.each([
    ["the cursor", targetsOf(unselected, b)],
    ["a persistent selection", targetsOf(picked(b.key, "9:9"), a)],
  ])("every kind is offered, in order, for one conversation chosen by %s", async (_, targets) => {
    const offered = await offer(targets);

    expect(offered.titles).toEqual([
      "Copy OTP code 482913",
      "Open link to app.example.test",
      "Join meeting",
      "Unsubscribe",
      "Add to calendar",
      "Accept invitation",
      "Tentatively accept invitation",
      "Decline invitation",
      expect.stringMatching(/^Remind me on /),
      "Open notes.pdf",
      "Download notes.pdf",
      "Search mail from Ada",
    ]);
    expect(offered.reading).toBe(true);
    const thread = { request: { accountId: 2, threadId: 7 } };
    expect(requests).toEqual([
      { command: "thread_signals", args: thread },
      { command: "thread_unsubscribe", args: thread },
      { command: "thread_invite", args: thread },
      { command: "thread_intent", args: thread },
      { command: "message_attachments", args: { accountId: 2, messageId: 70 } },
      { command: "analyze_thread", args: thread },
    ]);
  });
});

describe("what the facts change", () => {
  test("no file is listed or message analyzed until its body has downloaded", async () => {
    const offered = await offer([entryOf(1, 1, false)]);

    expect(offered.titles).not.toContain("Open notes.pdf");
    expect(offered.titles).toContain("Copy OTP code 482913");
    expect(requests.map(({ command }) => command)).not.toContain("message_attachments");
    expect(requests.map(({ command }) => command)).not.toContain("analyze_thread");
  });

  test("the model raises the code it read, and no other", async () => {
    engine.thread_signals = () => [
      signal("verificationCode", "111111"),
      signal("verificationCode", "482913"),
    ];
    engine.thread_intent = () => intent({ kind: "copyCode", value: "482913", evidence: "code" });

    const { suggestions, reading } = await offer([a]);

    expect(suggestions.slice(0, 2).map(({ title, boost }) => [title, boost])).toEqual([
      ["Copy OTP code 111111", undefined],
      ["Copy OTP code 482913", 300],
    ]);
    expect(reading).toBe(false);
  });

  test("the model raises a command for the conversation it read", async () => {
    engine.thread_intent = () => intent({ kind: "forward", value: null, evidence: "Forward it" });

    const { actionBoosts } = await offer([a]);

    expect(actionBoosts.forward).toBeGreaterThan(0);
  });
});

describe("a detected date", () => {
  test("is not offered while Remind me is unavailable", async () => {
    const { titles } = await offer([a], { canRemind: false });

    expect(titles.filter((title) => title.startsWith("Remind me"))).toEqual([]);
    expect(titles).toContain("Copy OTP code 482913");
  });

  test("sets a reminder on its conversation, with Undo", async () => {
    const { choose, asked } = await offer([b]);

    expect(await choose("Remind me on")).toBe("");

    expect(asked.reminders).toEqual([{ accountId: 2, threadId: 7, at: new Date(2026, 11, 3, 9) }]);
    expect(asked.recorded).toMatchObject([
      {
        summary: expect.stringMatching(/^Reminder set for /),
        icon: "reminder",
        reminder: { accountId: 2, threadId: 7, previousDueAt: "5000" },
        threadKey: b.key,
      },
    ]);
  });

  test.each([
    ["another conversation is chosen", [b]],
    ["several are selected", [a, b]],
    ["the list is empty", []],
  ])("is refused once %s", async (_, targets) => {
    const { choose, asked, latest, describeOffer } = await offer([a]);
    latest.screen = { ...latest.screen, targets };

    expect(await choose("Remind me on", describeOffer())).toBe(
      "Select the conversation again to set that reminder",
    );
    expect(asked.reminders).toEqual([]);
  });

  test("is refused once its time has passed", async () => {
    const { choose, asked, latest } = await offer([a]);
    latest.now = new Date(2026, 11, 3, 9);

    expect(await choose("Remind me on")).toBe("That time has already passed");
    expect(asked.reminders).toEqual([]);
  });
});

describe("choosing a suggestion", () => {
  test.each([
    [
      "Copy OTP code",
      { command: "copy_sensitive_text", args: { text: "482913" } },
      "Copied the OTP code",
    ],
    [
      "Open link",
      { command: "open_link", args: { url: "https://app.example.test/in" } },
      "Opened the link in your browser",
    ],
    [
      "Join meeting",
      { command: "open_link", args: { url: "https://meet.example.test/x" } },
      "Opened the meeting in your browser",
    ],
    [
      "Add to calendar",
      { command: "open_attachment", args: { accountId: 2, attachmentId: "invite-1" } },
      "",
    ],
  ])("%s makes its request and says what happened", async (title, request, notice) => {
    const { choose } = await offer([b]);
    engine = { [request.command]: () => null };

    expect(await choose(title)).toBe(notice);
    expect(requests).toEqual([request]);
  });

  test("a search starts in the current view", async () => {
    const { choose, asked } = await offer([a]);

    expect(await choose("Search mail from")).toBe("");
    expect(asked.searches).toEqual(["from:ada@example.test"]);
  });

  test("a file opens or downloads from its own account, and only a download is announced", async () => {
    const { choose, asked } = await offer([b]);
    const request = { accountId: 2, attachmentId: "notes" };

    expect(await choose("Open notes")).toBe("");
    expect(await choose("Download notes")).toBe("Downloaded notes.pdf");
    expect(asked).toMatchObject({ opened: [request], downloaded: [request] });
  });

  test("an unsubscribe email shows its send toast beside an earlier one", async () => {
    const { choose, asked } = await offer([b]);
    engine.unsubscribe = () => ({ kind: "mailQueued", outgoing });

    expect(await choose("Unsubscribe")).toBe("");
    expect(requests).toEqual([
      { command: "unsubscribe", args: { request: { accountId: 2, threadId: 7 } } },
    ]);
    expect(asked.sends).toEqual([{ accountId: 2, queued: outgoing, replacesEarlier: false }]);
  });

  test("an unsubscribe request says what the sender answered, with no toast", async () => {
    const { choose, asked } = await offer([a]);
    engine.unsubscribe = () => ({ kind: "rejected" });

    expect(await choose("Unsubscribe")).toBe("The sender did not accept the request.");
    expect(asked.sends).toEqual([]);
  });
});

describe("a suggestion belongs to its conversation", () => {
  // The first two share a thread id, which is only unique within an account.
  const conversations = [entryOf(1, 7), entryOf(2, 7), entryOf(1, 8)];

  test("no two conversations share an identity, whatever they offer", async () => {
    const offers = await Promise.all(conversations.map((entry) => offer([entry])));

    expect(offers[1]?.titles).toEqual(offers[0]?.titles ?? []);
    const ids = offers.flatMap(({ suggestions }) => suggestions.map(({ id }) => id));
    expect(ids).toHaveLength(36);
    expect(new Set(ids).size).toBe(36);
  });

  test("Unsubscribe never acts on the conversation that took its place", async () => {
    const store = createSuggestionStore();
    const [shown, next] = [await offer([a]), await offer([b])];
    engine.unsubscribe = () => ({ kind: "unsubscribed" });
    const unsubscribeId = () => {
      const row = store.snapshot().find(({ title }) => title === "Unsubscribe");
      if (!row) {
        throw new Error("Unsubscribe is not offered");
      }
      return row.id;
    };
    store.register(shown.suggestions);
    const shownId = unsubscribeId();
    requests = [];

    await store.run(shownId);
    expect(requests).toEqual([
      { command: "unsubscribe", args: { request: { accountId: 1, threadId: 1 } } },
    ]);

    store.register(next.suggestions);
    requests = [];
    expect(store.run(shownId)).toBeUndefined();
    expect(requests).toEqual([]);

    await store.run(unsubscribeId());
    expect(requests).toEqual([
      { command: "unsubscribe", args: { request: { accountId: 2, threadId: 7 } } },
    ]);
  });
});

/** An Inbox whose chosen conversations change while the palette opens and closes over it. */
function inboxBehindPalette() {
  const store = createSuggestionStore();
  let choice = nothingChosen;
  /** Renders the Inbox once its facts have loaded, and returns what the palette then holds. */
  async function render(
    palette: "open" | "closed",
    targets: readonly ListEntry[],
    { canRemind = true } = {},
  ) {
    choice = choiceForPalette(choice, { targets, canRemind }, palette === "open");
    const offered = await offer(choice.targets, { canRemind: choice.canRemind });
    offered.latest.screen = { ...offered.latest.screen, targets };
    const { suggestions, actionBoosts, reading } = offered.describeOffer();
    store.register(suggestions, actionBoosts, reading);
    requests = [];
    return { rows: store.snapshot(), boosts: store.actionBoosts(), reading: store.working() };
  }
  function choose(title: string) {
    const row = store.snapshot().find((item) => item.title.startsWith(title));
    return row && store.run(row.id);
  }
  return { render, choose };
}

const nothingOffered = { rows: [], boosts: {}, reading: false };

describe("while the palette is open", () => {
  test("another conversation's Unsubscribe never takes the place of the one shown", async () => {
    const { render, choose } = inboxBehindPalette();
    await render("closed", [a]);
    const shown = await render("open", [a]);
    engine.unsubscribe = () => ({ kind: "unsubscribed" });

    expect(await render("open", [b])).toEqual(shown);
    await choose("Unsubscribe");

    expect(requests).toEqual([
      { command: "unsubscribe", args: { request: { accountId: 1, threadId: 1 } } },
    ]);
  });

  test.each([
    ["another conversation is chosen", [b]],
    ["several are", [a, b]],
    ["none is left", []],
  ])("rows, boosts and reading stay when %s, even as it opens", async (_, targets) => {
    engine.thread_intent = ({ request }: Record<string, unknown> = {}) =>
      Bun.deepEquals(request, { accountId: 1, threadId: 1 })
        ? intent({ kind: "forward", value: null, evidence: "Forward it" }, true)
        : intent(null);
    const { render } = inboxBehindPalette();
    const shown = await render("closed", [a]);
    expect(shown).toMatchObject({ boosts: { forward: expect.any(Number) }, reading: true });

    expect(await render("open", targets)).toEqual(shown);
    expect(await render("open", targets)).toEqual(shown);
  });

  test("the conversation's own rows still arrive as its message downloads", async () => {
    const { render } = inboxBehindPalette();
    const titles = ({ rows }: { rows: readonly { title: string }[] }) =>
      rows.map(({ title }) => title);
    expect(titles(await render("closed", [entryOf(1, 1, false)]))).not.toContain("Open notes.pdf");

    expect(titles(await render("open", [a]))).toContain("Open notes.pdf");
  });

  test.each([
    ["nothing was chosen", []],
    ["several were chosen", [a, b]],
  ])("nothing is offered until it opens again when %s", async (_, targets) => {
    const { render } = inboxBehindPalette();
    await render("closed", targets);
    await render("open", targets);

    expect(await render("open", [a])).toEqual(nothingOffered);

    await render("closed", [a]);
    expect((await render("open", [a])).rows).toHaveLength(12);
  });

  test("an Inbox that appears behind it offers nothing until it opens again", async () => {
    const { render } = inboxBehindPalette();

    expect(await render("open", [a])).toEqual(nothingOffered);
    expect((await render("closed", [a])).rows).toHaveLength(12);
  });

  test("closing it offers the conversation chosen by then", async () => {
    const { render, choose } = inboxBehindPalette();
    await render("closed", [a]);
    await render("open", [b]);
    await render("closed", [b]);
    await render("open", [b]);
    engine.unsubscribe = () => ({ kind: "unsubscribed" });

    await choose("Unsubscribe");

    expect(requests).toEqual([
      { command: "unsubscribe", args: { request: { accountId: 2, threadId: 7 } } },
    ]);
  });

  test("a reminder stays in its place but is refused once the selection has moved", async () => {
    const { render, choose } = inboxBehindPalette();
    await render("closed", [a]);
    await render("open", [b], { canRemind: false });

    expect(await choose("Remind me on")).toBe("Select the conversation again to set that reminder");
    expect(requests).toEqual([]);
  });
});

test("a render that changes nothing keeps the same choice", () => {
  const choice = { targets: [a], canRemind: true };

  expect(choiceForPalette(choice, { targets: [a], canRemind: true }, false)).toBe(choice);
});

test("the open palette hears only of a render that changes what is offered", async () => {
  const store = createSuggestionStore();
  const { describeOffer, latest } = await offer([a]);
  const register = () => {
    const { suggestions, actionBoosts, reading } = describeOffer();
    store.register(suggestions, actionBoosts, reading);
  };
  register();
  const heard: number[] = [];
  store.subscribe(() => heard.push(store.snapshot().length));

  latest.now = new Date(2026, 10, 28, 23, 59);
  register();
  expect(heard).toEqual([]);

  latest.now = new Date(2026, 11, 3, 9);
  register();
  expect(heard).toEqual([11]);
});

const transportFailure = () => {
  throw new Error("ipc: /home/ada/mail.db");
};
const fallback = "The desktop request failed. Retry to reconnect.";

describe("a failed suggestion", () => {
  test.each([
    [
      "Copy OTP code",
      "copy_sensitive_text",
      "operationUnavailable",
      "This mail change is no longer available.",
    ],
    [
      "Open link",
      "open_link",
      "browserUnavailable",
      "The link could not be opened in your browser. Try again.",
    ],
    [
      "Join meeting",
      "open_link",
      "linkNotOpenable",
      "Hotkey only opens web links from messages, so this link was not opened.",
    ],
    [
      "Add to calendar",
      "open_attachment",
      "attachmentNotFound",
      "That attachment no longer exists.",
    ],
    ["Unsubscribe", "unsubscribe", "messageNotFound", "This message is unavailable."],
    ["Accept", "rsvp", "sendUnavailable", "This account cannot send mail."],
    [
      "Open notes",
      "open_attachment",
      "attachmentNotOpenable",
      "This kind of file can run programs, so Hotkey will not open it. Download it to review it yourself.",
    ],
    [
      "Download notes",
      "download_attachment",
      "attachmentUnavailable",
      "Gmail no longer has this message, so the attachment cannot be downloaded.",
    ],
  ])("%s says why, and never shows transport diagnostics", async (title, command, kind, why) => {
    const { choose } = await offer([a]);

    engine = { [command]: () => Promise.reject({ kind }) };
    expect(await choose(title)).toBe(why);

    engine = { [command]: transportFailure };
    expect(await choose(title)).toBe(fallback);
  });

  test("an unsubscribe page that does not open says why", async () => {
    const { choose } = await offer([a]);
    engine.unsubscribe = () => ({ kind: "openLink", url: "https://news.example.test/out" });

    engine.open_link = () => Promise.reject({ kind: "browserUnavailable" });
    expect(await choose("Unsubscribe")).toBe(
      "The link could not be opened in your browser. Try again.",
    );

    engine.open_link = transportFailure;
    expect(await choose("Unsubscribe")).toBe(fallback);
  });

  test("a reminder that cannot be set is reported by its action, with nothing more to say", async () => {
    const { choose, asked } = await offer([a]);

    engine.set_reminder = () => Promise.reject({ kind: "invalidReminder" });
    expect(await choose("Remind me on")).toBe("");
    engine.set_reminder = transportFailure;
    expect(await choose("Remind me on")).toBe("");

    expect(asked.problems.filter(Boolean)).toEqual(["That reminder time is not valid.", fallback]);
    expect(asked.recorded).toEqual([]);
  });
});

describe("answering an invitation", () => {
  test("shows the send toast in place of an earlier one", async () => {
    const { choose, asked } = await offer([b]);
    engine.rsvp = () => outgoing;

    expect(await choose("Decline")).toBe("");
    expect(requests).toEqual([
      { command: "rsvp", args: { request: { accountId: 2, threadId: 7, answer: "decline" } } },
    ]);
    expect(asked.sends).toEqual([{ accountId: 2, queued: outgoing, replacesEarlier: true }]);
  });

  test("ignores a second answer while the first is being sent, even once offered again", async () => {
    const first = await offer([a]);
    const again = await offer([a]);
    const other = await offer([b]);
    const sending = Promise.withResolvers<OutgoingMessage>();
    engine.rsvp = () => sending.promise;

    const accepted = first.choose("Accept");
    expect(await again.choose("Decline")).toBe("");
    expect(requests).toEqual([]);
    const declined = other.choose("Decline");
    expect(requests).toHaveLength(1);

    sending.resolve(outgoing);
    await Promise.all([accepted, declined]);
    expect(first.asked.sends).toHaveLength(1);
    expect(again.asked.sends).toEqual([]);
    expect(other.asked.sends).toHaveLength(1);
  });

  test("can be sent again after a failure", async () => {
    const { choose, asked } = await offer([a]);
    engine.rsvp = () => Promise.reject({ kind: "sendUnavailable" });
    expect(await choose("Accept")).toBe("This account cannot send mail.");
    expect(asked.sends).toEqual([]);

    engine.rsvp = () => outgoing;
    expect(await choose("Accept")).toBe("");
    expect(asked.sends).toHaveLength(1);
  });
});
