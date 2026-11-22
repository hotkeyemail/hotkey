import {
  Button,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  TooltipProvider,
} from "@hotkey/ui";
import {
  CircleIcon as Circle,
  PencilIcon as Pencil,
  SettingsIcon as Settings,
  TerminalIcon as Terminal,
} from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, Outlet, useLocation, useNavigate } from "@tanstack/react-router";
import { type CSSProperties, useEffect, useState } from "react";
import { useAccountStatus, useAccounts } from "../lib/mail";
import { appInfoQuery } from "../lib/preferences";
import { isFirstSync, syncSnapshotQuery, useSetDownloadsPaused, useSyncNow } from "../lib/sync";
import { resolveAccountId, useViewedAccount } from "../lib/viewed-account";
import { AttentionIndicator } from "./attention-indicator";
import { useComposerControls } from "./composer/provider";
import { SendStatus } from "./composer/send-status";
import { ConfigFileNotices } from "./config-files";
import { Dialogs } from "./dialogs";
import { PerformanceMetrics } from "./performance-metrics";
import { useShortcuts } from "./shortcuts/provider";
import { AccountSyncList, SidebarNavigation } from "./sidebar";
import {
  clampSidebarWidth,
  DEFAULT_SIDEBAR_WIDTH,
  SidebarResizeHandle,
  SidebarToggle,
} from "./sidebar-controls";
import { useUiPreferences } from "./ui-preferences";
import { UpdateIndicator } from "./updates";

const Route = getRouteApi("/_app");

export function AppShell() {
  const [sidebarHidden, setSidebarHidden] = useState(false);
  const [sidebarWidth, setSidebarWidth] = useState(DEFAULT_SIDEBAR_WIDTH);
  useEffect(() => {
    const resize = () => setSidebarWidth((width) => clampSidebarWidth(width));
    resize();
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  const toggleSidebar = () => setSidebarHidden((hidden) => !hidden);
  const { setOverlay, developerMetrics } = useUiPreferences();
  const appInfo = useQuery(appInfoQuery);
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const search = Route.useSearch();
  // The account named in the address, else the one viewed last, else the first.
  const viewedAccountId = useViewedAccount();
  const namedAccountId = accounts.some((item) => item.id === search.account)
    ? search.account
    : undefined;
  const shownAccountId = resolveAccountId(
    accounts.map((item) => item.id),
    namedAccountId,
    viewedAccountId,
  );
  const account = accounts.find((item) => item.id === shownAccountId);
  const accountId = account?.id ?? null;
  const shortcuts = useShortcuts();
  useEffect(() => shortcuts.register("toggleSidebar", { run: toggleSidebar }));
  const syncNow = useSyncNow();
  useEffect(() =>
    shortcuts.register("syncNow", {
      run: () => {
        if (accountId !== null) {
          syncNow.mutate(accountId);
        }
      },
      unavailable: accountId === null ? "No account is connected." : undefined,
    }),
  );
  const status = useAccountStatus();
  const snapshot = useQuery({ ...syncSnapshotQuery(accountId ?? 0), enabled: accountId !== null });
  const setDownloadsPaused = useSetDownloadsPaused();
  const accountStatus = status.data?.accounts.find((item) => item.id === accountId);
  const downloadsPaused = snapshot.data?.downloadsPaused ?? false;
  const downloading =
    accountStatus !== undefined &&
    (isFirstSync(accountStatus, snapshot.data) ||
      accountStatus.syncActivity === "downloadingOlderMail");
  useEffect(() =>
    shortcuts.register("toggleDownloads", {
      run: () => {
        if (accountId !== null) {
          setDownloadsPaused.mutate({ accountId, paused: !downloadsPaused });
        }
      },
      unavailable:
        accountId === null
          ? "No account is connected."
          : downloading || downloadsPaused
            ? undefined
            : "Nothing is downloading.",
    }),
  );
  const pathname = useLocation().pathname;
  const inInbox = pathname === "/";
  const inDrafts = pathname === "/drafts";
  // A role or category merged across accounts has no mailbox of its own, so a mailbox or folder in
  // the address wins.
  const named = search.mailbox !== undefined || search.folder !== undefined;
  const unified = inInbox && !named ? search.unified : undefined;
  const category = inInbox && !named && unified === undefined ? search.category : undefined;
  const folder = search.mailbox === undefined ? search.folder : undefined;
  const { sidebarLayout } = useUiPreferences();
  const navigate = useNavigate();
  const mergedViewInAccountLayout =
    sidebarLayout === "accounts" && (unified !== undefined || category !== undefined);
  // Only the grouped layout lists merged views, so leaving it returns to the viewed account.
  useEffect(() => {
    if (mergedViewInAccountLayout) {
      void navigate({ to: "/", search: { account: accountId ?? undefined }, replace: true });
    }
  }, [mergedViewInAccountLayout, accountId, navigate]);
  return (
    <div
      className={`shell ${sidebarHidden ? "sidebar-hidden" : ""}`}
      style={{ "--sidebar-width": `${sidebarWidth}px` } as CSSProperties}
    >
      <div className="window-sidebar-toggle">
        <SidebarToggle hidden={sidebarHidden} onToggle={toggleSidebar} />
      </div>
      <div className="sidebar-slot" inert={sidebarHidden} aria-hidden={sidebarHidden}>
        <TooltipProvider delay={300}>
          <Sidebar id="main-sidebar" style={{ width: sidebarWidth }}>
            <SidebarResizeHandle width={sidebarWidth} onResize={setSidebarWidth} />
            <SidebarHeader>
              <div className="sidebar-chrome" data-tauri-drag-region />
              <Button className="compose-button" onClick={composer.startNewMessage}>
                <Pencil size={15} />
                Compose<kbd>{shortcuts.label("compose")}</kbd>
              </Button>
              <button
                type="button"
                className="command-launcher"
                aria-label="Open command palette"
                title={`Find and run a command · ${shortcuts.label("commands")}`}
                onClick={() => setOverlay("commands")}
              >
                <Terminal size={15} />
                <span>Commands</span>
              </button>
            </SidebarHeader>
            <SidebarContent>
              <SidebarNavigation
                accounts={accounts}
                viewedAccount={account}
                mailboxId={search.mailbox}
                folder={folder}
                category={category}
                unified={unified}
                inInbox={inInbox}
                inDrafts={inDrafts}
              />
            </SidebarContent>
            <SidebarFooter className="sidebar-bottom">
              <AttentionIndicator />
              {sidebarLayout === "grouped" && <AccountSyncList accounts={accounts} />}
              <div className="build-label">
                <Circle size={7} fill="currentColor" />
                Hotkey
                <span>{appInfo.data ? `v${appInfo.data.version}` : null}</span>
                <UpdateIndicator />
                <Link
                  to="/settings"
                  search={{ account: accountId ?? undefined, mailbox: search.mailbox }}
                  className="settings-link"
                  aria-label="Settings"
                  title={`Settings · ${shortcuts.label("settings")}`}
                >
                  <Settings size={14} />
                </Link>
              </div>
            </SidebarFooter>
          </Sidebar>
        </TooltipProvider>
      </div>
      <Outlet />
      <Dialogs />
      <SendStatus />
      <ConfigFileNotices />
      {developerMetrics && <PerformanceMetrics />}
    </div>
  );
}
