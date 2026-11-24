import { Button } from "@hotkey/ui";
import { CloseIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi, useLocation, useNavigate } from "@tanstack/react-router";
import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useReducer,
  useRef,
  useState,
} from "react";
import { resolveScope } from "../../lib/account-scope";
import { useDeveloperToolsUnavailableReason } from "../../lib/developer-tools";
import {
  DesktopTransportError,
  describeDeveloperError,
  describeError,
  describeTransportError,
} from "../../lib/error";
import { useAccounts } from "../../lib/mail";
import {
  type ActionId,
  actionCatalog,
  applicable,
  type CommandId,
  type Config,
  type Context,
  configurationIssues,
  defaults,
  effectiveBindings,
  eventStroke,
  formatBinding,
  Resolver,
} from "../../lib/shortcuts/core";
import type { PaletteSuggestion } from "../../lib/shortcuts/palette";
import { metadataChanged, type RegisteredMetadata } from "../../lib/shortcuts/registration";
import {
  type ShortcutOverrideRemoval,
  shortcutConfigQuery,
  useSaveShortcuts,
} from "../../lib/shortcuts/storage";
import { commands } from "../../lib/tauri/generated/bindings";
import { resolveAccountId, useViewedAccount } from "../../lib/viewed-account";
import { useComposerControls } from "../composer/provider";
import { useUiPreferences } from "../ui-preferences";
import { isNavigationCommand, useMailNavigation } from "./navigation";

const appRoute = getRouteApi("/_app");

