import type {
  ShortcutCommandId,
  ShortcutConfig_Serialize as ShortcutConfig,
  ShortcutPreset,
} from "../tauri/generated/bindings";

/** UI commands and keyboard policy. This catalog is not an engine IPC registry. */
export type CommandId = ShortcutCommandId;
export type Preset = ShortcutPreset;
export type Config = ShortcutConfig;
export type { ShortcutConfig };
export type Context = "global" | "inbox" | "list" | "reader" | "compose" | "modal" | "settings";
export type Command = {
  id: CommandId;
  title: string;
  aliases?: string[];
  contexts: Context[];
  repeat: boolean;
  allowInInput?: boolean;
  unavailable?: string;
  /** Commands the palette leaves out: editor-local ones, and ones another palette row covers. */
  hideFromPalette?: boolean;
};

/** Formatting commands act on the focused composer editor and only resolve while composing. */
function composerFormatting(id: CommandId, title: string): Command {
  return {
    id,
    title,
    contexts: ["compose"],
    repeat: false,
    allowInInput: true,
    hideFromPalette: true,
  };
}
/** Show the first to the ninth account in the person's order. */
export const accountCommandIds = [
  "showAccount1",
  "showAccount2",
  "showAccount3",
  "showAccount4",
  "showAccount5",
  "showAccount6",
  "showAccount7",
  "showAccount8",
  "showAccount9",
] as const satisfies readonly CommandId[];

const accountCommands: Command[] = accountCommandIds.map((id, index) => ({
  id,
  title: `Show account ${index + 1}`,
  aliases: ["account", "switch account"],
  contexts: ["global"],
  repeat: false,
}));

function isAccountCommand(id: CommandId): boolean {
  return id === "showAllAccounts" || accountNumberOf(id) !== undefined;
}

/** The account number a command shows, 1 to 9, or `undefined` for any other command. */
export function accountNumberOf(id: CommandId): number | undefined {
  const index = (accountCommandIds as readonly CommandId[]).indexOf(id);
  return index === -1 ? undefined : index + 1;
}

