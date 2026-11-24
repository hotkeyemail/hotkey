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
  isFolderExpanded,
  isUserFolder,
  matchScore,
  pickerFolders,
  searchBy,
  starColorOf,
  starColors,
  systemFolderTitle,
  withFolderExpanded,
} from "./index";

let nextId = 1;
function label(name: string): Mailbox {
  return { id: nextId++, name, role: null, kind: { kind: "label" }, color: null };
}
function system(name: string, kind: Mailbox["kind"]): Mailbox {
  return { id: nextId++, name, role: null, kind, color: null };
}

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

test("colored stars are never folders but color the star of a message", () => {
  const red = system("RED_STAR", { kind: "star", color: "red" });
  const blue = system("BLUE_STAR", { kind: "star", color: "blue" });
  const work = label("Work");
  const colors = starColors([red, blue, work]);

  expect(isUserFolder(red)).toBe(false);
  expect(starColorOf([work.id, red.id], colors)).toBe("red");
  expect(starColorOf([blue.id, red.id], colors)).toBe("red");
  expect(starColorOf([work.id], colors)).toBeUndefined();
});

test("only folders the person made are listed: no provider bookkeeping, no tool namespaces", () => {
  const work = label("Work");
  const respond = label("[Superhuman]/AI/Respond");
  const social = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });
  const important = system("IMPORTANT", { kind: "important" });
  const chat = system("CHAT", { kind: "chat" });
  const star = system("YELLOW_STAR", { kind: "star", color: "yellow" });
  const mailboxes = [respond, work, social, important, chat, star];

  expect(mailboxes.filter(isUserFolder)).toEqual([respond, work].filter(isUserFolder));
  expect(folderTree(mailboxes).map((node) => node.name)).toEqual(["Work"]);
  expect(systemFolderTitle(social)).toBe("Social");
  expect(systemFolderTitle(important)).toBe("Important");
});

test("the picker lists the person's folders by full path", () => {
  const nested = label("Clients/Acme/Invoices");
  const hidden = label("[Superhuman]/AI/News");
  const category = system("CATEGORY_SOCIAL", { kind: "category", category: "social" });

  expect(pickerFolders([nested, hidden, category])).toEqual([nested]);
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
  const path = `${"x".repeat(1001)}z`;
  expect(matchScore("z", path)).toBe(0);
  expect(searchBy([path], "z", (item) => item)).toEqual([path]);
  expect(matchScore("missing", path)).toBe(-1);
});
