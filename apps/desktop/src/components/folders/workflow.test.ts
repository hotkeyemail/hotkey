import { beforeEach, expect, mock, test } from "bun:test";
import type { ListEntry } from "../../lib/conversations";
import type { FolderChoice } from "../../lib/folder-actions";
import type { RecordedChange } from "../../lib/organize-undo";
import type { Overlay } from "../../lib/overlays";
import type { Account, AccountStatus, OrganizeRequest } from "../../lib/tauri/generated/bindings";
import type { InboxPorts } from "../inbox/helpers/conversation-actions";
import type { FolderCommand, FolderDestination, FolderPage, FoldersView } from "./workflow";

type Call = { command: string; args: unknown };

let calls: Call[] = [];
let answer: (command: string, args: unknown) => Promise<unknown> = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: unknown) => {
    calls.push({ command, args });
    return answer(command, args);
  },
}));
const { threadKey } = await import("../../lib/conversations");
const { MOVE_SELECTION_CHANGED } = await import("../../lib/folder-actions");
const { folderTree } = await import("../../lib/folders");
const { createOverlays } = await import("../../lib/overlays");
const { createQueryClient } = await import("../../lib/query");
const { runConversationAction } = await import("../inbox/helpers/conversation-actions");
const { selectOnly } = await import("../inbox/helpers/landing");
const { createFolderWorkflow, folderCommandUnavailable, folderDeletion } = await import(
  "./workflow"
);

beforeEach(() => {
  calls = [];
  answer = async () => null;
});

function accountNamed(id: number, name: string, changes: Partial<Account> = {}): Account {
  return {
    id,
    appearance: { name, color: "blue", icon: { kind: "provider" } },
    providerLabel: "Synthetic",
    canOrganize: true,
    ...changes,
  } as Account;
}

const online = { authentication: "authenticated", connection: "online" } as AccountStatus;
const offline = { authentication: "authenticated", connection: "offline" } as AccountStatus;
const work = accountNamed(1, "Work");
const home = accountNamed(2, "Home");
const workFolders = folderTree(
  ["Clients", "Clients/Acme", "Clients/Acme/Invoices"].map((name, index) => ({
    id: index + 1,
    name,
    role: null,
    kind: { kind: "label" },
    color: null,
  })),
);

function viewOf(changes: Partial<FoldersView> = {}): FoldersView {
  return {
    accounts: [{ account: work, status: online, folders: workFolders }],
    accountId: work.id,
    list: null,
    ...changes,
  };
}

const onlineHome = { account: home, status: online, folders: [] };
const acme: FolderDestination = { account: work, node: workFolders[0]?.children[0] as never };
const clients: FolderDestination = { account: work, node: workFolders[0] as never };

function setup() {
  const overlays = createOverlays<FolderPage>();
  const workflow = createFolderWorkflow({ queryClient: createQueryClient(), overlays });
  const pages = () => {
    const shown: Overlay<FolderPage> | null = overlays.snapshot();
    return shown?.kind === "palette" ? shown.pages : [];
  };
  function top<Kind extends FolderPage["kind"]>(kind: Kind): Extract<FolderPage, { kind: Kind }> {
    const page = pages().at(-1);
    if (page === undefined || page === "commands" || page.kind !== kind) {
      throw new Error(`Expected ${kind} on top`);
    }
    return page as Extract<FolderPage, { kind: Kind }>;
  }
  return { overlays, workflow, pages, top };
}

const folderCommands: FolderCommand[] = [
  "createFolder",
  "createSubfolder",
  "renameFolder",
  "deleteFolder",
];

test("a new folder goes straight to its name with one usable account", () => {
  const { workflow, pages } = setup();
  const disconnected = { account: home, status: undefined, folders: [] };
  workflow.start("createFolder", viewOf({ accounts: [...viewOf().accounts, disconnected] }));
  expect(pages()).toEqual([{ kind: "folderName", account: work, parent: null }]);
});