export const catalog: Command[] = [
  { id: "toggleSidebar", title: "Toggle sidebar", contexts: ["global"], repeat: false },
  {
    id: "exitSettings",
    title: "Exit settings",
    contexts: ["settings"],
    repeat: false,
    allowInInput: true,
  },
  { id: "listTop", title: "Go to top of current mail list", contexts: ["inbox"], repeat: false },
  {
    id: "commands",
    title: "Command menu",
    contexts: ["global", "compose"],
    repeat: false,
    allowInInput: true,
  },
  { id: "compose", title: "New message", contexts: ["global"], repeat: false },
  {
    id: "settings",
    title: "Open settings",
    contexts: ["global"],
    repeat: false,
    allowInInput: true,
  },
  {
    id: "shortcuts",
    title: "Show shortcuts",
    aliases: ["keyboard", "help"],
    contexts: ["global"],
    repeat: false,
  },
  { id: "inbox", title: "Go to inbox", contexts: ["global"], repeat: false },
  { id: "goStarred", title: "Go to starred", contexts: ["global"], repeat: false },
  { id: "goSent", title: "Go to sent", contexts: ["global"], repeat: false },
  { id: "goDrafts", title: "Go to drafts", contexts: ["global"], repeat: false },
  { id: "goTrash", title: "Go to trash", contexts: ["global"], repeat: false },
  { id: "goSpam", title: "Go to spam", aliases: ["junk"], contexts: ["global"], repeat: false },
  {
    id: "goReminders",
    title: "Go to Remind Me",
    aliases: ["reminders", "snoozed", "later"],
    contexts: ["global"],
    repeat: false,
  },
  {
    id: "switchAccount",
    title: "Switch account",
    aliases: ["next account"],
    contexts: ["global"],
    repeat: false,
  },
  {
    id: "showAllAccounts",
    title: "Show all accounts",
    aliases: ["all inboxes", "every account"],
    contexts: ["global"],
    repeat: false,
  },
  ...accountCommands,
  {
    id: "moveToFolder",
    title: "Move to folder",
    aliases: ["folder", "move", "label"],
    contexts: ["inbox"],
    repeat: false,
  },
  {
    id: "search",
    title: "Search mail",
    aliases: ["find", "filter"],
    contexts: ["inbox"],
    repeat: false,
  },
  { id: "next", title: "Next message", contexts: ["inbox"], repeat: true },
  { id: "previous", title: "Previous message", contexts: ["inbox"], repeat: true },
  { id: "first", title: "First message", contexts: ["list"], repeat: true },
  { id: "last", title: "Last message", contexts: ["list"], repeat: true },
  {
    id: "toggleSelect",
    title: "Select several conversations",
    aliases: ["select", "multiple", "bulk"],
    contexts: ["inbox"],
    repeat: false,
  },
  {
    id: "extendNext",
    title: "Extend selection to next",
    contexts: ["inbox"],
    repeat: true,
    hideFromPalette: true,
  },
  {
    id: "extendPrevious",
    title: "Extend selection to previous",
    contexts: ["inbox"],
    repeat: true,
    hideFromPalette: true,
  },
  {
    id: "selectAll",
    title: "Select all conversations",
    aliases: ["select every"],
    contexts: ["list"],
    repeat: false,
  },
  { id: "reply", title: "Reply", contexts: ["inbox"], repeat: false },
  { id: "replyAll", title: "Reply all", contexts: ["reader"], repeat: false },
  { id: "forward", title: "Forward", contexts: ["inbox"], repeat: false },
  { id: "star", title: "Toggle star", contexts: ["inbox"], repeat: false },
  { id: "archive", title: "Mark done", aliases: ["Archive"], contexts: ["inbox"], repeat: false },
  { id: "trash", title: "Move to trash", aliases: ["delete"], contexts: ["inbox"], repeat: false },
  {
    id: "spam",
    title: "Report spam or not spam",
    aliases: ["junk", "not spam"],
    contexts: ["inbox"],
    repeat: false,
  },
  {
    id: "remind",
    title: "Remind me",
    aliases: ["remind later", "snooze", "later"],
    contexts: ["inbox"],
    repeat: false,
  },
  {
    id: "toggleRead",
    title: "Mark read or unread",
    aliases: ["toggle read"],
    contexts: ["inbox"],
    repeat: false,
  },
  {
    id: "markRead",
    title: "Mark as read",
    contexts: ["inbox"],
    repeat: false,
    hideFromPalette: true,
  },
  {
    id: "markUnread",
    title: "Mark as unread",
    contexts: ["inbox"],
    repeat: false,
    hideFromPalette: true,
  },
  { id: "undo", title: "Undo last change", contexts: ["inbox"], repeat: false },
  {
    id: "dismissToast",
    title: "Dismiss notification",
    contexts: ["global"],
    repeat: false,
    hideFromPalette: true,
  },
  {
    id: "syncNow",
    title: "Check for new mail",
    aliases: ["sync", "refresh", "fetch"],
    contexts: ["global"],
    repeat: false,
  },
  {
    id: "toggleDownloads",
    title: "Pause or resume downloading",
    aliases: ["pause", "resume", "downloads"],
    contexts: ["global"],
    repeat: false,
  },
  {
    id: "send",
    title: "Send message",
    contexts: ["compose"],
    repeat: false,
    allowInInput: true,
  },
  composerFormatting("toggleBold", "Bold"),
  composerFormatting("toggleItalic", "Italic"),
  composerFormatting("insertLink", "Link"),
  composerFormatting("toggleInlineCode", "Inline code"),
  composerFormatting("toggleBulletedList", "Bulleted list"),
  composerFormatting("toggleNumberedList", "Numbered list"),
  composerFormatting("toggleQuote", "Block quote"),
  composerFormatting("indentListItem", "Indent list item"),
  composerFormatting("outdentListItem", "Outdent list item"),
];
/** Desktop actions may be discoverable without entering the persisted shortcut schema. */
export type FolderAction = "createSubfolder" | "renameFolder" | "deleteFolder";
export type ActionId =
  | CommandId
  | FolderAction
  | "createFolder"
  | "openDeveloperTools"
  | "checkForUpdates";