export type RegisteredSuggestion = PaletteSuggestion & { run: () => Promise<string> };
type Action = {
  run: () => void;
  unavailable?: string;
  title?: string;
  fallbackShortcut?: CommandId;
};
type Shortcuts = {
  config: Config;
  issues: string[];
  pending: string[];
  save: (
    config: Config,
    baseline: Config,
    removals?: ShortcutOverrideRemoval[],
  ) => Promise<Config | null>;
  label: (id: CommandId) => string;
  title: (id: ActionId) => string | undefined;
  hint: (id: ActionId) => string;
  execute: (id: ActionId) => void;
  context: Context;
  notice: string;
  unavailable: (id: ActionId) => string | undefined;
  register: (id: CommandId, action: Action) => () => void;
  suggestions: readonly PaletteSuggestion[];
  registerSuggestions: (suggestions: RegisteredSuggestion[]) => () => void;
  runSuggestion: (id: string) => void;
};
const ShortcutContext = createContext<Shortcuts | null>(null);
export const isMac = () => /Mac|iPhone|iPad/.test(navigator.platform);
export function ShortcutsProvider({ children }: { children: ReactNode }) {
  const ui = useUiPreferences();
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const storedShortcuts = useQuery(shortcutConfigQuery);
  const search = appRoute.useSearch();
  const viewedAccountId = useViewedAccount();
  const accountIds = accounts.map((account) => account.id);
  const scope = resolveScope(accountIds, ui.stored.values.lastViewedAccountId);
  const namedAccountId = accountIds.includes(search.account ?? -1) ? search.account : undefined;
  const accountId =
    resolveAccountId(
      accountIds,
      namedAccountId ?? (scope.kind === "account" ? scope.accountId : undefined),
      viewedAccountId,
    ) ?? null;
  const navigate = useNavigate();
  const navigation = useMailNavigation(accountId);
  const location = useLocation();
  // The active configuration is what Rust has acknowledged; editors keep their own buffer.
  const config: Config = storedShortcuts.data?.config ?? defaults;
  const [issues, setIssues] = useState<string[]>(() => {
    if (storedShortcuts.error) {
      const loadError = describeError(storedShortcuts.error);
      return [`${loadError} Defaults are active; saving will replace the stored configuration.`];
    }
    return configurationIssues(config);
  });
  const [pending, setPending] = useState<string[]>([]);
  const [notice, setNotice] = useState("");
  const actions = useRef(new Map<CommandId, Action>());
  const registeredMetadata = useRef(new Map<CommandId, RegisteredMetadata>());
  const suggestionList = useRef<RegisteredSuggestion[]>([]);
  const suggestionSignature = useRef("");
  const [, refreshRegistered] = useReducer((count: number) => count + 1, 0);
  const resolver = useRef(new Resolver());
  const saving = useRef(false);
  const saveShortcuts = useSaveShortcuts();
  const openingDeveloperTools = useRef(false);
  const cancelSequence = useRef<() => void>(() => {});
  const [paletteContext, setPaletteContext] = useState<Context>("inbox");
  const developerToolsReason = useDeveloperToolsUnavailableReason();
  useEffect(() => {
    const rememberContext = (event: FocusEvent) => {
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest("dialog")) {
        return;
      }
      const nextContext = keyboardContext(target, null, location.pathname);
      // Toolbar/sidebar focus must not erase the mail surface the palette acts on.
      if (nextContext === "list" || nextContext === "reader") {
        setPaletteContext(nextContext);
      }
    };
    window.addEventListener("focusin", rememberContext);
    return () => window.removeEventListener("focusin", rememberContext);
  }, [location.pathname]);
  let context: Context = paletteContext;
  if (location.pathname === "/settings") {
    context = "settings";
  }
  const unavailable = (id: ActionId) => {
    const entry = actionCatalog.find((command) => command.id === id) ?? missingValue();
    const executionContext = ui.overlay === "compose" ? "compose" : context;
    if (!applicable(entry, executionContext)) {
      return "This command is not available in the current context.";
    }
    if (id === "checkForUpdates") {
      return undefined;
    }
    if (id === "openDeveloperTools") {
      return developerToolsReason;
    }
    if (entry.unavailable) {
      return entry.unavailable;
    }
    if (["exitSettings", "commands", "compose", "settings", "shortcuts"].includes(id)) {
      return undefined;
    }
    if (isNavigationCommand(id)) {
      return navigation.unavailable(id);
    }
    return (
      actions.current.get(entry.shortcut ?? missingValue())?.unavailable ??
      (actions.current.has(entry.shortcut ?? missingValue())
        ? undefined
        : "Open an inbox with a message to use this command.")
    );
  };
  const registeredAction = (id: ActionId) => {
    const shortcut = actionCatalog.find((command) => command.id === id)?.shortcut;
    return shortcut ? actions.current.get(shortcut) : undefined;
  };
  const labelOf = (id: CommandId) =>
    effectiveBindings(config, id)
      .map((binding) => formatBinding(binding, isMac()))
      .join(" / ");
  const hint = (id: ActionId) => {
    const shortcut = actionCatalog.find((command) => command.id === id)?.shortcut;
    const own = shortcut ? labelOf(shortcut) : "";
    const fallback = registeredAction(id)?.fallbackShortcut;
    return own || (fallback ? labelOf(fallback) : "");
  };
  const runSuggestion = (id: string) => {
    const suggestion = suggestionList.current.find((candidate) => candidate.id === id);
    if (!suggestion) {
      return;
    }
    ui.setOverlay(null);
    void suggestion
      .run()
      .then(setNotice)
      .catch(() => setNotice("That could not be completed."));
  };
  const execute = (id: ActionId) => {
    const reason = unavailable(id);
    if (reason) {
      setNotice(reason);
      return;
    }
    setNotice("");
    if (id === "checkForUpdates") {
      ui.setOverlay(null);
      void commands
        .checkForUpdates()
        .then(() =>
          navigate({
            to: "/settings",
            search: { section: "general", account: accountId ?? undefined },
          }),
        )
        .catch(() => setNotice(describeTransportError()));
      return;
    }
    if (id === "openDeveloperTools") {
      if (openingDeveloperTools.current) {
        return;
      }
      openingDeveloperTools.current = true;
      void commands
        .openDeveloperTools()
        .then((result) => {
          if (result.status === "error") {
            setNotice(describeDeveloperError(result.error));
            return;
          }
          ui.setOverlay(null);
        })
        .catch(() => setNotice(describeTransportError()))
        .finally(() => {
          openingDeveloperTools.current = false;
        });
      return;
    }
    if (ui.overlay === "commands") {
      ui.setOverlay(null);
    }
    switch (id) {
      case "exitSettings":
        void navigate({
          to: "/",
          search: { account: accountId ?? undefined, mailbox: search.mailbox },
        });
        break;
      case "commands":
        ui.setOverlay("commands");
        break;
      case "compose":
        composer.startNewMessage();
        break;
      case "settings":
        ui.setOverlay(null);
        void navigate({
          to: "/settings",
          search: { account: accountId ?? undefined, mailbox: search.mailbox },
        });
        break;
      case "shortcuts":
        ui.setOverlay("shortcuts");
        break;
      case "inbox":
      case "goStarred":
      case "goSent":
      case "goDrafts":
      case "goTrash":
      case "goSpam":
      case "switchAccount":
      case "showAllAccounts":
      case "showAccount1":
      case "showAccount2":
      case "showAccount3":
      case "showAccount4":
      case "showAccount5":
      case "showAccount6":
      case "showAccount7":
      case "showAccount8":
      case "showAccount9":
        ui.setOverlay(null);
        void navigation.run(id).then((failure) => {
          if (failure) {
            setNotice(failure);
          }
        });
        break;
      default:
        actions.current.get(id)?.run();
    }
  };
  const current = useRef({
    config,
    execute,
    overlay: ui.overlay,
    pathname: location.pathname,
  });
  current.current = { config, execute, overlay: ui.overlay, pathname: location.pathname };
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const reset = () => {
      resolver.current.reset();
      setPending((previous) => nextPending(previous, []));
      clearTimeout(timer);
      timer = undefined;
    };
    cancelSequence.current = reset;
    const handler = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        event.isComposing ||
        event.keyCode === 229 ||
        document.querySelector('[data-shortcut-recording="true"]')
      ) {
        reset();
        return;
      }
      if (event.repeat && timer !== undefined) {
        event.preventDefault();
        return;
      }
      const target = event.target instanceof HTMLElement ? event.target : null;
      // Select owns typeahead, arrows and dismissal while its trigger/popup has focus.
      if (target?.closest("[data-slot=select-trigger],[data-slot=select-content]")) {
        reset();
        return;
      }
      const editing = !!target?.closest(
        'input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"]',
      );
      const context = keyboardContext(target, current.current.overlay, current.current.pathname);
      if (
        event.key === "Enter" &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        target?.closest('button,a,select,input,textarea,[role="button"]')
      ) {
        reset();
        return;
      }
      const stroke = eventStroke(event, isMac());
      if (!stroke) {
        if (!["Shift", "Control", "Meta", "Alt"].includes(event.key)) {
          reset();
        }
        return;
      }
      const result = resolver.current.handle(
        stroke,
        { context, editing, repeat: event.repeat, singleKeys: current.current.config.singleKeys },
        current.current.config,
      );
      clearTimeout(timer);
      timer = undefined;
      setPending((previous) => nextPending(previous, result.pending ?? []));
      if (result.consumed) {
        event.preventDefault();
      }
      if (result.command) {
        current.current.execute(result.command);
      }
      if (result.pending?.length) {
        timer = setTimeout(reset, 1000);
      }
    };
    window.addEventListener("keydown", handler);
    window.addEventListener("focusin", reset);
    window.addEventListener("blur", reset);
    window.addEventListener("compositionstart", reset);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("keydown", handler);
      window.removeEventListener("focusin", reset);
      window.removeEventListener("blur", reset);
      window.removeEventListener("compositionstart", reset);
    };
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: This dependency intentionally triggers a reset or reload when the owning UI context changes.
  useEffect(() => {
    cancelSequence.current();
    setNotice("");
  }, [location.pathname, ui.overlay, config, accountId]);
  const save = async (next: Config, baseline: Config, removals: ShortcutOverrideRemoval[] = []) => {
    if (saving.current) {
      return null;
    }
    const errors = configurationIssues(next);
    if (errors.length) {
      setIssues(errors);
      return null;
    }
    saving.current = true;
    try {
      // Rust may merge outside edits; return the acknowledged configuration to editors.
      const state = await saveShortcuts.mutateAsync({ config: next, baseline, removals });
      setIssues([]);
      return state.config;
    } catch (error) {
      if (error instanceof DesktopTransportError) {
        setIssues([`${error.message} Your active shortcuts have not changed.`]);
      } else {
        setIssues([describeError(error)]);
      }
      return null;
    } finally {
      saving.current = false;
    }
  };
  return (
    <ShortcutContext.Provider
      value={{
        config,
        context,
        notice,
        issues,
        pending,
        save,
        execute,
        unavailable,
        register: (id, action) => {
          actions.current.set(id, action);
          const metadata = { title: action.title, fallbackShortcut: action.fallbackShortcut };
          if (metadataChanged(registeredMetadata.current.get(id), metadata)) {
            registeredMetadata.current.set(id, metadata);
            refreshRegistered();
          }
          return () => {
            if (actions.current.get(id) === action) {
              actions.current.delete(id);
            }
          };
        },
        suggestions: suggestionList.current,
        registerSuggestions: (suggestions) => {
          suggestionList.current = suggestions;
          const signature = suggestions
            .map((suggestion) => `${suggestion.id}\u0000${suggestion.title}`)
            .join("\u0001");
          if (signature !== suggestionSignature.current) {
            suggestionSignature.current = signature;
            refreshRegistered();
          }
          return () => {
            if (suggestionList.current === suggestions) {
              suggestionList.current = [];
            }
          };
        },
        runSuggestion,
        label: labelOf,
        title: (id) => registeredAction(id)?.title,
        hint,
      }}
    >
      {children}
      {pending.length > 0 && (
        <div className="shortcut-status" role="status">
          Continue: {pending.map((binding) => formatBinding(binding, isMac())).join(" · ")}{" "}
          <span>Esc cancels</span>
        </div>
      )}
      {notice && (
        <div className="shortcut-status" role="status">
          {notice}
          <Button
            variant="ghost"
            size="icon-xs"
            onClick={() => setNotice("")}
            aria-label="Dismiss shortcut notice"
          >
            <CloseIcon />
          </Button>
        </div>
      )}
    </ShortcutContext.Provider>
  );
}
export function useShortcuts() {
  const value = useContext(ShortcutContext);
  if (!value) {
    throw new Error("Shortcut context is missing");
  }
  return value;
}

function missingValue(): never {
  throw new Error("Required value is missing; internal invariant violated.");
}

/**
 * Returns the previous array when the continuation list is unchanged. Ordinary
 * navigation keys leave no pending sequence, so keeping the same reference lets
 * React skip re-rendering the whole shortcut context on every keypress.
 */
function nextPending(previous: string[], next: string[]): string[] {
  const unchanged =
    previous.length === next.length && previous.every((binding, index) => binding === next[index]);
  return unchanged ? previous : next;
}

function keyboardContext(
  target: HTMLElement | null,
  overlay: "compose" | "commands" | "shortcuts" | "connect" | null,
  pathname: string,
): Context {
  if (overlay === "compose") {
    return "compose";
  }
  if (overlay || target?.closest("dialog[open]")) {
    return "modal";
  }
  if (pathname === "/settings") {
    return "settings";
  }
  if (target?.closest(".inbox-list")) {
    return "list";
  }
  if (target?.closest(".reader")) {
    return "reader";
  }
  return "inbox";
}