test("a new folder offers several accounts with the viewed one first", () => {
  const { workflow, pages, top } = setup();
  const view = viewOf({ accounts: [...viewOf().accounts, onlineHome], accountId: home.id });
  workflow.start("createFolder", view);
  expect(pages()).toEqual([{ kind: "folderAccount", accounts: [home, work] }]);

  workflow.chooseAccount(home);
  expect(top("folderName").account).toBe(home);
  expect(pages()).toHaveLength(2);
});

test("folder commands apply to the viewed folder of the viewed account", () => {
  const list = { kind: "mailbox", accountId: work.id, mailboxId: 2 } as const;
  for (const [command, page] of [
    ["createSubfolder", { kind: "folderName", account: work, parent: "Clients/Acme" }],
    ["renameFolder", { kind: "folderRename", ...acme }],
    ["deleteFolder", { kind: "folderDelete", ...acme }],
  ] as const) {
    const { workflow, pages } = setup();
    workflow.start(command, viewOf({ list }));
    expect(pages()).toEqual([page]);
  }
  const { workflow, top } = setup();
  workflow.start("renameFolder", viewOf({ list: { ...list, accountId: home.id } }));
  expect(top("folderTarget").destinations).toHaveLength(3);
});

test("folder commands ask for a folder when none is viewed", () => {
  const { workflow, pages, top } = setup();
  workflow.start("renameFolder", viewOf());
  expect(top("folderTarget").destinations.map(({ node }) => node.path)).toEqual([
    "Clients",
    "Clients/Acme",
    "Clients/Acme/Invoices",
  ]);

  workflow.chooseFolder("renameFolder", acme);
  expect(pages().at(-1)).toEqual({ kind: "folderRename", ...acme });
});

test("a row menu starts on its own folder whichever one is viewed", () => {
  const { workflow, pages } = setup();
  const list = { kind: "mailbox", accountId: work.id, mailboxId: 2 } as const;
  workflow.start("deleteFolder", viewOf({ list }), clients);
  expect(pages()).toEqual([{ kind: "folderDelete", ...clients }]);
});

test("nothing starts while folders cannot be changed, for one reason everywhere", () => {
  const cases: [FoldersView["accounts"], string][] = [
    [[], "No account."],
    [
      [{ account: accountNamed(1, "Work", { canOrganize: false }), status: online, folders: [] }],
      "Work cannot change folders.",
    ],
    [[{ account: work, status: undefined, folders: [] }], "Connect Work to manage its folders."],
    [
      [{ account: work, status: offline, folders: workFolders }],
      "Work is offline. Folders can be changed once it is back.",
    ],
  ];
  for (const [accounts, reason] of cases) {
    const view = viewOf({ accounts });
    for (const command of folderCommands) {
      const { workflow, overlays } = setup();
      expect(folderCommandUnavailable(command, view)).toBe(reason);
      workflow.start(command, view);
      expect(overlays.snapshot()).toBeNull();
    }
  }
});

test("a row menu follows its own account and not another that is online", () => {
  const { workflow, overlays } = setup();
  const view = viewOf({
    accounts: [{ account: work, status: offline, folders: workFolders }, onlineHome],
  });
  expect(folderCommandUnavailable("renameFolder", view, acme)).toContain("Work is offline");
  workflow.start("renameFolder", view, acme);
  expect(overlays.snapshot()).toBeNull();
});

test("only a new folder can start when there are no folders", () => {
  const view = viewOf({ accounts: [onlineHome] });
  expect(folderCommandUnavailable("createFolder", view)).toBeUndefined();
  expect(folderCommandUnavailable("deleteFolder", view)).toBe(
    "There are no folders to change in this view.",
  );
});

const changesAsked = () => calls.filter(({ command }) => command !== "mailboxes");

test("creating a subfolder asks for its full path and closes the pages", async () => {
  const { workflow, overlays, top } = setup();
  workflow.start("createSubfolder", viewOf(), acme);
  await workflow.submitName(top("folderName"), " 2026 ");
  expect(changesAsked()).toEqual([
    { command: "create_folder", args: { request: { accountId: 1, name: "Clients/Acme/2026" } } },
  ]);
  expect(overlays.snapshot()).toBeNull();
});