export type PaletteAction = Omit<Command, "id"> & {
  id: ActionId;
  shortcut?: CommandId;
  opensPalettePage?: boolean;
};
export const actionCatalog: PaletteAction[] = [
  { id: "checkForUpdates", title: "Check for updates", contexts: ["global"], repeat: false },
  ...catalog.map((command) => ({
    ...command,
    shortcut: command.id,
    opensPalettePage: command.id === "moveToFolder",
  })),
  {
    id: "createFolder",
    title: "New folder",
    aliases: ["create folder"],
    contexts: ["inbox"],
    repeat: false,
    opensPalettePage: true,
  },
  {
    id: "createSubfolder",
    title: "New subfolder",
    aliases: ["create subfolder"],
    contexts: ["inbox"],
    repeat: false,
    opensPalettePage: true,
  },
  {
    id: "renameFolder",
    title: "Rename folder",
    contexts: ["inbox"],
    repeat: false,
    opensPalettePage: true,
  },
  {
    id: "deleteFolder",
    title: "Delete folder",
    contexts: ["inbox"],
    repeat: false,
    opensPalettePage: true,
  },
  {
    id: "openDeveloperTools",
    title: "Open developer tools",
    aliases: ["devtools", "inspector", "console"],
    contexts: ["global"],
    repeat: false,
  },
];

