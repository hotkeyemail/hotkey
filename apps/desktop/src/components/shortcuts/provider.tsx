import { useQuery } from "@tanstack/react-query";
import { getRouteApi, useLocation, useNavigate } from "@tanstack/react-router";
import { type ReactNode, useCallback, useEffect, useReducer, useRef, useState } from "react";
import { resolveScope, resolveViewAccount } from "../../lib/account-scope";
import {
  DesktopTransportError,
  describeDeveloperError,
  describeError,
  describeTransportError,
} from "../../lib/error";
import {
  type ActionId,
  actionCatalog,
  applicable,
  type CommandId,
  type Config,
  type Context,
  configurationIssues,
  createSuggestionStore,
  defaults,
  effectiveBindings,
  eventStroke,
  formatBinding,
  isMac,
  metadataChanged,
  missingValue,
  type RegisteredMetadata,
  Resolver,
  type ShortcutOverrideRemoval,
  shortcutConfigQuery,
} from "../../lib/shortcuts";
import { commands } from "../../lib/tauri/generated/bindings";
import { appToasts } from "../../lib/toasts";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useViewedAccount } from "../accounts/hooks/use-viewed-account";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerPlacement } from "../composer/hooks/use-composer-placement";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { type Action, ShortcutContext, type Shortcuts } from "./context";
import { isNavigationCommand } from "./helpers/navigation";
import { useDeveloperToolsUnavailableReason } from "./hooks/use-developer-tools-unavailable-reason";
import { useMailNavigation } from "./hooks/use-mail-navigation";
import { useSaveShortcuts } from "./hooks/use-save-shortcuts";

const appRoute = getRouteApi("/_app");
const NOTICE_TOAST_ID = "shortcut-notice";
const PENDING_TOAST_ID = "shortcut-pending";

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
  const accountId = resolveViewAccount(accountIds, scope, namedAccountId, viewedAccountId) ?? null;
  const navigate = useNavigate();
  const navigation = useMailNavigation(accountId, scope);
  const location = useLocation();
  // The active configuration is what Rust has acknowledged; editors keep their own buffer.
  const config: Config = storedShortcuts.data?.config ?? defaults;
  const [saveIssues, setSaveIssues] = useState<string[] | null>(null);
  const issues =
    saveIssues ??
    (storedShortcuts.error && !storedShortcuts.data
      ? [
          `${describeError(storedShortcuts.error)} Defaults are active; saving will replace the stored configuration.`,
        ]
      : configurationIssues(config));
  const [notice, setNoticeState] = useState("");
  const setNotice = (message: string) => {
    setNoticeState(message);
    if (message) {
      appToasts.add({
        id: NOTICE_TOAST_ID,
        title: message,
        timeout: 8000,
        data: { icon: "info" },
        onClose: () => setNoticeState(""),
      });
    } else {
      appToasts.close(NOTICE_TOAST_ID);
    }
  };
  const actions = useRef(new Map<CommandId, Action>());
  const registeredMetadata = useRef(new Map<CommandId, RegisteredMetadata>());
  const [suggestionStore] = useState(createSuggestionStore);
  const [, refreshRegistered] = useReducer((count: number) => count + 1, 0);
  const resolver = useRef(new Resolver());
  const saving = useRef(false);
  const saveShortcuts = useSaveShortcuts();
  const openingDeveloperTools = useRef(false);
  const cancelSequence = useRef<() => void>(() => {});
  const register = useCallback<Shortcuts["register"]>((id, action) => {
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
  }, []);
  const composing = useComposerPlacement() !== null;
  const [paletteContext, setPaletteContext] = useState<Context>("inbox");
  const developerToolsReason = useDeveloperToolsUnavailableReason();
  useEffect(() => {
    const rememberContext = (event: FocusEvent) => {
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest("dialog")) {
        return;
      }
      const nextContext = keyboardContext(target, null, location.pathname, false);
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
    const draftListAction =
      location.pathname === "/drafts" && context === "list" && applicable(entry, "list");
    const executionContext = composing && !draftListAction ? "compose" : context;
    if (
      !applicable(entry, executionContext) ||
      (id === "commands" && composing && location.pathname !== "/drafts")
    ) {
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
    const result = suggestionStore.run(id);
    if (!result) {
      return;
    }
    ui.setOverlay(null);
    void result.then(setNotice).catch(() => setNotice("That could not be completed."));
  };
  const execute = (id: ActionId) => {
    if (id === "dismissToast") {
      const target = appToasts.keyTarget(location.pathname === "/");
      if (target !== undefined) {
        appToasts.close(target);
      }
      return;
    }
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
      case "goReminders":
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
    composing,
  });
  current.current = {
    config,
    execute,
    overlay: ui.overlay,
    pathname: location.pathname,
    composing,
  };
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const reset = () => {
      resolver.current.reset();
      showPendingSequence([]);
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
      const context = keyboardContext(
        target,
        current.current.overlay,
        current.current.pathname,
        current.current.composing,
      );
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
      showPendingSequence(result.pending ?? []);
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
      setSaveIssues(errors);
      return null;
    }
    saving.current = true;
    try {
      // Rust may merge outside edits; return the acknowledged configuration to editors.
      const state = await saveShortcuts.mutateAsync({ config: next, baseline, removals });
      setSaveIssues(null);
      return state.config;
    } catch (error) {
      if (error instanceof DesktopTransportError) {
        setSaveIssues([`${error.message} Your active shortcuts have not changed.`]);
      } else {
        setSaveIssues([describeError(error)]);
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
        save,
        execute,
        unavailable,
        register,
        suggestionStore,
        runSuggestion,
        label: labelOf,
        title: (id) => registeredAction(id)?.title,
        hint,
      }}
    >
      {children}
    </ShortcutContext.Provider>
  );
}

function showPendingSequence(pending: string[]): void {
  if (pending.length === 0) {
    appToasts.close(PENDING_TOAST_ID);
    return;
  }
  appToasts.add({
    id: PENDING_TOAST_ID,
    title: `Continue: ${pending.map((binding) => formatBinding(binding, isMac())).join(" · ")}`,
    description: "Esc cancels",
    timeout: 0,
    data: { icon: "keyboard", keyHint: true },
  });
}

function keyboardContext(
  target: HTMLElement | null,
  overlay: "commands" | "shortcuts" | "connect" | null,
  pathname: string,
  composing: boolean,
): Context {
  if (overlay || target?.closest("dialog[open]")) {
    return "modal";
  }
  if (pathname === "/drafts" && target?.closest(".inbox-list")) {
    return "list";
  }
  if (composing) {
    return "compose";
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