test("a refused folder stays open with the reason and can be submitted again", async () => {
  const { workflow, overlays, top } = setup();
  workflow.start("createFolder", viewOf());
  const page = top("folderName");
  answer = () => Promise.reject({ kind: "folderRejected" });
  await workflow.submitName(page, "Taken");
  expect(top("folderName")).toBe(page);
  expect(workflow.step(page)).toEqual({
    kind: "failed",
    reason: expect.stringContaining("folder change was refused"),
  });

  answer = async () => 9;
  await workflow.submitName(page, "Free");
  expect(changesAsked()).toHaveLength(2);
  expect(overlays.snapshot()).toBeNull();
});

test("a name that cannot be used is not sent", async () => {
  const { workflow, top } = setup();
  workflow.start("renameFolder", viewOf(), acme);
  const page = top("folderRename");
  for (const name of ["", "  ", "Acme", "[2026]"]) {
    await workflow.submitName(page, name);
  }
  expect(calls).toEqual([]);
  expect(top("folderRename")).toBe(page);
});

test("a rename that stops partway tries no more folders and sends them all on a retry", async () => {
  const { workflow, overlays, top } = setup();
  workflow.start("renameFolder", viewOf(), clients);
  const page = top("folderRename");
  const names = () =>
    changesAsked().map(({ args }) => (args as { request: { name: string } }).request.name);
  answer = (command, args) =>
    command === "rename_folder" &&
    (args as { request: { mailboxId: number } }).request.mailboxId === 2
      ? Promise.reject({ kind: "providerUnreachable" })
      : Promise.resolve(null);
  await workflow.submitName(page, "Customers");
  expect(names()).toEqual(["Customers", "Customers/Acme"]);
  expect(workflow.step(page).kind).toBe("failed");

  calls = [];
  answer = async () => null;
  await workflow.submitName(page, "Customers");
  expect(names()).toEqual(["Customers", "Customers/Acme", "Customers/Acme/Invoices"]);
  expect(overlays.snapshot()).toBeNull();
});

test("a deletion that stopped partway resumes past the folders already gone", async () => {
  const { workflow, overlays, top } = setup();
  workflow.start("deleteFolder", viewOf(), clients);
  const page = top("folderDelete");
  expect(calls).toEqual([]);
  expect(folderDeletion(page, [work])).toEqual({ subfolders: 2, unavailable: undefined });

  const gone = new Set<number>();
  let reachable = false;
  answer = async (command, args) => {
    if (command !== "delete_folder") {
      return [];
    }
    const { mailboxId } = args as { mailboxId: number };
    if (gone.has(mailboxId)) {
      throw { kind: "mailboxNotFound" };
    }
    if (mailboxId === 2 && !reachable) {
      throw { kind: "providerUnreachable" };
    }
    gone.add(mailboxId);
    return null;
  };
  await workflow.deleteFolder(page, [work]);
  expect([...gone]).toEqual([3]);
  expect(workflow.step(page).kind).toBe("failed");
  expect(top("folderDelete")).toBe(page);

  reachable = true;
  await workflow.deleteFolder(page, [work]);
  expect([...gone]).toEqual([3, 2, 1]);
  expect(overlays.snapshot()).toBeNull();
});

test("a deletion does not run once its account is gone", async () => {
  const { workflow, top } = setup();
  workflow.start("deleteFolder", viewOf(), clients);
  const page = top("folderDelete");
  expect(folderDeletion(page, [home]).unavailable).toBe("This account is no longer available.");
  await workflow.deleteFolder(page, [home]);
  expect(calls).toEqual([]);
  expect(top("folderDelete")).toBe(page);
});

