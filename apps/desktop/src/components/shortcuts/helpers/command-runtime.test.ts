import { describe, expect, test } from "bun:test";
import {
  type ActionId,
  actionCatalog,
  defaults,
  type PaletteSuggestion,
} from "../../../lib/shortcuts";
import {
  type CommandFacts,
  type CommandRuntime,
  createCommandRuntime,
  type PaletteRow,
} from "./command-runtime";

const inList: CommandFacts = {
  pathname: "/",
  lastFocus: "list",
  composing: false,
  accountNames: ["Work", "Home"],
  accountConnected: true,
  config: defaults,
  developerTools: { debugBuild: true, unavailable: undefined },
};

function runtimeAt(facts: Partial<CommandFacts> = {}) {
  let current = { ...inList, ...facts };
  const runtime = createCommandRuntime({ facts: () => current, mac: true });
  return {
    runtime,
    move: (next: Partial<CommandFacts>) => {
      current = { ...current, ...next };
    },
  };
}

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
  const { runtime, move } = runtimeAt();
  const action = { run: () => {}, unavailable: undefined as string | undefined };
  runtime.register("archive", action);
  expect(commandIds(runtime.paletteRows({ query: "" }))).toContain("archive");
  expect(runtime.admit("archive")).toEqual({ admitted: true, action });

  action.unavailable = "Wait for the undo to finish.";
  expect(runtime.admit("archive")).toEqual({
    admitted: false,
    reason: "Wait for the undo to finish.",
  });

  expect(runtime.admit("showAccount2").admitted).toBe(true);
  move({ accountNames: ["Work"] });
  expect(runtime.admit("showAccount2")).toEqual({
    admitted: false,
    reason: "There is no account 2.",
  });
});

test("a command no screen registered is refused as unavailable in the current view", () => {
  const { runtime } = runtimeAt();
  expect(runtime.admit("archive")).toEqual({
    admitted: false,
    reason: "This command is unavailable in the current view.",
  });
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
    const { runtime } = runtimeAt(facts);
    for (const { id } of actionCatalog) {
      runtime.register(id, { run: () => {} });
    }
    return runtime;
  }

  test("the commands of this place run and the others are refused", () => {
    const runtime = everythingRegistered();
    for (const id of runs) {
      expect(runtime.admit(id), id).toMatchObject({ admitted: true });
    }
    for (const id of refused) {
      expect(runtime.admit(id), id).toEqual({ admitted: false, reason: wrongPlace });
    }
    for (const id of hidden) {
      expect(runtime.describe(id).offered, id).toBe(false);
    }
    for (const id of offeredButRefused) {
      expect(runtime.describe(id), id).toMatchObject({ offered: true, unavailable: wrongPlace });
    }
  });

  test("the palette, help and execution agree on every command", () => {
    const { runtime } = runtimeAt(facts);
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
      const admission = runtime.admit(id);
      expect(admission.admitted ? undefined : admission.reason, id).toBe(description.unavailable);
      if (listed.includes(id)) {
        expect(admission.admitted, id).toBe(true);
      }
    }
    expect(listed.length).toBeLessThanOrEqual(6);
  });
});

test("help calls Dismiss notification unavailable, although its key works", () => {
  const { runtime } = runtimeAt();
  expect(runtime.describe("dismissToast")).toMatchObject({
    keys: "D",
    offered: false,
    unavailable: "This command is unavailable in the current view.",
  });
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
  const { runtime } = runtimeAt({ accountNames: [], accountConnected: false });
  expect(runtime.describe("inbox").unavailable).toBeUndefined();
  expect(runtime.describe("goSent").unavailable).toBe("No account is connected.");
  expect(runtime.describe("switchAccount").unavailable).toBe("No account is connected.");
  expect(runtime.describe("showAllAccounts").unavailable).toBe("Only one account is connected.");
});
