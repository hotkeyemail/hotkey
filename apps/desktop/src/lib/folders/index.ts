import type {
  ExpandedFolder,
  LabelVisibility,
  Mailbox_Serialize as Mailbox,
  MailboxCategory,
  MailboxStarColor,
} from "../tauri/generated/bindings";

export * from "./preferences";

/**
 * Labels as folders. A label is a folder and `/` nests them. The provider's own bookkeeping
 * labels (inbox categories, colored stars, importance, chat) are mailboxes with a kind, and
 * this module decides how each one is presented; names that the provider never shows the
 * person, such as `[Superhuman]/AI/Respond`, stay out of the sidebar and the label picker
 * but remain reachable through Settings and the command palette.
 */

/** One place the command palette can go to. */
export type FolderEntry = {
  /** Unique across accounts. */
  key: string;
  accountId: number;
  /** What the palette shows and matches: the full path, a tab name, or "Starred: Red". */
  title: string;
  /** Where it is listed from: a mailbox, or a path for a folder that has no label of its own. */
  target: FolderTarget;
  /** The mailbox behind it, if there is one, for its icon and color. */
  mailbox: Mailbox | null;
};

const starTitles: Record<MailboxStarColor, string> = {
  yellow: "Starred: Yellow",
  orange: "Starred: Orange",
  red: "Starred: Red",
  purple: "Starred: Purple",
  blue: "Starred: Blue",
  green: "Starred: Green",
};

/**
 * Every folder an account has, hidden ones included, for the command palette: all the person's
 * own labels, the folders that exist only as parents, the inbox categories, importance and chat,
 * and each color of star. Hiding a label only takes it out of the sidebar; it is found here.
 */
export function folderEntries(accountId: number, mailboxes: readonly Mailbox[]): FolderEntry[] {
  const entries: FolderEntry[] = [];
  for (const node of allFolders(buildFolderTree(mailboxes.filter(isOwnLabel)))) {
    entries.push({
      key: `${accountId}:${node.key}`,
      accountId,
      title: node.path,
      target: folderTarget(node),
      mailbox: node.mailbox,
    });
  }
  for (const mailbox of mailboxes) {
    if (isOwnLabel(mailbox) || mailbox.role !== null) {
      continue;
    }
    const { kind } = mailbox;
    if (kind.kind === "star") {
      entries.push({
        key: `${accountId}:mailbox:${mailbox.id}`,
        accountId,
        title: starTitles[kind.color],
        target: { mailbox: mailbox.id },
        mailbox,
      });
    } else if (isFolderCandidate(mailbox)) {
      entries.push({
        key: `${accountId}:mailbox:${mailbox.id}`,
        accountId,
        title: systemFolderTitle(mailbox),
        target: { mailbox: mailbox.id },
        mailbox,
      });
    }
  }
  return entries;
}

/** The inbox categories that get a folder, in the order Gmail lists its tabs. Primary is the Inbox. */
export type FolderCategory = Exclude<MailboxCategory, "personal">;
export const folderCategories: readonly FolderCategory[] = [
  "social",
  "promotions",
  "updates",
  "forums",
];

export const categoryTitles: Record<FolderCategory, string> = {
  social: "Social",
  promotions: "Promotions",
  updates: "Updates",
  forums: "Forums",
};

/** The category a mailbox is, when it is one that gets a folder. */
export function folderCategoryOf(mailbox: Mailbox): FolderCategory | undefined {
  const { kind } = mailbox;
  if (kind.kind !== "category") {
    return undefined;
  }
  return folderCategories.find((category) => category === kind.category);
}

/** Reads an inbox category from untrusted URL state. */
export function categoryFromParam(value: unknown): FolderCategory | undefined {
  return folderCategories.find((category) => category === value);
}

/** The longest folder path Rust remembers, in bytes. */
const MAX_FOLDER_PATH_BYTES = 1024;

function hasControlCharacter(value: string): boolean {
  for (const character of value) {
    const code = character.codePointAt(0) ?? 0;
    if (code < 0x20 || code === 0x7f) {
      return true;
    }
  }
  return false;
}

/**
 * Reads a folder path from untrusted URL state: a non-empty string without control characters.
 * Rust still checks that a label of that path, or one below it, exists.
 */
export function folderPathFromParam(value: unknown): string | undefined {
  if (typeof value !== "string" || value === "" || hasControlCharacter(value)) {
    return undefined;
  }
  if (new TextEncoder().encode(value).length > MAX_FOLDER_PATH_BYTES) {
    return undefined;
  }
  return value;
}

/** A segment wrapped in square brackets, the convention for a tool's private namespace. */
export function isBracketSegment(segment: string): boolean {
  return segment.length >= 2 && segment.startsWith("[") && segment.endsWith("]");
}

/** The parts of a label's path. */
export function pathSegments(name: string): string[] {
  return name.split("/");
}

/** Whether any whole segment of the name is bracketed (`Work [old]` is not). */
export function hasBracketSegment(name: string): boolean {
  return pathSegments(name).some(isBracketSegment);
}

