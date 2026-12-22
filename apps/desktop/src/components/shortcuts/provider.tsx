import { useQuery } from "@tanstack/react-query";
import { getRouteApi, useLocation, useNavigate } from "@tanstack/react-router";
import { type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { DesktopTransportError, describeDeveloperError, describeError } from "../../lib/error";
import { dialogOf, type OverlayDialog } from "../../lib/overlays";
import {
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
import {
  type CommandFacts,
  type CommandPorts,
  createCommandRuntime,
} from "./helpers/command-runtime";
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
  const facts: Omit<CommandFacts, "dialog"> = {
    pathname: location.pathname,
    lastFocus,
    composing,
    accountNames: accounts.map((account) => account.appearance.name),
    accountId,
    config,
    developerTools: { debugBuild, unavailable: developerToolsReason },
  };
  const currentFacts = useRef(facts);
  currentFacts.current = facts;
  const ports: CommandPorts = {
    openPalette: () => overlays.open({ kind: "palette", pages: ["commands"] }),
    openShortcutHelp: () => overlays.open({ kind: "shortcutHelp" }),
    closeOverlay: overlays.close,
    openSettings: () =>
      navigate({
        to: "/settings",
        search: { account: accountId ?? undefined, mailbox: search.mailbox },
      }),
    leaveSettings: () =>
      navigate({
        to: "/",
        search: { account: accountId ?? undefined, mailbox: search.mailbox },
      }),
    navigateMail: navigation.run,
    startMessage: composer.startNewMessage,
    checkForUpdates: async () => {
      await commands.checkForUpdates();
      await navigate({
        to: "/settings",
        search: { section: "general", account: accountId ?? undefined },
      });
    },
    openDeveloperTools: async () => {
      const result = await commands.openDeveloperTools();
      return result.status === "error" ? describeDeveloperError(result.error) : null;
    },
    dismissNotification: () => {
      const target = appToasts.keyTarget(location.pathname === "/");
      if (target !== undefined) {
        appToasts.close(target);
      }
    },
    report: setNotice,
  };
  const currentPorts = useRef(ports);
  currentPorts.current = ports;
  const [runtime] = useState(() =>
    createCommandRuntime({
      facts: () => ({ ...currentFacts.current, dialog: dialogOf(overlays.snapshot()) }),
      ports: () => currentPorts.current,
      suggestions: suggestionStore,
      mac: isMac(),
    }),
  );
  useSyncExternalStore(runtime.subscribe, runtime.revision);
  const current = useRef({
    config,
    openDialog,
    pathname: location.pathname,
    composing,
  });
  current.current = {
    config,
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
        runtime.run(result.command);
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
  }, [runtime]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: This dependency intentionally triggers a reset or reload when the owning UI context changes.
  useEffect(() => {
    cancelSequence.current();
    runtime.placeChanged();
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
        execute: runtime.run,
        describe: runtime.describe,
        paletteRows: runtime.paletteRows,
        register: runtime.register,
        suggestionStore,
        runSuggestion: runtime.runSuggestion,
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