export const presets: Preset[] = ["superhuman", "gmail", "outlook"];
const common: Partial<Record<CommandId, string[]>> = {
  exitSettings: ["Escape"],
  commands: ["Mod+k"],
  toggleSidebar: ["Mod+s"],
  settings: ["Mod+,"],
  shortcuts: ["?"],
  first: ["Home"],
  last: ["End"],
  toggleSelect: ["x"],
  extendNext: ["Shift+j", "Shift+ArrowDown"],
  extendPrevious: ["Shift+k", "Shift+ArrowUp"],
  selectAll: ["Mod+a"],
  send: ["Mod+Enter"],
  syncNow: ["Mod+Shift+s"],
  switchAccount: ["Mod+Shift+o"],
  // Physical digit keys: Option+digit types symbols on a Mac, so these never resolve in text.
  showAllAccounts: ["Alt+0"],
  showAccount1: ["Alt+1"],
  showAccount2: ["Alt+2"],
  showAccount3: ["Alt+3"],
  showAccount4: ["Alt+4"],
  showAccount5: ["Alt+5"],
  showAccount6: ["Alt+6"],
  showAccount7: ["Alt+7"],
  showAccount8: ["Alt+8"],
  showAccount9: ["Alt+9"],
  // Bulleted lists, numbered lists and quotes ship unbound: Shift+digit is encoded as
  // the produced character, which differs between keyboard layouts. Users can still
  // bind them in settings.
  toggleBold: ["Mod+b"],
  toggleItalic: ["Mod+i"],
  insertLink: ["Mod+Shift+k"],
  toggleInlineCode: ["Mod+e"],
  indentListItem: ["Mod+]"],
  outdentListItem: ["Mod+["],
};
// Sources and deliberate Hotkey adaptations are recorded in docs/shortcut-system.md.
export const presetBindings: Record<Preset, Partial<Record<CommandId, string[]>>> = {
  superhuman: {
    ...common,
    listTop: ["g g"],
    compose: ["c"],
    inbox: ["g i"],
    goStarred: ["g s"],
    goSent: ["g t"],
    goDrafts: ["g d"],
    goTrash: ["g #"],
    goSpam: ["g !"],
    goReminders: ["g h"],
    moveToFolder: ["v"],
    search: ["/"],
    next: ["j", "ArrowDown"],
    previous: ["k", "ArrowUp"],
    reply: ["r"],
    replyAll: ["Enter"],
    forward: ["f"],
    star: ["s"],
    archive: ["e"],
    trash: ["#"],
    spam: ["!"],
    toggleRead: ["u"],
    remind: ["h"],
    undo: ["z"],
    dismissToast: ["d"],
  },
  gmail: {
    ...common,
    compose: ["c"],
    inbox: ["g i"],
    goStarred: ["g s"],
    goSent: ["g t"],
    goDrafts: ["g d"],
    goTrash: ["g #"],
    goSpam: ["g !"],
    moveToFolder: ["v"],
    search: ["/"],
    next: ["j", "ArrowDown"],
    previous: ["k", "ArrowUp"],
    reply: ["r"],
    replyAll: ["a"],
    forward: ["f"],
    star: ["s"],
    archive: ["e"],
    trash: ["#"],
    spam: ["!"],
    markRead: ["Shift+i"],
    markUnread: ["Shift+u"],
    undo: ["z"],
    dismissToast: ["d"],
  },
  outlook: {
    ...common,
    compose: ["Mod+n"],
    inbox: [],
    goStarred: [],
    goSent: [],
    goDrafts: [],
    goTrash: [],
    goSpam: [],
    moveToFolder: [],
    search: [],
    next: ["Ctrl+]", "ArrowDown"],
    previous: ["Ctrl+[", "ArrowUp"],
    reply: ["Mod+r"],
    replyAll: ["Mod+Shift+r"],
    forward: ["Mod+j"],
    star: [],
    archive: ["Ctrl+e"],
    trash: ["Backspace", "Delete"],
    markRead: ["Mod+t"],
    markUnread: ["Mod+Shift+t"],
    undo: ["Mod+z"],
    dismissToast: ["Mod+d"],
  },
};
export const defaults: ShortcutConfig = {
  version: 1,
  preset: "superhuman",
  singleKeys: true,
  overrides: { superhuman: {}, gmail: {}, outlook: {} },
};
/** Defaults added after people could already have saved their key for another command. */
const yieldingDefaults: ReadonlySet<CommandId> = new Set<CommandId>(["dismissToast"]);

function sharesSequence(left: string, right: string): boolean {
  return left === right || left.startsWith(`${right} `) || right.startsWith(`${left} `);
}

export function effectiveBindings(config: ShortcutConfig, id: CommandId): string[] {
  const overrides = config.overrides[config.preset];
  const saved = overrides[id];
  if (saved) {
    return saved;
  }
  const preset = presetBindings[config.preset][id] ?? [];
  if (!yieldingDefaults.has(id)) {
    return preset;
  }
  const claimed = Object.values(overrides).flatMap((bindings) => bindings ?? []);
  return preset.filter((binding) => !claimed.some((other) => sharesSequence(binding, other)));
}

