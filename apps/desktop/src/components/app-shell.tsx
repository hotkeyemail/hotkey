import { Button, Sidebar, SidebarContent, SidebarFooter, SidebarHeader } from "@hotkey/ui";
import {
  ArrowUpRightIcon as ArrowUpRight,
  CircleIcon as Circle,
  PencilIcon as Pencil,
  SettingsIcon as Settings,
  TerminalIcon as Terminal,
} from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, Outlet, useLocation } from "@tanstack/react-router";
import { type CSSProperties, useEffect, useState } from "react";
import { useAccounts } from "../lib/mail";
import { appInfoQuery } from "../lib/preferences";
import { useSyncNow } from "../lib/sync";
import { resolveAccountId, useViewedAccount } from "../lib/viewed-account";
import { AttentionIndicator } from "./attention-indicator";
import { useComposerControls } from "./composer/provider";
import { SendStatus } from "./composer/send-status";
import { Dialogs } from "./dialogs";
import { PerformanceMetrics } from "./performance-metrics";
import { useShortcuts } from "./shortcuts/provider";
import { SidebarAccounts } from "./sidebar-accounts";
import {
  clampSidebarWidth,
  DEFAULT_SIDEBAR_WIDTH,
  SidebarResizeHandle,
  SidebarToggle,
} from "./sidebar-controls";
import { SidebarMailboxes } from "./sidebar-mailboxes";
import { SidebarUnified } from "./sidebar-unified";
import { SyncStatus } from "./sync-status";
import { useUiPreferences } from "./ui-preferences";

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
  const pathname = useLocation().pathname;
  const inInbox = pathname === "/";
  const inDrafts = pathname === "/drafts";
  // The unified Inbox is an Inbox view with no mailbox of its own, so it has its own entry
  // and neither an account's Inbox nor an account row is current while it shows.
  const inUnified = inInbox && search.unified === true && search.mailbox === undefined;
  return (
    <div
      className={`shell ${sidebarHidden ? "sidebar-hidden" : ""}`}
      style={{ "--sidebar-width": `${sidebarWidth}px` } as CSSProperties}
    >
      <div className="window-sidebar-toggle">
        <SidebarToggle hidden={sidebarHidden} onToggle={toggleSidebar} />
      </div>
      <div className="sidebar-slot" inert={sidebarHidden} aria-hidden={sidebarHidden}>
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
            <SidebarUnified accountCount={accounts.length} active={inUnified} />
            <SidebarMailboxes
              account={account}
              mailboxId={search.mailbox}
              inInbox={inInbox && !inUnified}
              inDrafts={inDrafts}
            />
            <SidebarAccounts
              accounts={accounts}
              selectedId={accountId}
              inInbox={inInbox && !inUnified}
            />
          </SidebarContent>
          <SidebarFooter className="sidebar-bottom">
            <AttentionIndicator />
            <SyncStatus accountId={accountId} />
            <nav aria-label="Application">
              <Link
                to="/settings"
                search={{ account: accountId ?? undefined, mailbox: search.mailbox }}
                className="nav-item"
              >
                <Settings />
                <span>Settings</span>
                <kbd>{shortcuts.label("settings")}</kbd>
              </Link>
            </nav>
            <div className="build-label">
              <Circle size={7} fill="currentColor" />
              Hotkey
              <span>
                {appInfo.data ? `v${appInfo.data.version}` : null} <ArrowUpRight size={10} />
              </span>
            </div>
          </SidebarFooter>
        </Sidebar>
      </div>
      <Outlet />
      <Dialogs />
      <SendStatus />
      {developerMetrics && <PerformanceMetrics />}
    </div>
  );
}
