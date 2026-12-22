import { useQuery } from "@tanstack/react-query";
import { getRouteApi, useLocation, useNavigate } from "@tanstack/react-router";
import { type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  DesktopTransportError,
  describeDeveloperError,
  describeError,
  describeTransportError,
} from "../../lib/error";
import type { OverlayDialog } from "../../lib/overlays";
import {
  type ActionId,
  actionCatalog,
  type Config,
  type Context,
  configurationIssues,
  createSuggestionStore,
  defaults,
  eventStroke,
  formatBinding,
  isMac,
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
import { useOpenDialog } from "../dialogs/hooks/use-open-dialog";
import { useOverlays } from "../dialogs/hooks/use-overlays";
import { useDebugBuild } from "../shell/hooks/use-debug-build";
import { ShortcutContext } from "./context";
import { type CommandFacts, createCommandRuntime } from "./helpers/command-runtime";
import { useDeveloperToolsUnavailableReason } from "./hooks/use-developer-tools-unavailable-reason";
import { useMailNavigation } from "./hooks/use-mail-navigation";
import { useSaveShortcuts } from "./hooks/use-save-shortcuts";

const appRoute = getRouteApi("/_app");
const NOTICE_TOAST_ID = "shortcut-notice";
const PENDING_TOAST_ID = "shortcut-pending";

export function ShortcutsProvider({ children }: { children: ReactNode }) {
  const overlays = useOverlays();
  const openDialog = useOpenDialog();
  const composer = useComposerControls();
  const storedShortcuts = useQuery(shortcutConfigQuery);
  const search = appRoute.useSearch();
  const { scope, accountId: shownAccountId } = useViewedAccount();
  const accountId = shownAccountId ?? null;
  const navigate = useNavigate();
  const navigation = useMailNavigation(accountId, scope);
  const location = useLocation();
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
  const [suggestionStore] = useState(createSuggestionStore);
  const resolver = useRef(new Resolver());
  const saving = useRef(false);
  const saveShortcuts = useSaveShortcuts();
  const openingDeveloperTools = useRef(false);
  const cancelSequence = useRef<() => void>(() => {});
  const composing = useComposerPlacement() !== null;
  const [lastFocus, setLastFocus] = useState<CommandFacts["lastFocus"]>("inbox");
  const { accounts } = useAccounts();
  const debugBuild = useDebugBuild();
  const developerToolsReason = useDeveloperToolsUnavailableReason();
  useEffect(() => {
    const rememberContext = (event: FocusEvent) => {
      const target = event.target instanceof HTMLElement ? event.target : null;
      if (target?.closest("dialog")) {
        return;
      }
      const nextContext = keyboardContext(target, null, location.pathname, false);
      if (nextContext === "list" || nextContext === "reader") {
        setLastFocus(nextContext);
      }
    };
    window.addEventListener("focusin", rememberContext);
    return () => window.removeEventListener("focusin", rememberContext);
  }, [location.pathname]);
  const facts: CommandFacts = {
    pathname: location.pathname,
    lastFocus,
    composing,
    accountNames: accounts.map((account) => account.appearance.name),
    accountConnected: accountId !== null,
    config,
    developerTools: { debugBuild, unavailable: developerToolsReason },
  };
  const currentFacts = useRef(facts);
  currentFacts.current = facts;
  const [runtime] = useState(() =>
    createCommandRuntime({ facts: () => currentFacts.current, mac: isMac() }),
  );
  useSyncExternalStore(runtime.subscribe, runtime.revision);
  const runSuggestion = (id: string) => {
    const result = suggestionStore.run(id);
    if (!result) {
      return;
    }
    overlays.close();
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
    const admission = runtime.admit(id);
    if (!admission.admitted) {
      setNotice(admission.reason);
      return;
    }
    setNotice("");
    if (id === "checkForUpdates") {
      overlays.close();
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
          overlays.close();
        })
        .catch(() => setNotice(describeTransportError()))
        .finally(() => {
          openingDeveloperTools.current = false;
        });
      return;
    }
    const entry = actionCatalog.find((command) => command.id === id);
    if (openDialog === "palette" && !entry?.opensPalettePage) {
      overlays.close();
    }
    switch (id) {
      case "exitSettings":
        void navigate({
          to: "/",
          search: { account: accountId ?? undefined, mailbox: search.mailbox },
        });
        break;
      case "commands":
        overlays.open({ kind: "palette", pages: ["commands"] });
        break;
      case "compose":
        composer.startNewMessage();
        break;
      case "settings":
        overlays.close();
        void navigate({
          to: "/settings",
          search: { account: accountId ?? undefined, mailbox: search.mailbox },
        });
        break;
      case "shortcuts":
        overlays.open({ kind: "shortcutHelp" });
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
        overlays.close();
        void navigation.run(id).then((failure) => {
          if (failure) {
            setNotice(failure);
          }
        });
        break;
      default:
        admission.action?.run();
    }
  };
  const current = useRef({
    config,
    execute,
    openDialog,
    pathname: location.pathname,
    composing,
  });
  current.current = {
    config,
    execute,
    openDialog,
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
      if (target?.closest("[data-slot=select-trigger],[data-slot=select-content]")) {
        reset();
        return;
      }
      const editing = !!target?.closest(
        'input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"]',
      );
      const context = keyboardContext(
        target,
        current.current.openDialog,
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
  }, [location.pathname, openDialog, config, accountId]);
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
        notice,
        issues,
        save,
        execute,
        describe: runtime.describe,
        paletteRows: runtime.paletteRows,
        register: runtime.register,
        suggestionStore,
        runSuggestion,
        label: (id) => runtime.describe(id).keys,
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
  openDialog: OverlayDialog | null,
  pathname: string,
  composing: boolean,
): Context {
  if (openDialog || target?.closest("dialog[open]")) {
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
