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
  rankItems,
} from "../../../lib/shortcuts";
import { isNavigationCommand } from "./navigation";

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
  /** Whether a message is being written in view. */
  composing: boolean;
  /** The accounts' names, in the person's order. */
  accountNames: readonly string[];
  /** Whether the window shows an account. */
  accountConnected: boolean;
  config: Config;
  developerTools: { debugBuild: boolean; unavailable: string | undefined };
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

export type Admission =
  | {
      admitted: true;
      /** What the current screen registered, or undefined for a command no screen owns. */
      action: Action | undefined;
    }
  | { admitted: false; reason: string };

export type CommandRuntime = {
  /** Describes a command now. A suggestion shown in the palette can replace its row. */
  describe: (id: ActionId, shown?: readonly PaletteSuggestion[]) => CommandDescription;
  /** The rows the palette shows for a search, best first. */
  paletteRows: (search: PaletteSearch) => PaletteRow[];
  /** Checks a command again just before it runs. */
  admit: (id: ActionId) => Admission;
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
  { accountNames, accountConnected }: CommandFacts,
): string | undefined {
  if (id === "inbox") {
    return undefined;
  }
  const number = accountNumberOf(id);
  if (!accountConnected && number === undefined && id !== "showAllAccounts") {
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

/** Decides what every command is called, whether it is offered and why it cannot run. */
export function createCommandRuntime({
  facts: readFacts,
  mac,
}: CommandRuntimeOptions): CommandRuntime {
  const registered = new Map<ActionId, Action>();
  const lastMetadata = new Map<ActionId, RegisteredMetadata>();
  const listeners = new Set<() => void>();
  let revision = 0;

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

  return {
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
    admit: (id) => {
      const reason = unavailable(catalogAction(id), readFacts());
      return reason ? { admitted: false, reason } : { admitted: true, action: registered.get(id) };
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
