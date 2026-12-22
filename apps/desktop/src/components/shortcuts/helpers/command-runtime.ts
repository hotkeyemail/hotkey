import { describeTransportError } from "../../../lib/error";
import type { OverlayDialog } from "../../../lib/overlays";
import {
  type ActionBoosts,
  type ActionId,
  accountNumberOf,
  actionCatalog,
  applicable,
  type CommandId,
  type Config,
  type Context,
  effectiveBindings,
  eligibleActions,
  formatBinding,
  metadataChanged,
  missingValue,
  type PaletteAction,
  type PaletteSuggestion,
  type RegisteredMetadata,
  Resolver,
  rankItems,
  type SuggestionStore,
} from "../../../lib/shortcuts";
import { isNavigationCommand, type NavigationCommand } from "./navigation";

/** What a screen registers for a command it owns. */
export type Action = {
  run: () => void;
  unavailable?: string;
  title?: string;
  fallbackShortcut?: CommandId;
};

/** The state of the app that decides what commands are called and whether they can run. */
export type CommandFacts = {
  pathname: string;
  /** The part of the mail screen that last had focus. An open palette does not change it. */
  lastFocus: Extract<Context, "inbox" | "list" | "reader">;
  dialog: OverlayDialog | null;
  /** Whether a message is being written in view. */
  composing: boolean;
  /** The accounts' names, in the person's order. */
  accountNames: readonly string[];
  /** The account the window shows. */
  accountId: number | null;
  config: Config;
  developerTools: { debugBuild: boolean; unavailable: string | undefined };
};

/** The effects a command can ask for. A promise resolves with why it failed, if it did. */
export type CommandPorts = {
  openPalette: () => void;
  openShortcutHelp: () => void;
  closeOverlay: () => void;
  openSettings: () => Promise<void>;
  leaveSettings: () => Promise<void>;
  navigateMail: (id: NavigationCommand) => Promise<string | null>;
  startMessage: () => void;
  checkForUpdates: () => Promise<void>;
  openDeveloperTools: () => Promise<string | null>;
  dismissNotification: () => void;
  /** Replaces the notice, or removes it when given an empty string. */
  report: (notice: string) => void;
  /** Shows the bindings that can finish the sequence, or nothing when there are none. */
  showContinuations: (bindings: readonly string[]) => void;
};

/** What a key press was and where it happened. */
export type KeyPress = {
  /** The key as a binding writes it, or null when no binding can name it. */
  stroke: string | null;
  /** Whether only a modifier went down. */
  modifier: boolean;
  repeat: boolean;
  /** The part of the mail screen that has the key. */
  area: Extract<Context, "list" | "reader"> | null;
  inDialog: boolean;
  /** Whether the key would type into a field. */
  editing: boolean;
  /** Who the key belongs to instead of Hotkey. */
  claimedBy: "handled" | "composition" | "recording" | "menu" | "control" | null;
};

export type CommandDescription = {
  id: ActionId;
  /** The name for the current state, such as "Mark as unread" or an account's name. */
  title: string;
  /** The fixed name, which shortcut help lists. */
  catalogTitle: string;
  /** The command's own keys, or an empty string when it has none. */
  keys: string;
  /** The keys to show beside the command: its own, or those of the command it falls back to. */
  hint: string;
  /** Whether the palette lists the command, even when it cannot run. */
  offered: boolean;
  /** Why the command cannot run now, or undefined when it can. */
  unavailable: string | undefined;
};

export type PaletteRow =
  | { kind: "command"; command: CommandDescription; matchedAlias: string | undefined }
  | { kind: "suggestion"; suggestion: PaletteSuggestion };

export type PaletteSearch = {
  query: string;
  /** The suggestions the palette shows, which can replace the row of a command. */
  suggestions?: readonly PaletteSuggestion[];
  actionBoosts?: ActionBoosts;
};

type Admission =
  | { admitted: true; action: Action | undefined }
  | { admitted: false; reason: string };

