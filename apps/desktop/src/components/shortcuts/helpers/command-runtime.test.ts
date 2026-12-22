import { describe, expect, test } from "bun:test";
import {
  type ActionId,
  actionCatalog,
  createSuggestionStore,
  defaults,
  type PaletteSuggestion,
} from "../../../lib/shortcuts";
import {
  type CommandFacts,
  type CommandPorts,
  type CommandRuntime,
  createCommandRuntime,
  type KeyPress,
  type PaletteRow,
} from "./command-runtime";

const inList: CommandFacts = {
  pathname: "/",
  lastFocus: "list",
  dialog: null,
  composing: false,
  accountNames: ["Work", "Home"],
  accountId: 1,
  config: defaults,
  developerTools: { debugBuild: true, unavailable: undefined },
};

const plainKey: KeyPress = {
  stroke: null,
  area: "list",
  inDialog: false,
  editing: false,
  repeat: false,
  modifier: false,
  claimedBy: null,
};

function runtimeAt(facts: Partial<CommandFacts> = {}, ports: Partial<CommandPorts> = {}) {
  let current = { ...inList, ...facts };
  const requested: string[] = [];
  const shown = { notice: "", continuations: [] as readonly string[] };
  const pause = { delayMs: 0, end: () => {}, waiting: false };
  const suggestions = createSuggestionStore();
  const move = (next: Partial<CommandFacts>) => {
    current = { ...current, ...next };
  };
  const working: CommandPorts = {
    openPalette: () => {
      requested.push("open palette");
      move({ dialog: "palette" });
    },
    openShortcutHelp: () => {
      requested.push("open help");
      move({ dialog: "shortcutHelp" });
    },
    closeOverlay: () => {
      requested.push("close overlay");
      move({ dialog: null });
    },
    openSettings: async () => {
      requested.push("open settings");
    },
    leaveSettings: async () => {
      requested.push("leave settings");
    },
    navigateMail: async (id) => {
      requested.push(`navigate ${id}`);
      return null;
    },
    startMessage: () => {
      requested.push("start message");
    },
    checkForUpdates: async () => {
      requested.push("check for updates");
    },
    openDeveloperTools: async () => {
      requested.push("open developer tools");
      return null;
    },
    dismissNotification: () => {
      requested.push("dismiss notification");
    },
    report: (notice) => {
      shown.notice = notice;
    },
    showContinuations: (bindings) => {
      shown.continuations = bindings;
    },
    ...ports,
  };
  const runtime = createCommandRuntime({
    facts: () => current,
    ports: () => working,
    suggestions,
    mac: true,
    schedule: (callback, delayMs) => {
      pause.delayMs = delayMs;
      pause.waiting = true;
      pause.end = () => {
        pause.waiting = false;
        callback();
      };
      return () => {
        pause.waiting = false;
      };
    },
  });
  runtime.placeChanged();
  const refusal = (id: ActionId) => {
    shown.notice = "";
    runtime.run(id);
    return shown.notice || undefined;
  };
  const press = (stroke: string | null, key: Partial<KeyPress> = {}) =>
    runtime.press({ ...plainKey, stroke, ...key });
  return { runtime, move, requested, shown, suggestions, refusal, press, pause };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

test("a screen's command takes its title, key and reason from what the screen registered", () => {
  const { runtime } = runtimeAt();
  runtime.register("toggleRead", { run: () => {}, title: "Mark as unread" });
  runtime.register("archive", { run: () => {}, unavailable: "No message is selected." });

  expect(runtime.describe("toggleRead")).toMatchObject({
    title: "Mark as unread",
    catalogTitle: "Mark read or unread",
    hint: "U",
    offered: true,
    unavailable: undefined,
  });
  expect(runtime.describe("archive")).toMatchObject({
    title: "Mark done",
    hint: "E",
    offered: true,
    unavailable: "No message is selected.",
  });
});

test("a removed registration does not take a newer one with it", () => {
  const { runtime } = runtimeAt();
  const removeOlder = runtime.register("archive", { run: () => {}, unavailable: "Older." });
  const removeNewer = runtime.register("archive", { run: () => {}, unavailable: "Newer." });

  removeOlder();
  expect(runtime.describe("archive").unavailable).toBe("Newer.");
  removeNewer();
  expect(runtime.describe("archive").unavailable).toBe(
    "This command is unavailable in the current view.",
  );
});

test("an open palette hears about a new title or key, and not about a new callback", () => {
  const { runtime } = runtimeAt();
  let redraws = 0;
  const stop = runtime.subscribe(() => {
    redraws += 1;
  });
  const before = runtime.revision();

  runtime.register("star", { run: () => {}, title: "Star" });
  expect(redraws).toBe(1);
  expect(runtime.revision()).not.toBe(before);

  const settled = runtime.revision();
  runtime.register("star", { run: () => {}, title: "Star" })();
  runtime.register("star", { run: () => {}, title: "Star" });
  expect(redraws).toBe(1);
  expect(runtime.revision()).toBe(settled);

  runtime.register("star", { run: () => {}, title: "Unstar" });
  runtime.register("star", { run: () => {}, title: "Unstar", fallbackShortcut: "archive" });
  expect(redraws).toBe(3);

  stop();
  runtime.register("star", { run: () => {}, title: "Star" });
  expect(redraws).toBe(3);
});

const sendDraft: PaletteSuggestion = {
  id: "draft-send:1",
  title: "Send draft",
  evidence: "Hello",
  icon: "send",
  confidence: 80,
  keywords: ["send"],
};
const discardDraft: PaletteSuggestion = {
  ...sendDraft,
  id: "draft-discard:1",
  title: "Discard draft",
  icon: "discard",
  keywords: ["trash"],
};

function commandIds(rows: readonly PaletteRow[]): string[] {
  return rows.flatMap((row) => (row.kind === "command" ? [row.command.id] : []));
}

function registerMail(runtime: CommandRuntime, unavailable?: string) {
  for (const id of ["archive", "reply", "remind", "star", "trash", "forward"] as const) {
    runtime.register(id, { run: () => {}, unavailable });
  }
}

test("an empty search lists the six heaviest commands that can run", () => {
  const { runtime } = runtimeAt();
  registerMail(runtime);
  runtime.register("undo", { run: () => {}, unavailable: "There is no change to undo." });

  expect(commandIds(runtime.paletteRows({ query: "" }))).toEqual([
    "archive",
    "reply",
    "remind",
    "star",
    "trash",
    "forward",
  ]);
});

test("a search explains a command that cannot run and lists it after those that can", () => {
  const { runtime } = runtimeAt();
  runtime.register("reply", { run: () => {}, unavailable: "No message is selected." });
  runtime.register("replyAll", { run: () => {} });
  runtime.register("remind", { run: () => {} });

  const rows = runtime.paletteRows({ query: "re" });
  const reply = rows.findIndex((row) => row.kind === "command" && row.command.id === "reply");
  const remind = rows.findIndex((row) => row.kind === "command" && row.command.id === "remind");
  expect(remind).toBeGreaterThanOrEqual(0);
  expect(reply).toBeGreaterThan(remind);
  expect(rows[reply]).toMatchObject({
    command: { title: "Reply", hint: "R", unavailable: "No message is selected." },
  });
});

test("account commands are offered under the names of the accounts that exist", () => {
  const { runtime } = runtimeAt();
  expect(runtime.describe("showAccount2")).toMatchObject({ title: "Show Home", offered: true });
  expect(runtime.describe("showAccount3")).toMatchObject({
    title: "Show account 3",
    offered: false,
    unavailable: "There is no account 3.",
  });
  expect(commandIds(runtime.paletteRows({ query: "home" }))).toContain("showAccount2");
  expect(commandIds(runtime.paletteRows({ query: "account" }))).not.toContain("showAccount3");
});

test("developer tools are offered in a debug build only", () => {
  const { runtime, move } = runtimeAt();
  expect(commandIds(runtime.paletteRows({ query: "devtools" }))).toEqual(["openDeveloperTools"]);

  move({
    developerTools: {
      debugBuild: false,
      unavailable: "Developer tools require a debug build.",
    },
  });
  expect(commandIds(runtime.paletteRows({ query: "devtools" }))).toEqual([]);
  expect(runtime.describe("openDeveloperTools").unavailable).toBe(
    "Developer tools require a debug build.",
  );
});

test("a draft's own discard row takes the place of Move to trash", () => {
  const { runtime } = runtimeAt({ pathname: "/drafts" });
  registerMail(runtime);
  const search = (suggestions: PaletteSuggestion[]) =>
    runtime.paletteRows({ query: "trash", suggestions });

  expect(commandIds(search([]))).toContain("trash");
  const replaced = search([sendDraft, discardDraft]);
  expect(commandIds(replaced)).not.toContain("trash");
  expect(replaced).toContainEqual({ kind: "suggestion", suggestion: discardDraft });
  expect(runtime.describe("trash", [discardDraft]).offered).toBe(false);
});

test("a boost chosen when the palette opened raises its command", () => {
  const { runtime } = runtimeAt();
  registerMail(runtime);
  const rows = runtime.paletteRows({ query: "", actionBoosts: { forward: 200 } });
  expect(commandIds(rows)[0]).toBe("forward");
});

test("a command that stopped being available after the palette opened is refused with its reason", () => {
  const { runtime, move, requested, refusal } = runtimeAt({ dialog: "palette" });
  let archived = 0;
  const action = {
    run: () => {
      archived += 1;
    },
    unavailable: undefined as string | undefined,
  };
  runtime.register("archive", action);
  expect(commandIds(runtime.paletteRows({ query: "" }))).toContain("archive");

  action.unavailable = "Wait for the undo to finish.";
  expect(refusal("archive")).toBe("Wait for the undo to finish.");
  move({ accountNames: ["Work"] });
  expect(refusal("showAccount2")).toBe("There is no account 2.");
  expect(archived).toBe(0);
  expect(requested).toEqual([]);

  action.unavailable = undefined;
  expect(refusal("archive")).toBeUndefined();
  expect(archived).toBe(1);
});

test("a command no screen registered is refused as unavailable in the current view", () => {
  expect(runtimeAt().refusal("archive")).toBe("This command is unavailable in the current view.");
});

const wrongPlace = "This command is not available in the current context.";

const places: {
  name: string;
  facts: Partial<CommandFacts>;
  runs: ActionId[];
  refused: ActionId[];
  hidden: ActionId[];
  offeredButRefused: ActionId[];
}[] = [
  {
    name: "the list",
    facts: {},
    runs: ["archive", "selectAll", "commands", "compose"],
    refused: ["replyAll", "send", "exitSettings"],
    hidden: ["replyAll", "send", "exitSettings", "commands"],
    offeredButRefused: [],
  },
  {
    name: "the reader",
    facts: { lastFocus: "reader" },
    runs: ["archive", "replyAll", "commands"],
    refused: ["selectAll", "send", "exitSettings"],
    hidden: ["selectAll", "send", "exitSettings"],
    offeredButRefused: [],
  },
  {
    name: "the Inbox",
    facts: { lastFocus: "inbox" },
    runs: ["archive", "search", "commands"],
    refused: ["selectAll", "replyAll", "send"],
    hidden: ["selectAll", "replyAll", "send"],
    offeredButRefused: [],
  },
  {
    name: "a reply",
    facts: { lastFocus: "reader", composing: true },
    runs: ["send", "toggleBold"],
    refused: ["archive", "commands", "compose", "exitSettings"],
    hidden: ["send", "toggleBold", "commands", "exitSettings"],
    offeredButRefused: ["archive", "compose"],
  },
  {
    name: "Drafts",
    facts: { pathname: "/drafts" },
    runs: ["next", "trash", "commands"],
    refused: ["send", "replyAll"],
    hidden: ["send", "replyAll"],
    offeredButRefused: [],
  },
  {
    name: "the Drafts list beside an open message",
    facts: { pathname: "/drafts", composing: true },
    runs: ["next", "trash", "compose", "commands"],
    refused: ["replyAll", "exitSettings"],
    hidden: ["send", "replyAll", "exitSettings"],
    offeredButRefused: [],
  },
  {
    name: "a message open beside Drafts",
    facts: { pathname: "/drafts", lastFocus: "inbox", composing: true },
    runs: ["send", "toggleBold", "commands"],
    refused: ["archive", "compose"],
    hidden: ["send", "toggleBold"],
    offeredButRefused: ["archive", "compose"],
  },
  {
    name: "Settings",
    facts: { pathname: "/settings", lastFocus: "reader" },
    runs: ["exitSettings", "inbox", "commands"],
    refused: ["archive", "next", "send"],
    hidden: ["archive", "next", "send"],
    offeredButRefused: [],
  },
];

describe.each(places)("in $name", ({ facts, runs, refused, hidden, offeredButRefused }) => {
  function everythingRegistered() {
    const place = runtimeAt(facts);
    for (const { id } of actionCatalog) {
      place.runtime.register(id, { run: () => {} });
    }
    return place;
  }

  test("the commands of this place run and the others are refused", () => {
    const { runtime, refusal } = everythingRegistered();
    for (const id of runs) {
      expect(refusal(id), id).toBeUndefined();
    }
    for (const id of refused) {
      expect(refusal(id), id).toBe(wrongPlace);
    }
    for (const id of hidden) {
      expect(runtime.describe(id).offered, id).toBe(false);
    }
    for (const id of offeredButRefused) {
      expect(runtime.describe(id), id).toMatchObject({ offered: true, unavailable: wrongPlace });
    }
  });

  test("the palette, help and execution agree on every command", () => {
    const { runtime, refusal } = runtimeAt(facts);
    registerMail(runtime, "No message is selected.");
    const listed = commandIds(runtime.paletteRows({ query: "" }));
    for (const { id } of actionCatalog) {
      const description = runtime.describe(id);
      const row = runtime
        .paletteRows({ query: description.title })
        .find((item) => item.kind === "command" && item.command.id === id);
      expect(row !== undefined, id).toBe(description.offered);
      if (row?.kind === "command") {
        expect(row.command, id).toEqual(description);
      }
      const reason = refusal(id);
      expect(reason, id).toBe(id === "dismissToast" ? undefined : description.unavailable);
      if (listed.includes(id)) {
        expect(reason, id).toBeUndefined();
      }
    }
    expect(listed.length).toBeLessThanOrEqual(6);
  });
});

test("help calls Dismiss notification unavailable, although it runs", () => {
  const { runtime, requested, refusal } = runtimeAt();
  expect(runtime.describe("dismissToast")).toMatchObject({
    keys: "D",
    offered: false,
    unavailable: "This command is unavailable in the current view.",
  });
  expect(refusal("dismissToast")).toBeUndefined();
  expect(requested).toEqual(["dismiss notification"]);
});

test("help lists a command's own keys, and the palette can borrow those of its fallback", () => {
  const { runtime } = runtimeAt({ config: { ...defaults, preset: "gmail" } });
  runtime.register("toggleRead", {
    run: () => {},
    title: "Mark as read",
    fallbackShortcut: "markRead",
  });
  expect(runtime.describe("toggleRead")).toMatchObject({ keys: "", hint: "Shift + I" });
});

test("every navigation command but the Inbox needs an account", () => {
  const { runtime } = runtimeAt({ accountNames: [], accountId: null });
  expect(runtime.describe("inbox").unavailable).toBeUndefined();
  expect(runtime.describe("goSent").unavailable).toBe("No account is connected.");
  expect(runtime.describe("switchAccount").unavailable).toBe("No account is connected.");
  expect(runtime.describe("showAllAccounts").unavailable).toBe("Only one account is connected.");
});

test("each built-in command asks for its own effect", () => {
  const effects: [ActionId, Partial<CommandFacts>, string[]][] = [
    ["commands", {}, ["open palette"]],
    ["shortcuts", {}, ["open help"]],
    ["compose", {}, ["start message"]],
    ["settings", {}, ["close overlay", "open settings"]],
    ["exitSettings", { pathname: "/settings" }, ["leave settings"]],
    ["goSent", {}, ["close overlay", "navigate goSent"]],
    ["showAccount2", {}, ["close overlay", "navigate showAccount2"]],
    ["checkForUpdates", {}, ["close overlay", "check for updates"]],
    ["openDeveloperTools", {}, ["open developer tools"]],
  ];
  for (const [id, facts, expected] of effects) {
    const { runtime, requested } = runtimeAt(facts);
    runtime.run(id);
    expect(requested, id).toEqual(expected);
  }
});

test("the palette closes for ordinary commands and stays for those that open another page", () => {
  const { runtime, requested } = runtimeAt({ dialog: "palette" });
  runtime.register("moveToFolder", { run: () => requested.push("choose a folder") });
  runtime.register("archive", { run: () => requested.push("archive") });

  runtime.run("moveToFolder");
  expect(requested).toEqual(["choose a folder"]);
  runtime.run("archive");
  expect(requested).toEqual(["choose a folder", "close overlay", "archive"]);
});

test("developer tools starts once at a time and explains a failure in the open palette", async () => {
  const attempts: ((failure: string | null) => void)[] = [];
  const { runtime, requested, shown } = runtimeAt(
    { dialog: "palette" },
    { openDeveloperTools: () => new Promise((resolve) => attempts.push(resolve)) },
  );

  runtime.run("openDeveloperTools");
  runtime.run("openDeveloperTools");
  expect(attempts).toHaveLength(1);
  attempts[0]?.("The developer tools could not open.");
  await settled();
  expect(shown.notice).toBe("The developer tools could not open.");
  expect(requested).toEqual([]);

  runtime.run("openDeveloperTools");
  expect(shown.notice).toBe("");
  expect(attempts).toHaveLength(2);
  attempts[1]?.(null);
  await settled();
  expect(requested).toEqual(["close overlay"]);
});

test("a failed request is explained, and developer tools can then be tried again", async () => {
  const unreachable = "The desktop request failed. Retry to reconnect.";
  const fail = () => Promise.reject(new Error("synthetic"));
  const { runtime, shown } = runtimeAt(
    {},
    {
      openDeveloperTools: fail,
      checkForUpdates: fail,
      openSettings: fail,
      navigateMail: async () => "This account has no such mailbox.",
    },
  );
  const outcomes: [ActionId, string][] = [
    ["openDeveloperTools", unreachable],
    ["openDeveloperTools", unreachable],
    ["checkForUpdates", unreachable],
    ["settings", unreachable],
    ["goSpam", "This account has no such mailbox."],
  ];
  for (const [id, notice] of outcomes) {
    runtime.run(id);
    expect(shown.notice, id).toBe("");
    await settled();
    expect(shown.notice, id).toBe(notice);
  }
});

test("closing the palette for a suggestion keeps an outcome that settles at once", async () => {
  const { runtime, requested, shown, suggestions } = runtimeAt({ dialog: "palette" });
  shown.notice = "An older notice.";
  suggestions.register([{ ...sendDraft, run: async () => "The draft was sent." }]);

  runtime.runSuggestion("draft-send:1");
  expect(requested).toEqual(["close overlay"]);
  expect(shown.notice).toBe("");
  await settled();
  runtime.placeChanged();
  expect(shown.notice).toBe("The draft was sent.");
});

test("a suggestion that fails says so, and one that is gone does nothing", async () => {
  const { runtime, requested, shown, suggestions } = runtimeAt({ dialog: "palette" });
  suggestions.register([{ ...sendDraft, run: () => Promise.reject(new Error("synthetic")) }]);

  runtime.runSuggestion("draft-discard:1");
  expect(requested).toEqual([]);
  runtime.runSuggestion("draft-send:1");
  await settled();
  expect(shown.notice).toBe("That could not be completed.");
});

test("a notice goes away when the screen, dialog, account or configuration changes", () => {
  const changes: Partial<CommandFacts>[] = [
    { pathname: "/drafts" },
    { dialog: "palette" },
    { accountId: 2 },
    { config: { ...defaults } },
  ];
  const { runtime, move, shown, refusal } = runtimeAt();
  for (const change of changes) {
    expect(refusal("archive")).toBe("This command is unavailable in the current view.");
    move({ lastFocus: "reader" });
    runtime.placeChanged();
    expect(shown.notice).not.toBe("");
    move(change);
    runtime.placeChanged();
    expect(shown.notice, JSON.stringify(Object.keys(change))).toBe("");
  }
});

test("a key runs its command and is kept from the browser", () => {
  const { requested, press } = runtimeAt();
  expect(press("c")).toBe(true);
  expect(requested).toEqual(["start message"]);
  expect(press("q")).toBe(false);
  expect(press("d")).toBe(true);
  expect(requested).toEqual(["start message", "dismiss notification"]);
});

test("typing never runs a command, while the commands allowed in fields still do", () => {
  const { requested, press } = runtimeAt();
  expect(press("c", { editing: true })).toBe(false);
  expect(press("g", { editing: true })).toBe(false);
  expect(requested).toEqual([]);
  expect(press("Mod+k", { editing: true })).toBe(true);
  expect(requested).toEqual(["open palette"]);
});

test("a key that belongs to composition, recording, a menu or a control runs nothing", () => {
  const { requested, press } = runtimeAt();
  for (const claimedBy of ["handled", "composition", "recording", "menu", "control"] as const) {
    expect(press("c", { claimedBy }), claimedBy).toBe(false);
  }
  expect(requested).toEqual([]);
});

test("an open dialog holds application keys back", () => {
  const { move, requested, press } = runtimeAt();
  expect(press("c", { inDialog: true })).toBe(false);
  move({ dialog: "shortcutHelp" });
  expect(press("c")).toBe(false);
  expect(requested).toEqual([]);
});

test("Send rechecks the open message even when the Drafts list has focus", () => {
  const { runtime, shown } = runtimeAt({ pathname: "/drafts", composing: true });
  let sends = 0;
  let unavailable: string | undefined;
  runtime.register("send", {
    get unavailable() {
      return unavailable;
    },
    run: () => {
      sends += 1;
    },
  });
  expect(runtime.describe("send").unavailable).toBeUndefined();
  unavailable = "Images are loading.";
  runtime.run("send");
  expect(shown.notice).toBe("Images are loading.");
  expect(sends).toBe(0);
  unavailable = undefined;
  runtime.run("send");
  expect(sends).toBe(1);
});

test("a message being written keeps mail keys, except in the Drafts list beside it", () => {
  const { runtime, move, press } = runtimeAt({ composing: true, lastFocus: "reader" });
  let sent = 0;
  let moved = 0;
  runtime.register("send", {
    run: () => {
      sent += 1;
    },
  });
  runtime.register("next", {
    run: () => {
      moved += 1;
    },
  });
  expect(press("j", { area: "list" })).toBe(false);
  expect(press("Mod+Enter", { area: "reader", editing: true })).toBe(true);
  expect(sent).toBe(1);

  move({ pathname: "/drafts", lastFocus: "list" });
  expect(press("j", { area: "list" })).toBe(true);
  expect(moved).toBe(1);
});

test("Settings keeps mail keys out and lets its own run", () => {
  const { requested, runtime, press } = runtimeAt({ pathname: "/settings" });
  runtime.register("archive", { run: () => requested.push("archive") });
  expect(press("e", { area: null })).toBe(false);
  expect(press("Escape", { area: null, editing: true })).toBe(true);
  expect(requested).toEqual(["leave settings"]);
});

test("a sequence shows its continuations and runs on its last key", () => {
  const { requested, shown, press, pause } = runtimeAt();
  expect(press("g")).toBe(true);
  expect(shown.continuations).toContain("g d");
  expect(pause).toMatchObject({ waiting: true, delayMs: 1000 });
  expect(requested).toEqual([]);

  expect(press(null, { modifier: true })).toBe(false);
  expect(press("g", { repeat: true })).toBe(true);
  expect(shown.continuations).toContain("g d");

  expect(press("d")).toBe(true);
  expect(shown.continuations).toEqual([]);
  expect(pause.waiting).toBe(false);
  expect(requested).toEqual(["close overlay", "navigate goDrafts"]);
});

test("a sequence is cancelled by a pause, Escape, an interruption, another owner or a new place", () => {
  type Started = ReturnType<typeof runtimeAt>;
  const cancellations: [string, (started: Started) => void][] = [
    ["a pause", ({ pause }) => pause.end()],
    ["Escape", ({ press }) => expect(press("Escape")).toBe(true)],
    ["an interruption", ({ runtime }) => runtime.interrupt()],
    ["composition", ({ press }) => press(null, { claimedBy: "composition" })],
    ["a menu", ({ press }) => press("x", { claimedBy: "menu" })],
    ["Enter on a control", ({ press }) => press("Enter", { claimedBy: "control" })],
    ["a key without a stroke", ({ press }) => press(null)],
  ];
  const places: Partial<CommandFacts>[] = [
    { pathname: "/outbox" },
    { dialog: "palette" },
    { accountId: 2 },
    { config: { ...defaults } },
  ];
  for (const facts of places) {
    cancellations.push([
      `a new ${Object.keys(facts)}`,
      ({ runtime, move }) => {
        move(facts);
        runtime.placeChanged();
        move({ dialog: null });
      },
    ]);
  }
  for (const [name, cancel] of cancellations) {
    const started = runtimeAt();
    started.press("g");
    cancel(started);
    expect(started.shown.continuations, name).toEqual([]);
    expect(started.pause.waiting, name).toBe(false);
    started.press("d");
    expect(started.requested, name).toEqual(["dismiss notification"]);
  }
});

test("only movement repeats while a key is held", () => {
  const { runtime, requested, press } = runtimeAt();
  runtime.register("next", { run: () => requested.push("next") });
  runtime.register("archive", { run: () => requested.push("archive") });
  press("j");
  press("j", { repeat: true });
  press("e");
  expect(press("e", { repeat: true })).toBe(true);
  expect(requested).toEqual(["next", "next", "archive"]);
});

test("with single keys off, only modified keys run commands", () => {
  const { requested, press } = runtimeAt({ config: { ...defaults, singleKeys: false } });
  expect(press("c")).toBe(false);
  expect(press("g")).toBe(false);
  expect(press("Mod+k")).toBe(true);
  expect(requested).toEqual(["open palette"]);
});

test("a key whose command cannot run says why", () => {
  const { runtime, shown, press } = runtimeAt();
  runtime.register("archive", { run: () => {}, unavailable: "No message is selected." });
  expect(press("e")).toBe(true);
  expect(shown.notice).toBe("No message is selected.");
});
