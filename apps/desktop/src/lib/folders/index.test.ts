import { expect, test } from "bun:test";
import type { Mailbox_Serialize as Mailbox } from "../tauri/generated/bindings";
import {
  allFolders,
  buildFolderTree,
  categoryFromParam,
  folderEntries,
  folderPathFromParam,
  folderTarget,
  folderTree,
  folderUnread,
  hasBracketSegment,
  hiddenLabels,
  isFolderExpanded,
  isShown,
  matchScore,
  mergedCategories,
  pickerLabels,
  searchBy,
  starColorOf,
  starColors,
  systemFolders,
  systemFolderTitle,
  visibilityChoices,
  withFolderExpanded,
  withLabelChoices,
} from "./index";

let nextId = 1;
function label(name: string): Mailbox {
  return { id: nextId++, name, role: null, kind: { kind: "label" }, color: null };
}
function system(name: string, kind: Mailbox["kind"]): Mailbox {
  return { id: nextId++, name, role: null, kind, color: null };
}

const noChoices = new Map<number, boolean>();

test("only whole bracketed segments hide a label by default", () => {
  expect(hasBracketSegment("[Superhuman]/AI/Respond")).toBe(true);
  expect(hasBracketSegment("Work/[old]/Acme")).toBe(true);
  expect(hasBracketSegment("Work [old]")).toBe(false);
  expect(hasBracketSegment("[]")).toBe(true);
  expect(hasBracketSegment("[")).toBe(false);
  expect(hasBracketSegment("Clients/Acme")).toBe(false);
});

test("the folder tree nests by slash, keeps virtual parents and sorts ignoring case", () => {
  const tree = buildFolderTree([
    label("Clients/Acme"),
    label("clients/acme/Invoices"),
    label("Banking"),
    label("Clients/Globex"),
    label("archive"),
  ]);

  expect(tree.map((node) => node.name)).toEqual(["archive", "Banking", "Clients"]);
  const clients = tree[2];
  expect(clients?.mailbox).toBeNull();
  expect(clients?.children.map((node) => node.name)).toEqual(["Acme", "Globex"]);
  // The path of a folder with a label of its own is that label's name as written.
  expect(clients?.children[0]?.path).toBe("Clients/Acme");
  expect(clients?.children[0]?.children[0]?.path).toBe("clients/acme/Invoices");
  expect(allFolders(tree).map((node) => node.key)).toEqual([
    "archive",
    "banking",
    "clients",
    "clients/acme",
    "clients/acme/invoices",
    "clients/globex",
  ]);
});

test("a folder is listed by its label, or by its path when only labels below it exist", () => {
  const acme = label("Clients/Acme");
  const clients = label("Clients");
  const tree = buildFolderTree([acme, clients, label("Only/Below")]);

  const byName = (name: string) => {
    const node = allFolders(tree).find((candidate) => candidate.name === name);
    if (!node) {
      throw new Error(`no folder ${name}`);
    }
    return node;
  };
  expect(folderTarget(byName("Clients"))).toEqual({ mailbox: clients.id });
  expect(folderTarget(byName("Only"))).toEqual({ folder: "Only" });
});

test("a parent counts the unread conversations below it", () => {
  const clients = label("Clients");
  const acme = label("Clients/Acme");
  const globex = label("Clients/Globex");
  const tree = buildFolderTree([clients, acme, globex, label("Other")]);
  const counts = new Map([
    [clients.id, 1],
    [acme.id, 2],
    [globex.id, 3],
  ]);
  const unread = (id: number) => counts.get(id) ?? 0;

  const root = tree.find((node) => node.name === "Clients");
  if (!root) {
    throw new Error("no Clients folder");
  }
  expect(folderUnread(root, unread)).toBe(6);
});