test("a second submission during the first changes nothing and the dialog stays", async () => {
  const { workflow, overlays, top, pages } = setup();
  const created = Promise.withResolvers<number>();
  answer = (command) => (command === "create_folder" ? created.promise : Promise.resolve([]));
  let changes = 0;
  workflow.subscribe(() => {
    changes += 1;
  });
  workflow.start("createFolder", viewOf());
  const page = top("folderName");
  const first = workflow.submitName(page, "Receipts");
  expect(workflow.step(page)).toEqual({ kind: "running" });
  expect(changes).toBe(1);

  await workflow.submitName(page, "Receipts");
  workflow.start("deleteFolder", viewOf(), clients);
  overlays.back();
  overlays.close();
  expect(pages()).toEqual([page]);
  expect(changes).toBe(1);

  created.resolve(9);
  await first;
  expect(changesAsked()).toHaveLength(1);
  expect(overlays.snapshot()).toBeNull();
});

const receipts: FolderChoice = { id: 9, name: "Receipts" };

function moving(move: (folder: FolderChoice) => Promise<boolean>) {
  const context = setup();
  const moved: FolderChoice[] = [];
  const selection = { current: true };
  answer = async (command) => (command === "create_folder" ? receipts.id : []);
  const request = {
    accountId: work.id,
    isCurrent: () => selection.current,
    move: (folder: FolderChoice) => {
      moved.push(folder);
      return move(folder);
    },
  };
  context.workflow.startMove(request);
  const picker = context.top("folderMove");
  function nameNewFolder() {
    context.workflow.nameDestination(picker);
    return context.top("folderCreateAndMove");
  }
  return { ...context, moved, selection, request, picker, nameNewFolder };
}

test("a move goes to the chosen folder and keeps the Undo the reader records", async () => {
  const undo: OrganizeRequest = {
    accountId: 1,
    messageId: 20,
    change: { kind: "undo", operationId: "5" },
  };
  const recorded: RecordedChange[] = [];
  const key = threadKey(1, 2);
  const entry = { key, accountId: 1, message: { id: 20, threadId: 2 } } as ListEntry;
  const { workflow, overlays, picker } = moving(({ id, name }) =>
    runConversationAction(
      {
        undoRunning: () => false,
        organizeThread: async () => ({ kind: "recorded", undo: [undo] }),
        report: () => undefined,
        record: (change: RecordedChange) => recorded.push(change),
        releaseOpened: () => undefined,
        select: () => undefined,
      } as unknown as InboxPorts,
      {
        order: [key],
        cursor: key,
        selection: selectOnly(key, ""),
        inReminders: false,
        unreadOnly: false,
        moveSource: "inbox",
      },
      {
        kind: "organize",
        entries: [entry],
        change: { kind: "moveToMailbox", mailboxId: id },
        summary: `Moved to ${name}`,
      },
    ),
  );
  await workflow.moveTo(picker, receipts);
  expect(recorded).toMatchObject([{ summary: "Moved to Receipts", undo: [undo] }]);
  expect(overlays.snapshot()).toBeNull();
});

test("a refused or failing move stays open and can be tried again", async () => {
  const outcomes = [
    async () => false,
    () => Promise.reject(new Error("private")),
    async () => true,
  ];
  const { workflow, overlays, moved, picker } = moving(
    () => outcomes.shift()?.() ?? Promise.resolve(false),
  );
  for (let attempt = 0; attempt < 2; attempt += 1) {
    await workflow.moveTo(picker, receipts);
    expect(workflow.step(picker)).toEqual({
      kind: "failed",
      reason: "The conversation could not be moved. Try again.",
    });
  }
  await workflow.moveTo(picker, receipts);
  expect(moved).toHaveLength(3);
  expect(overlays.snapshot()).toBeNull();
});

test("a changed selection is not moved, and no folder is created for it", async () => {
  const { workflow, moved, selection, picker, nameNewFolder } = moving(async () => true);
  selection.current = false;
  await workflow.moveTo(picker, receipts);
  expect(workflow.step(picker)).toEqual({ kind: "failed", reason: MOVE_SELECTION_CHANGED });

  const naming = nameNewFolder();
  await workflow.submitName(naming, "Receipts");
  expect(workflow.step(naming)).toEqual({ kind: "failed", reason: MOVE_SELECTION_CHANGED });
  expect(moved).toEqual([]);
  expect(calls).toEqual([]);
});