const namedKeys = new Set([
  "ArrowDown",
  "ArrowUp",
  "ArrowLeft",
  "ArrowRight",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "Enter",
  "Delete",
  "Backspace",
  "Tab",
  "Escape",
  "Space",
]);
// Native navigation stays local even when a command also has workspace-wide bindings.
const listNavigationKeys = new Set([
  "ArrowDown",
  "ArrowUp",
  "ArrowLeft",
  "ArrowRight",
  "Home",
  "End",
  "PageDown",
  "PageUp",
]);
function isSelectionExtension(command: Command, stroke: string): boolean {
  return (
    (command.id === "extendNext" || command.id === "extendPrevious") &&
    stroke.startsWith("Shift+") &&
    stroke.split("+").length === 2
  );
}
function isMessageNavigation(command: Command): boolean {
  return (
    command.id === "next" ||
    command.id === "previous" ||
    command.id === "extendNext" ||
    command.id === "extendPrevious"
  );
}
const modifiers = ["Mod", "Ctrl", "Alt", "Shift"];
export function validStroke(stroke: string): boolean {
  const parts = stroke.split("+");
  const key = parts.pop() ?? "";
  return (
    (namedKeys.has(key) ||
      /^F(?:[1-9]|1[0-2])$/.test(key) ||
      (Array.from(key).length === 1 && !/[\s+]/.test(key) && key === key.toLowerCase())) &&
    parts.every(
      (part, index) =>
        modifiers.includes(part) &&
        (index === 0 || modifiers.indexOf(parts[index - 1]) < modifiers.indexOf(part)),
    ) &&
    !(parts.includes("Mod") && parts.includes("Ctrl"))
  );
}
export function validBinding(binding: string): boolean {
  const strokes = binding.split(" ");
  return (
    binding.length <= 100 &&
    strokes.length >= 1 &&
    strokes.length <= 4 &&
    strokes.every(validStroke)
  );
}
function contextsOverlap(left: Context[], right: Context[]): boolean {
  return left.some((a) =>
    right.some(
      (b) =>
        a === b ||
        a === "global" ||
        b === "global" ||
        (a === "inbox" && (b === "reader" || b === "list")) ||
        (b === "inbox" && (a === "reader" || a === "list")),
    ),
  );
}
export function conflictsFor(
  config: ShortcutConfig,
  commandId: CommandId,
  binding: string,
): CommandId[] {
  const command = catalog.find((item) => item.id === commandId);
  if (!command) {
    return [];
  }
  return catalog
    .filter(
      (other) =>
        other.id !== commandId &&
        contextsOverlap(command.contexts, other.contexts) &&
        effectiveBindings(config, other.id).some((existing) => sharesSequence(existing, binding)),
    )
    .map((other) => other.id);
}
export function bindingProblem(binding: string, command: Command): string | null {
  if (!validBinding(binding)) {
    return "Use a valid key combination or sequence (up to four steps).";
  }
  if (binding === "Escape" && command.id === "exitSettings") {
    return null;
  }
  // Sidebar toggle never resolves in editable fields, preserving native editor actions.
  if (binding === "Mod+s" && command.id === "toggleSidebar") {
    return null;
  }
  if (binding === "Mod+n" && command.id === "compose") {
    return null;
  }
  if (binding === "Backspace" && command.id === "trash") {
    return null;
  }
  if (binding === "Ctrl+e" && command.id === "archive") {
    return null;
  }
  // Outlook for Mac. Inbox commands never resolve in editable fields, so native
  // text undo stays intact; the desktop window has no tabs for Command+T to open.
  if (binding === "Mod+t" && command.id === "markRead") {
    return null;
  }
  if (binding === "Mod+z" && command.id === "undo") {
    return null;
  }
  if (binding === "Mod+a" && command.id === "selectAll") {
    return null;
  }
  // The composer is a CodeMirror editor with no native rich-text formatting, and the
  // resolver prevents the default action, so the WebKit bold/italic shortcuts cannot fire.
  if (binding === "Mod+b" && command.id === "toggleBold") {
    return null;
  }
  if (binding === "Mod+i" && command.id === "toggleItalic") {
    return null;
  }
  // Account numbers use the physical digit key (see `eventStroke`) and never resolve in
  // editable fields, where Option+digit types a symbol.
  if (/^Alt\+[0-9]$/.test(binding) && isAccountCommand(command.id)) {
    return null;
  }
  for (const stroke of binding.split(" ")) {
    const key = stroke.split("+").at(-1) ?? missingValue();
    if (["Tab", "Escape", "Space", "Backspace"].includes(key)) {
      return "This key is reserved for native editing or focus navigation.";
    }
    if (
      listNavigationKeys.has(key) &&
      ((stroke.includes("+") && !isSelectionExtension(command, stroke)) ||
        (!isMessageNavigation(command) &&
          (command.contexts.length !== 1 || command.contexts[0] !== "list")))
    ) {
      return "Navigation keys are reserved outside the message list.";
    }
    if (key === "Enter" && !stroke.includes("+") && !command.contexts.includes("reader")) {
      return "Enter is reserved for native control activation outside the reader.";
    }
    if (
      /^(?:Mod|Ctrl)(?:\+Shift)?\+[acvxyzbiu]$/.test(stroke) ||
      /^(?:Mod|Ctrl)\+[qwhmntlp]$/.test(stroke) ||
      /^Ctrl\+[aebfnpkudhtvwy]$/.test(stroke) ||
      /^(?:Mod|Ctrl)\+Space$/.test(stroke) ||
      stroke === "Alt+F4"
    ) {
      return "This combination is reserved for native editing or the operating system.";
    }
    if (stroke.startsWith("Alt+")) {
      return "Option/Alt combinations are reserved for text input in this version.";
    }
  }
  return null;
}
export function validateBindings(config: ShortcutConfig): string[] {
  const issues: string[] = [];
  const bindings = catalog.flatMap((command) =>
    effectiveBindings(config, command.id).map((binding) => ({ command, binding })),
  );
  for (const { command, binding } of bindings) {
    const issue = bindingProblem(binding, command);
    if (issue) {
      issues.push(`${command.title}: ${issue}`);
    }
  }
  for (let firstIndex = 0; firstIndex < bindings.length; firstIndex++) {
    for (let secondIndex = firstIndex + 1; secondIndex < bindings.length; secondIndex++) {
      const first = bindings[firstIndex];
      const second = bindings[secondIndex];
      const shareContext = contextsOverlap(first.command.contexts, second.command.contexts);
      if (shareContext && sharesSequence(first.binding, second.binding)) {
        issues.push(
          `${first.command.title} conflicts with ${second.command.title}: ${first.binding} / ${second.binding}`,
        );
      }
    }
  }
  return issues;
}
/** Browser policy and conflicts are evaluated for every stored preset. */
export function configurationIssues(config: Config): string[] {
  return presets.flatMap((preset) =>
    validateBindings({ ...config, preset }).map((issue) => `${preset}: ${issue}`),
  );
}