test("brackets hide a label until the person shows it, and the choice survives a rename", () => {
  const respond = label("[Superhuman]/AI/Respond");
  const work = label("Work");
  const mailboxes = [respond, work];
  const choices = visibilityChoices([{ accountId: 1, mailboxId: respond.id, shown: true }], 1);

  expect(isShown(respond, noChoices)).toBe(false);
  expect(isShown(respond, choices)).toBe(true);
  expect(folderTree(mailboxes, noChoices).map((node) => node.name)).toEqual(["Work"]);
  expect(folderTree(mailboxes, choices).map((node) => node.name)).toEqual(["[Superhuman]", "Work"]);
  expect(hiddenLabels(mailboxes, noChoices)).toEqual([respond]);
  expect(hiddenLabels(mailboxes, choices)).toEqual([]);
  // Choices belong to one account.
  expect(visibilityChoices([{ accountId: 2, mailboxId: respond.id, shown: true }], 1).size).toBe(0);
  // The same label under another name keeps its choice: it is keyed by the mailbox.
  expect(isShown({ ...respond, name: "[Superhuman]/AI/Reply" }, choices)).toBe(true);
});

test("someone can hide an ordinary label", () => {
  const work = label("Work");
  const choices = visibilityChoices([{ accountId: 1, mailboxId: work.id, shown: false }], 1);

  expect(folderTree([work], choices)).toEqual([]);
  expect(hiddenLabels([work], choices)).toEqual([work]);
  expect(pickerLabels([work], choices)).toEqual([]);
});

test("categories are folders in Gmail's tab order, without Primary, importance or chat", () => {
  const forums = system("CATEGORY_FORUMS", { kind: "category", category: "forums" });
  const social = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });
  const personal = system("CATEGORY_PERSONAL", { kind: "category", category: "personal" });
  const important = system("IMPORTANT", { kind: "important" });
  const chat = system("CHAT", { kind: "chat" });
  const star = system("YELLOW_STAR", { kind: "star", color: "yellow" });
  const mailboxes = [forums, personal, important, social, chat, star];

  expect(systemFolders(mailboxes, noChoices)).toEqual([social, forums]);
  expect(systemFolders(mailboxes, new Map([[important.id, true]]))).toEqual([
    social,
    forums,
    important,
  ]);
  expect(systemFolders(mailboxes, new Map([[social.id, false]]))).toEqual([forums]);
  expect(systemFolderTitle(social)).toBe("Social");
  expect(systemFolderTitle(important)).toBe("Important");
  // Settings lists what is not shown. Primary and colored stars are never folders.
  expect(hiddenLabels(mailboxes, noChoices)).toEqual([chat, important]);
});

test("colored stars are never folders but color the star of a message", () => {
  const red = system("RED_STAR", { kind: "star", color: "red" });
  const blue = system("BLUE_STAR", { kind: "star", color: "blue" });
  const colors = starColors([red, blue, label("Work")]);

  expect(isShown(red, new Map([[red.id, true]]))).toBe(false);
  expect(starColorOf([1, red.id], colors)).toBe("red");
  expect(starColorOf([blue.id, red.id], colors)).toBe("red");
  expect(starColorOf([1, 2], colors)).toBeUndefined();
});

test("the picker lists shown own labels by full path", () => {
  const nested = label("Clients/Acme/Invoices");
  const hidden = label("[Superhuman]/AI/News");
  const category = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });

  expect(pickerLabels([nested, hidden, category], noChoices)).toEqual([nested]);
});

test("a query finds paths by contiguous text or by scattered letters, best first", () => {
  const paths = ["Clients/Acme/Invoices", "Banking/Invoices", "Receipts", "Inventory"];

  expect(searchBy(paths, "inv", (path) => path)).toEqual([
    "Inventory",
    "Banking/Invoices",
    "Clients/Acme/Invoices",
  ]);
  expect(searchBy(paths, "cai", (path) => path)).toEqual(["Clients/Acme/Invoices"]);
  expect(searchBy(paths, "zzz", (path) => path)).toEqual([]);
  expect(searchBy(paths, "  ", (path) => path)).toEqual(paths);
  expect(matchScore("Rec", "receipts")).toBeGreaterThan(matchScore("rpt", "receipts"));
});