export type CommandRuntime = {
  /** Describes a command now. A suggestion shown in the palette can replace its row. */
  describe: (id: ActionId, shown?: readonly PaletteSuggestion[]) => CommandDescription;
  /** The rows the palette shows for a search, best first. */
  paletteRows: (search: PaletteSearch) => PaletteRow[];
  /** Checks a command again and runs it, or reports why it cannot run. */
  run: (id: ActionId) => void;
  /** Closes the palette, runs the suggestion and reports its outcome. */
  runSuggestion: (id: string) => void;
  /** Runs what the key means here. Returns whether the browser must leave the key alone. */
  press: (key: KeyPress) => boolean;
  /** Cancels a sequence that waits for its next key. */
  interrupt: () => void;
  /** Drops what belonged to another screen, dialog, account or configuration. */
  placeChanged: () => void;
  /** Takes over a command for the current screen until the returned function is called. */
  register: (id: ActionId, action: Action) => () => void;
  /** Tells the listener when a registered title or fallback key changes, not a callback. */
  subscribe: (listener: () => void) => () => void;
  /** A number that changes whenever subscribers are told. */
  revision: () => number;
};

type CommandRuntimeOptions = {
  /** Reads the current facts. Every answer calls it again, so none is based on old facts. */
  facts: () => CommandFacts;
  /** Reads the current effects, as the facts are read. */
  ports: () => CommandPorts;
  suggestions: SuggestionStore;
  /** Runs a callback after a delay and returns a function that cancels it. */
  schedule: (callback: () => void, delayMs: number) => () => void;
  /** Whether keys are written the way a Mac shows them. */
  mac: boolean;
};

const alwaysAvailable: ReadonlySet<ActionId> = new Set<ActionId>([
  "checkForUpdates",
  "exitSettings",
  "commands",
  "compose",
  "settings",
  "shortcuts",
]);

function catalogAction(id: ActionId): PaletteAction {
  return actionCatalog.find((action) => action.id === id) ?? missingValue();
}

function paletteContext({ pathname, lastFocus }: CommandFacts): Context {
  return pathname === "/settings" ? "settings" : lastFocus;
}

/** Beside an open draft, the Drafts list keeps its own commands while it has focus. */
function executionContext(action: PaletteAction, facts: CommandFacts): Context {
  const context = paletteContext(facts);
  const draftListAction =
    facts.pathname === "/drafts" && context === "list" && applicable(action, "list");
  return facts.composing && !draftListAction ? "compose" : context;
}

function keyContext({ area, inDialog }: KeyPress, facts: CommandFacts): Context {
  if (facts.dialog !== null || inDialog) {
    return "modal";
  }
  if (facts.pathname === "/drafts" && area === "list") {
    return "list";
  }
  if (facts.composing) {
    return "compose";
  }
  return facts.pathname === "/settings" ? "settings" : (area ?? "inbox");
}

/** The number of the account a command shows, or undefined for any other command. */
function accountNumber(id: ActionId): number | undefined {
  return isNavigationCommand(id) ? accountNumberOf(id) : undefined;
}

function accountTitle(id: ActionId, { accountNames }: CommandFacts): string | undefined {
  const number = accountNumber(id);
  const name = number === undefined ? undefined : accountNames[number - 1];
  return name === undefined ? undefined : `Show ${name}`;
}

function isOffered(
  action: PaletteAction,
  facts: CommandFacts,
  shown: readonly PaletteSuggestion[],
): boolean {
  const { id } = action;
  const number = accountNumber(id);
  return (
    eligibleActions(paletteContext(facts)).some((eligible) => eligible.id === id) &&
    (id !== "openDeveloperTools" || facts.developerTools.debugBuild) &&
    (id !== "send" || !shown.some(({ icon }) => icon === "send")) &&
    (id !== "trash" || !shown.some(({ icon }) => icon === "discard")) &&
    (number === undefined || facts.accountNames[number - 1] !== undefined)
  );
}

function navigationUnavailable(
  id: CommandId,
  { accountNames, accountId }: CommandFacts,
): string | undefined {
  if (id === "inbox") {
    return undefined;
  }
  const number = accountNumberOf(id);
  if (accountId === null && number === undefined && id !== "showAllAccounts") {
    return "No account is connected.";
  }
  if ((id === "switchAccount" || id === "showAllAccounts") && accountNames.length < 2) {
    return "Only one account is connected.";
  }
  if (number !== undefined && accountNames[number - 1] === undefined) {
    return `There is no account ${number}.`;
  }
  return undefined;
}

const SEQUENCE_DELAY_MS = 1000;

type Place = Pick<CommandFacts, "pathname" | "dialog" | "config" | "accountId">;