type KeyEvent = Pick<
  KeyboardEvent,
  "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey" | "isComposing"
> & { code?: string } & { getModifierState?: (key: string) => boolean };
/** Character identity follows the active layout. Shift punctuation is represented by its produced character. */
export function eventStroke(event: KeyEvent, mac: boolean): string | null {
  if (
    event.isComposing ||
    event.getModifierState?.("AltGraph") ||
    ["Dead", "Unidentified", "Process", "Meta", "Control", "Alt", "Shift"].includes(event.key)
  ) {
    return null;
  }
  let key = event.key;
  if (key === " ") {
    key = "Space";
  } else if (key.length === 1) {
    key = key.toLowerCase();
  }
  const parts: string[] = [];
  if (mac ? event.metaKey : event.ctrlKey) {
    parts.push("Mod");
  }
  if (mac && event.ctrlKey) {
    parts.push("Ctrl");
  }
  if (!mac && event.metaKey) {
    return null;
  }
  if (event.altKey) {
    // Only Option or Alt with a digit, read from the physical key because the layout types a
    // symbol. Every other Option combination stays with text input.
    const digit = /^Digit([0-9])$/.exec(event.code ?? "")?.[1];
    const bare = !event.metaKey && !event.ctrlKey && !event.shiftKey;
    return digit !== undefined && bare ? `Alt+${digit}` : null;
  }
  if (event.shiftKey && (event.key.length !== 1 || /\p{L}/u.test(event.key))) {
    parts.push("Shift");
  }
  parts.push(key);
  const stroke = parts.join("+");
  return validStroke(stroke) ? stroke : null;
}
export const isMac = () => /Mac|iPhone|iPad/.test(navigator.platform);