test("open folders are remembered per account ignoring case", () => {
  const open = withFolderExpanded([], 1, "Clients", true);
  expect(isFolderExpanded(open, 1, "clients")).toBe(true);
  expect(isFolderExpanded(open, 2, "clients")).toBe(false);
  expect(withFolderExpanded(open, 1, "CLIENTS", true)).toHaveLength(1);
  expect(withFolderExpanded(open, 1, "clients", false)).toEqual([]);
});

test("label choices replace earlier ones and null returns a label to the default", () => {
  const first = withLabelChoices([], 1, [
    { mailboxId: 9, shown: false },
    { mailboxId: 4, shown: true },
  ]);
  expect(first).toEqual([
    { accountId: 1, mailboxId: 4, shown: true },
    { accountId: 1, mailboxId: 9, shown: false },
  ]);
  const changed = withLabelChoices(first, 1, [
    { mailboxId: 9, shown: true },
    { mailboxId: 4, shown: null },
  ]);
  expect(changed).toEqual([{ accountId: 1, mailboxId: 9, shown: true }]);
  expect(withLabelChoices(changed, 2, [{ mailboxId: 9, shown: false }])).toHaveLength(2);
});

test("a merged view lists the categories some account has and shows", () => {
  const social = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });
  const updates = system("CATEGORY_UPDATES", { kind: "category", category: "updates" });
  const accounts = [
    { accountId: 1, mailboxes: [social, updates] },
    { accountId: 2, mailboxes: [label("Work")] },
  ];

  expect(mergedCategories(accounts, [])).toEqual(["social", "updates"]);
  const hiddenInOne = [{ accountId: 1, mailboxId: social.id, shown: false }];
  expect(mergedCategories(accounts, hiddenInOne)).toEqual(["updates"]);
  expect(mergedCategories([], [])).toEqual([]);
});

test("the palette finds every folder, hidden ones, parents, categories and star colors included", () => {
  const respond = label("[Superhuman]/AI/Respond");
  const acme = label("Clients/Acme");
  const social = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });
  const personal = system("CATEGORY_PERSONAL", { kind: "category", category: "personal" });
  const chat = system("CHAT", { kind: "chat" });
  const red = system("RED_STAR", { kind: "star", color: "red" });
  const inbox: Mailbox = {
    id: 900,
    name: "INBOX",
    role: "inbox",
    kind: { kind: "label" },
    color: null,
  };

  const entries = folderEntries(3, [inbox, respond, acme, social, personal, chat, red]);

  expect(entries.map((entry) => entry.title)).toEqual([
    "[Superhuman]",
    "[Superhuman]/AI",
    "[Superhuman]/AI/Respond",
    "Clients",
    "Clients/Acme",
    "Social",
    "Chat",
    "Starred: Red",
  ]);
  expect(entries.find((entry) => entry.title === "Clients")?.target).toEqual({ folder: "Clients" });
  expect(entries.find((entry) => entry.title === "Clients/Acme")?.target).toEqual({
    mailbox: acme.id,
  });
  expect(new Set(entries.map((entry) => entry.key)).size).toBe(entries.length);
  expect(entries.every((entry) => entry.accountId === 3)).toBe(true);
});

test("a folder path and a category from the URL are read strictly", () => {
  expect(folderPathFromParam("Clients/Acme")).toBe("Clients/Acme");
  for (const invalid of ["", "a\nb", "a\u0000b", `${"x".repeat(1025)}`, 7, null, undefined]) {
    expect(folderPathFromParam(invalid)).toBeUndefined();
  }
  expect(categoryFromParam("social")).toBe("social");
  for (const invalid of ["personal", "SOCIAL", "", 3, undefined]) {
    expect(categoryFromParam(invalid)).toBeUndefined();
  }
});

test("search keeps contiguous matches near the end of a long folder path", () => {
  const path = "x".repeat(1001) + "z";
  expect(matchScore("z", path)).toBe(0);
  expect(searchBy([path], "z", (item) => item)).toEqual([path]);
  expect(matchScore("missing", path)).toBe(-1);
});