test("a selection that changes while the folder is created keeps the folder", async () => {
  const { workflow, moved, selection, picker, request, nameNewFolder } = moving(async () => true);
  answer = async (command) => {
    selection.current = false;
    return command === "create_folder" ? receipts.id : [];
  };
  const naming = nameNewFolder();
  await workflow.submitName(naming, "Receipts");
  expect(moved).toEqual([]);
  expect(workflow.unmoved(naming)).toEqual(receipts);
  expect(workflow.createdFolders(request)).toEqual([receipts]);
  expect(workflow.step(naming)).toEqual({
    kind: "failed",
    reason: `Created Receipts. ${MOVE_SELECTION_CHANGED}`,
  });
  await workflow.moveTo(naming, receipts);
  expect(moved).toEqual([]);
  expect(workflow.step(picker)).toEqual({ kind: "ready" });
});

test("creating a folder and moving into it closes the pages in one step", async () => {
  const { workflow, overlays, moved, nameNewFolder } = moving(async () => true);
  await workflow.submitName(nameNewFolder(), " Receipts ");
  expect(changesAsked()).toEqual([
    { command: "create_folder", args: { request: { accountId: 1, name: "Receipts" } } },
  ]);
  expect(moved).toEqual([receipts]);
  expect(overlays.snapshot()).toBeNull();
});

test("a refused creation keeps the page and moves nothing", async () => {
  const { workflow, moved, nameNewFolder } = moving(async () => true);
  answer = () => Promise.reject({ kind: "folderRejected" });
  const naming = nameNewFolder();
  await workflow.submitName(naming, "Receipts");
  expect(workflow.step(naming).kind).toBe("failed");
  expect(workflow.unmoved(naming)).toBeNull();
  expect(moved).toEqual([]);
});

test("a folder whose move failed is offered again and never created twice", async () => {
  let accepted = false;
  const { workflow, overlays, moved, request, picker, nameNewFolder } = moving(
    async () => accepted,
  );
  const naming = nameNewFolder();
  await workflow.submitName(naming, "Receipts");
  expect(workflow.unmoved(naming)).toEqual(receipts);
  expect(workflow.step(naming)).toEqual({
    kind: "failed",
    reason: "Created Receipts, but the conversation could not be moved. Retry the move.",
  });
  await workflow.moveTo(naming, receipts);
  expect(workflow.unmoved(naming)).toEqual(receipts);

  overlays.back();
  expect(overlays.snapshot()).toEqual({ kind: "palette", pages: [picker] });
  expect(workflow.createdFolders(request)).toEqual([receipts]);

  accepted = true;
  await workflow.submitName(nameNewFolder(), "receipts");
  expect(changesAsked()).toHaveLength(1);
  expect(moved).toEqual([receipts, receipts, receipts]);
  expect(overlays.snapshot()).toBeNull();
});

test("a folder created for one move is not listed for the next", async () => {
  const { workflow, overlays, request, nameNewFolder } = moving(async () => false);
  await workflow.submitName(nameNewFolder(), "Receipts");
  overlays.close();
  expect(workflow.createdFolders({ ...request })).toEqual([]);
});

test("no page opens and no second move starts while a move runs", async () => {
  const result = Promise.withResolvers<boolean>();
  const { workflow, overlays, moved, picker, pages } = moving(() => result.promise);
  const first = workflow.moveTo(picker, receipts);
  await workflow.moveTo(picker, { id: 3, name: "Other" });
  workflow.nameDestination(picker);
  expect(pages()).toEqual([picker]);
  expect(moved).toEqual([receipts]);

  result.resolve(true);
  await first;
  expect(overlays.snapshot()).toBeNull();
});