export function formatBinding(binding: string, mac = true): string {
  const labels: Record<string, string> = {
    Mod: mac ? "⌘" : "Ctrl",
    Ctrl: "Ctrl",
    Shift: "Shift",
    Alt: mac ? "Option" : "Alt",
    ArrowDown: "↓",
    ArrowUp: "↑",
    ArrowLeft: "←",
    ArrowRight: "→",
  };
  return binding
    .split(" ")
    .map((stroke) =>
      stroke
        .split("+")
        .map((part) => labels[part] ?? (part.length === 1 ? part.toUpperCase() : part))
        .join(" + "),
    )
    .join(" then ");
}
export type ResolveState = {
  context: Context;
  editing: boolean;
  repeat: boolean;
  singleKeys: boolean;
};
export type Resolution = { command?: CommandId; pending?: string[]; consumed: boolean };
export function applicable(command: Pick<Command, "contexts">, context: Context): boolean {
  if (context === "modal" || context === "compose") {
    return command.contexts.includes(context);
  }
  return (
    command.contexts.includes("global") ||
    command.contexts.includes(context) ||
    ((context === "list" || context === "reader") && command.contexts.includes("inbox"))
  );
}
export class Resolver {
  private prefix = "";
  reset(): void {
    this.prefix = "";
  }
  handle(stroke: string, state: ResolveState, config: ShortcutConfig): Resolution {
    if (stroke === "Escape" && this.prefix) {
      this.reset();
      return { consumed: true };
    }
    if (!validStroke(stroke)) {
      this.reset();
      return { consumed: false };
    }
    const candidates = catalog
      .filter(
        (command) => applicable(command, state.context) && (!state.editing || command.allowInInput),
      )
      .flatMap((command) =>
        effectiveBindings(config, command.id)
          .filter((binding) => {
            const strokes = binding.split(" ");
            const own = effectiveBindings(config, command.id);
            const conflict =
              conflictsFor(config, command.id, binding).length > 0 ||
              own.filter((other) => other === binding).length > 1 ||
              own.some(
                (other) =>
                  other !== binding &&
                  (other.startsWith(`${binding} `) || binding.startsWith(`${other} `)),
              );
            return (
              // Arrows/Home/End retain native behavior outside list focus, including
              // when used in a custom message-navigation sequence.
              (state.context === "list" ||
                !strokes.some((step) => listNavigationKeys.has(step.split("+").at(-1) ?? ""))) &&
              !conflict &&
              !bindingProblem(binding, command) &&
              (!state.editing ||
                (command.id === "exitSettings" && binding === "Escape") ||
                strokes.every((step) => step.includes("Mod+") || step.includes("Ctrl+"))) &&
              (state.singleKeys ||
                strokes.every(
                  (step) =>
                    step.includes("Mod+") ||
                    step.includes("Ctrl+") ||
                    /^Alt\+[0-9]$/.test(step) ||
                    (step.split("+").at(-1) ?? missingValue()).length > 1,
                ))
            );
          })
          .map((binding) => ({ command, binding })),
      );
    const resolve = (binding: string): Resolution | null => {
      const exact = candidates.find((item) => item.binding === binding);
      if (exact) {
        this.reset();
        return {
          consumed: true,
          command: !state.repeat || exact.command.repeat ? exact.command.id : undefined,
        };
      }
      const pending = candidates
        .filter((item) => item.binding.startsWith(`${binding} `))
        .map((item) => item.binding);
      if (pending.length && !state.repeat) {
        this.prefix = binding;
        return { consumed: true, pending };
      }
      return null;
    };
    if (this.prefix) {
      // A repeated prefix key must not advance a sequence (e.g. held g in g g).
      if (state.repeat) {
        return { consumed: true };
      }
      const continued = resolve(`${this.prefix} ${stroke}`);
      if (continued) {
        return continued;
      }
      this.reset();
    }
    return resolve(stroke) ?? { consumed: false };
  }
}

export function missingValue(): never {
  throw new Error("Required value is missing; internal invariant violated.");
}