/** The person's own labels, including the ones that are hidden. Provider bookkeeping is not. */
export function isOwnLabel(mailbox: Mailbox): boolean {
  return mailbox.role === null && mailbox.kind.kind === "label";
}

/**
 * A mailbox the person can show or hide: their own labels, the categories that get a folder,
 * and the importance and chat labels. Colored stars and the Primary tab never are folders.
 */
export function isFolderCandidate(mailbox: Mailbox): boolean {
  if (mailbox.role !== null) {
    return false;
  }
  switch (mailbox.kind.kind) {
    case "label":
    case "important":
    case "chat":
      return true;
    case "category":
      return folderCategoryOf(mailbox) !== undefined;
    case "star":
      return false;
  }
}

/** Shown unless it is a bracketed namespace or a label the provider adds on its own account. */
export function isShownByDefault(mailbox: Mailbox): boolean {
  switch (mailbox.kind.kind) {
    case "label":
      return !hasBracketSegment(mailbox.name);
    case "category":
      return true;
    case "important":
    case "chat":
    case "star":
      return false;
  }
}

/** One account's show or hide choices, by mailbox ID. */
export type VisibilityChoices = ReadonlyMap<number, boolean>;

export const noChoices: VisibilityChoices = new Map();

export function visibilityChoices(
  choices: readonly LabelVisibility[],
  accountId: number,
): VisibilityChoices {
  return new Map(
    choices.filter((choice) => choice.accountId === accountId).map((c) => [c.mailboxId, c.shown]),
  );
}

export function isShown(mailbox: Mailbox, choices: VisibilityChoices): boolean {
  return isFolderCandidate(mailbox) && (choices.get(mailbox.id) ?? isShownByDefault(mailbox));
}

/** Compares names the way providers do: ignoring case, with numbers in order. */
function compareNames(first: string, second: string): number {
  return first.localeCompare(second, undefined, { sensitivity: "base", numeric: true });
}

/** A folder of the label tree. `mailbox` is null when only the labels below it exist. */
export type FolderNode = {
  /** The full path with the names as written. */
  path: string;
  /** The path in lower case, which identifies the folder whatever its capitalization. */
  key: string;
  /** The last segment. */
  name: string;
  mailbox: Mailbox | null;
  children: FolderNode[];
};

type MutableNode = Omit<FolderNode, "children"> & { children: Map<string, MutableNode> };

function sorted(nodes: Iterable<MutableNode>): FolderNode[] {
  return [...nodes]
    .sort((first, second) => compareNames(first.name, second.name))
    .map((node) => ({ ...node, children: sorted(node.children.values()) }));
}

/** Builds the tree of the given labels. A folder with no label of its own is a plain parent. */
export function buildFolderTree(labels: readonly Mailbox[]): FolderNode[] {
  const roots = new Map<string, MutableNode>();
  for (const label of labels) {
    let level = roots;
    const written: string[] = [];
    pathSegments(label.name).forEach((segment, index, segments) => {
      written.push(segment);
      const key = written.join("/").toLowerCase();
      let node = level.get(key);
      if (!node) {
        node = {
          path: written.join("/"),
          key,
          name: segment,
          mailbox: null,
          children: new Map(),
        };
        level.set(key, node);
      }
      if (index === segments.length - 1 && node.mailbox === null) {
        node.mailbox = label;
        node.name = segment;
        node.path = label.name;
      }
      level = node.children;
    });
  }
  return sorted(roots.values());
}

/** The folders of the account's shown labels. */
export function folderTree(
  mailboxes: readonly Mailbox[],
  choices: VisibilityChoices,
): FolderNode[] {
  return buildFolderTree(
    mailboxes.filter((mailbox) => isOwnLabel(mailbox) && isShown(mailbox, choices)),
  );
}

/** A folder and every folder below it, parents first. */
export function folderAndDescendants(node: FolderNode): FolderNode[] {
  return [node, ...node.children.flatMap(folderAndDescendants)];
}

/** Every folder of a tree, parents first. */
export function allFolders(tree: readonly FolderNode[]): FolderNode[] {
  return tree.flatMap(folderAndDescendants);
}

/**
 * Conversations with unread mail in a folder and below it. A conversation labelled in two
 * folders counts in both, as it does in the per-label counts the engine reports.
 */
export function folderUnread(node: FolderNode, unread: (mailboxId: number) => number): number {
  return folderAndDescendants(node).reduce(
    (total, folder) => total + (folder.mailbox ? unread(folder.mailbox.id) : 0),
    0,
  );
}

/** Where a folder is listed from: its label, or its path when no label of its own exists. */
export type FolderTarget = { mailbox: number } | { folder: string };

export function folderTarget(node: FolderNode): FolderTarget {
  return node.mailbox ? { mailbox: node.mailbox.id } : { folder: node.path };
}

/** The shown categories and importance or chat labels, categories first in Gmail's tab order. */
export function systemFolders(
  mailboxes: readonly Mailbox[],
  choices: VisibilityChoices,
): Mailbox[] {
  const shown = mailboxes.filter((mailbox) => !isOwnLabel(mailbox) && isShown(mailbox, choices));
  const rank = (mailbox: Mailbox): number => {
    const category = folderCategoryOf(mailbox);
    return category ? folderCategories.indexOf(category) : folderCategories.length;
  };
  return shown.sort((first, second) => rank(first) - rank(second) || first.id - second.id);
}