function samePlace(first: Place, second: Place): boolean {
  return (
    first.pathname === second.pathname &&
    first.dialog === second.dialog &&
    first.config === second.config &&
    first.accountId === second.accountId
  );
}

/** Decides what every command is called, whether it is offered and why it cannot run, and runs it. */
export function createCommandRuntime({
  facts: readFacts,
  ports,
  suggestions: suggestionStore,
  schedule,
  mac,
}: CommandRuntimeOptions): CommandRuntime {
  const registered = new Map<ActionId, Action>();
  const lastMetadata = new Map<ActionId, RegisteredMetadata>();
  const listeners = new Set<() => void>();
  const resolver = new Resolver();
  let cancelPause: (() => void) | undefined;
  let revision = 0;
  let place: Place | undefined;
  let openingDeveloperTools = false;

  function unavailable(action: PaletteAction, facts: CommandFacts): string | undefined {
    const { id } = action;
    if (
      !applicable(action, executionContext(action, facts)) ||
      (id === "commands" && facts.composing && facts.pathname !== "/drafts")
    ) {
      return "This command is not available in the current context.";
    }
    if (id === "openDeveloperTools") {
      return facts.developerTools.unavailable;
    }
    if (action.unavailable) {
      return action.unavailable;
    }
    if (alwaysAvailable.has(id)) {
      return undefined;
    }
    if (isNavigationCommand(id)) {
      return navigationUnavailable(id, facts);
    }
    const owner = registered.get(id);
    return owner ? owner.unavailable : "This command is unavailable in the current view.";
  }

  function keysOf(id: CommandId | undefined, config: Config): string {
    return id === undefined
      ? ""
      : effectiveBindings(config, id)
          .map((binding) => formatBinding(binding, mac))
          .join(" / ");
  }

  function describe(
    action: PaletteAction,
    facts: CommandFacts,
    shown: readonly PaletteSuggestion[],
  ): CommandDescription {
    const { id } = action;
    const owner = registered.get(id);
    const keys = keysOf(action.shortcut, facts.config);
    return {
      id,
      title: accountTitle(id, facts) ?? (owner?.title || action.title),
      catalogTitle: action.title,
      keys,
      hint: keys || keysOf(owner?.fallbackShortcut, facts.config),
      offered: isOffered(action, facts, shown),
      unavailable: unavailable(action, facts),
    };
  }

  function admit(id: ActionId): Admission {
    const reason = unavailable(catalogAction(id), readFacts());
    return reason ? { admitted: false, reason } : { admitted: true, action: registered.get(id) };
  }

  function stopWaiting(): void {
    if (cancelPause) {
      cancelPause();
      cancelPause = undefined;
      ports().showContinuations([]);
    }
  }

  function interrupt(): void {
    resolver.reset();
    stopWaiting();
  }

  function press(key: KeyPress): boolean {
    if (key.claimedBy !== null) {
      interrupt();
      return false;
    }
    if (key.repeat && cancelPause) {
      return true;
    }
    if (key.stroke === null) {
      if (!key.modifier) {
        interrupt();
      }
      return false;
    }
    const facts = readFacts();
    const { command, pending, consumed } = resolver.handle(
      key.stroke,
      {
        context: keyContext(key, facts),
        editing: key.editing,
        repeat: key.repeat,
        singleKeys: facts.config.singleKeys,
      },
      facts.config,
    );
    stopWaiting();
    if (pending?.length) {
      cancelPause = schedule(interrupt, SEQUENCE_DELAY_MS);
      ports().showContinuations(pending);
    }
    if (command) {
      run(command);
    }
    return consumed;
  }

  function placeChanged(): void {
    const next = readFacts();
    if (place && samePlace(place, next)) {
      return;
    }
    place = next;
    interrupt();
    ports().report("");
  }

  function closeOverlay(): void {
    ports().closeOverlay();
    placeChanged();
  }

  async function reportFailure(outcome: Promise<string | null> | Promise<void>): Promise<void> {
    try {
      const failure = await outcome;
      if (failure) {
        ports().report(failure);
      }
    } catch {
      ports().report(describeTransportError());
    }
  }

  async function openDeveloperTools(): Promise<void> {
    if (openingDeveloperTools) {
      return;
    }
    openingDeveloperTools = true;
    try {
      const failure = await ports().openDeveloperTools();
      if (failure) {
        ports().report(failure);
      } else {
        closeOverlay();
      }
    } catch {
      ports().report(describeTransportError());
    } finally {
      openingDeveloperTools = false;
    }
  }

  function perform(id: ActionId, action: Action | undefined): void {
    if (isNavigationCommand(id)) {
      closeOverlay();
      void reportFailure(ports().navigateMail(id));
      return;
    }
    switch (id) {
      case "checkForUpdates":
        closeOverlay();
        void reportFailure(ports().checkForUpdates());
        return;
      case "openDeveloperTools":
        void openDeveloperTools();
        return;
      case "dismissToast":
        ports().dismissNotification();
        return;
      case "commands":
        ports().openPalette();
        return;
      case "shortcuts":
        ports().openShortcutHelp();
        return;
      case "compose":
        ports().startMessage();
        return;
      case "settings":
        closeOverlay();
        void reportFailure(ports().openSettings());
        return;
      case "exitSettings":
        void reportFailure(ports().leaveSettings());
        return;
      case "toggleSidebar":
      case "listTop":
      case "moveToFolder":
      case "createFolder":
      case "createSubfolder":
      case "renameFolder":
      case "deleteFolder":
      case "search":
      case "next":
      case "previous":
      case "first":
      case "last":
      case "toggleSelect":
      case "extendNext":
      case "extendPrevious":
      case "selectAll":
      case "reply":
      case "replyAll":
      case "forward":
      case "star":
      case "archive":
      case "trash":
      case "spam":
      case "remind":
      case "toggleRead":
      case "markRead":
      case "markUnread":
      case "undo":
      case "send":
      case "syncNow":
      case "toggleDownloads":
      case "toggleBold":
      case "toggleItalic":
      case "insertLink":
      case "toggleInlineCode":
      case "toggleBulletedList":
      case "toggleNumberedList":
      case "toggleQuote":
      case "indentListItem":
      case "outdentListItem":
        action?.run();
        return;
      default:
        id satisfies never;
    }
  }

  function run(id: ActionId): void {
    if (id === "dismissToast") {
      perform(id, undefined);
      return;
    }
    const admission = admit(id);
    if (!admission.admitted) {
      ports().report(admission.reason);
      return;
    }
    ports().report("");
    const { opensPalettePage } = catalogAction(id);
    if (readFacts().dialog === "palette" && !opensPalettePage && id !== "openDeveloperTools") {
      closeOverlay();
    }
    perform(id, admission.action);
  }

  async function runSuggestion(id: string): Promise<void> {
    if (!suggestionStore.snapshot().some((suggestion) => suggestion.id === id)) {
      return;
    }
    ports().report("");
    closeOverlay();
    try {
      ports().report((await suggestionStore.run(id)) ?? "");
    } catch {
      ports().report("That could not be completed.");
    }
  }

  return {
    run,
    runSuggestion: (id) => {
      void runSuggestion(id);
    },
    press,
    interrupt,
    placeChanged,
    describe: (id, shown = []) => describe(catalogAction(id), readFacts(), shown),
    paletteRows: ({ query, suggestions = [], actionBoosts }) => {
      const facts = readFacts();
      const descriptions = new Map(
        actionCatalog.map((action) => [action.id, describe(action, facts, suggestions)]),
      );
      const described = (id: ActionId) => descriptions.get(id) ?? missingValue();
      return rankItems({
        context: paletteContext(facts),
        query,
        suggestions,
        actionBoosts,
        titles: Object.fromEntries([...descriptions].map(([id, { title }]) => [id, title])),
        offered: ({ id }) => described(id).offered,
        unavailable: (id) => described(id).unavailable,
      }).map((item) =>
        item.kind === "suggestion"
          ? item
          : {
              kind: "command",
              command: described(item.action.id),
              matchedAlias: item.action.matchedAlias,
            },
      );
    },
    register: (id, action) => {
      registered.set(id, action);
      const metadata = { title: action.title, fallbackShortcut: action.fallbackShortcut };
      if (metadataChanged(lastMetadata.get(id), metadata)) {
        lastMetadata.set(id, metadata);
        revision += 1;
        for (const listener of listeners) {
          listener();
        }
      }
      return () => {
        if (registered.get(id) === action) {
          registered.delete(id);
        }
      };
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    revision: () => revision,
  };
}