/**
 * The inbox categories to list when every account's mail is merged: those some account has and
 * shows, in Gmail's tab order.
 */
export function mergedCategories(
  accounts: readonly { accountId: number; mailboxes: readonly Mailbox[] }[],
  visibility: readonly LabelVisibility[],
): FolderCategory[] {
  const present = new Set<FolderCategory>();
  for (const { accountId, mailboxes } of accounts) {
    const choices = visibilityChoices(visibility, accountId);
    for (const mailbox of systemFolders(mailboxes, choices)) {
      const category = folderCategoryOf(mailbox);
      if (category) {
        present.add(category);
      }
    }
  }
  return folderCategories.filter((category) => present.has(category));
}

/** The labels that are not shown, for Settings: bracketed namespaces and what the person hid. */
export function hiddenLabels(mailboxes: readonly Mailbox[], choices: VisibilityChoices): Mailbox[] {
  return mailboxes
    .filter((mailbox) => isFolderCandidate(mailbox) && !isShown(mailbox, choices))
    .sort((first, second) => compareNames(first.name, second.name));
}

/** The person's own labels and shown folders for the label picker, by full path. */
export function pickerLabels(mailboxes: readonly Mailbox[], choices: VisibilityChoices): Mailbox[] {
  return mailboxes
    .filter((mailbox) => isOwnLabel(mailbox) && isShown(mailbox, choices))
    .sort((first, second) => compareNames(first.name, second.name));
}

/** The title of a system folder: the category's tab name, or the label's own name. */
export function systemFolderTitle(mailbox: Mailbox): string {
  const category = folderCategoryOf(mailbox);
  if (category) {
    return categoryTitles[category];
  }
  switch (mailbox.kind.kind) {
    case "important":
      return "Important";
    case "chat":
      return "Chat";
    default:
      return mailbox.name;
  }
}

/** The title shown for a folder candidate anywhere: tab names for categories, paths for labels. */
export function folderTitle(mailbox: Mailbox): string {
  return isOwnLabel(mailbox) ? mailbox.name : systemFolderTitle(mailbox);
}

/**
 * Whether `query` finds `text`: every character in order, case ignored. A contiguous match scores
 * higher than a scattered one, and a match at the start of a path segment higher still. Returns
 * a negative number when it does not match.
 */
export function matchScore(query: string, text: string): number {
  const needle = query.trim().toLowerCase();
  if (needle === "") {
    return 0;
  }
  const haystack = text.toLowerCase();
  const contiguous = haystack.indexOf(needle);
  if (contiguous >= 0) {
    const atSegmentStart = contiguous === 0 || haystack[contiguous - 1] === "/";
    return Math.max(0, 1000 - contiguous + (atSegmentStart ? 100 : 0));
  }
  let position = 0;
  let gaps = 0;
  for (const character of needle) {
    const found = haystack.indexOf(character, position);
    if (found < 0) {
      return -1;
    }
    gaps += found - position;
    position = found + 1;
  }
  return Math.max(0, 500 - gaps);
}

/** The items whose text the query finds, best match first; all of them for an empty query. */
export function searchBy<Item>(
  items: readonly Item[],
  query: string,
  textOf: (item: Item) => string,
): Item[] {
  if (query.trim() === "") {
    return [...items];
  }
  return items
    .map((item, index) => ({ item, index, score: matchScore(query, textOf(item)) }))
    .filter((entry) => entry.score >= 0)
    .sort((first, second) => second.score - first.score || first.index - second.index)
    .map((entry) => entry.item);
}

/** The colors a message's stars can have, in the order a star shows when it has several. */
export const starColorOrder: readonly MailboxStarColor[] = [
  "yellow",
  "orange",
  "red",
  "purple",
  "blue",
  "green",
];

/** Star colors by mailbox ID, for the account's colored-star labels. */
export function starColors(mailboxes: readonly Mailbox[]): ReadonlyMap<number, MailboxStarColor> {
  const colors = new Map<number, MailboxStarColor>();
  for (const mailbox of mailboxes) {
    if (mailbox.kind.kind === "star") {
      colors.set(mailbox.id, mailbox.kind.color);
    }
  }
  return colors;
}

/** The color of a message's star: the first of its colored stars, or undefined for a plain star. */
export function starColorOf(
  mailboxIds: readonly number[],
  colors: ReadonlyMap<number, MailboxStarColor>,
): MailboxStarColor | undefined {
  const present = new Set<MailboxStarColor>();
  for (const id of mailboxIds) {
    const color = colors.get(id);
    if (color) {
      present.add(color);
    }
  }
  return starColorOrder.find((color) => present.has(color));
}

/** Whether a folder of the tree was left open. Folders start closed. */
export function isFolderExpanded(
  expanded: readonly ExpandedFolder[],
  accountId: number,
  key: string,
): boolean {
  return expanded.some(
    (folder) => folder.accountId === accountId && folder.path.toLowerCase() === key,
  );
}
