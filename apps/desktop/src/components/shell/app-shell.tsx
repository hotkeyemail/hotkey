import {
  Button,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  TooltipProvider,
} from "@hotkey/ui";
import { PencilIcon as Pencil } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Outlet, useLocation } from "@tanstack/react-router";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { resolveScope, resolveViewAccount, showsMergedInbox } from "../../lib/account-scope";
import type { ComposerSnapshot } from "../../lib/composer";
import { appInfoQuery } from "../../lib/preferences";
import { isFirstSync, syncSnapshotQuery } from "../../lib/sync";
import { useAccountStatus } from "../accounts/hooks/use-account-status";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useViewedAccount } from "../accounts/hooks/use-viewed-account";
import { useComposerControls } from "../composer/hooks/use-composer-controls";
import { useComposerPlacement } from "../composer/hooks/use-composer-placement";
import { useComposerState } from "../composer/hooks/use-composer-state";
import { Dialogs } from "../dialogs";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { ConfigFileNotices } from "../settings/config-files";
import { PerformanceMetrics } from "../settings/performance-metrics";
import { UpdateIndicator } from "../settings/updates";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import {
  AccountSelector,
  SidebarNavigation,
  SidebarStatusLine,
  type SidebarView,
} from "../sidebar";
import { AppToaster } from "./app-toaster";
import { AttentionIndicator } from "./attention-indicator";
import { useSetDownloadsPaused } from "./hooks/use-set-downloads-paused";
import { useSyncNow } from "./hooks/use-sync-now";
import { ResizeHandle } from "./resize-handle";
import {
  clampSidebarWidth,
  DEFAULT_SIDEBAR_WIDTH,
  MAX_SIDEBAR_WIDTH,
  MIN_SIDEBAR_WIDTH,
  SidebarSettingsLink,
  SidebarToggle,
} from "./sidebar-controls";

const Route = getRouteApi("/_app");

export function AppShell() {
  const [sidebarHidden, setSidebarHidden] = useState(false);
  const [sidebarWidth, setSidebarWidth] = useState(DEFAULT_SIDEBAR_WIDTH);
  const shellRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const resize = () => setSidebarWidth((width) => clampSidebarWidth(width));
    resize();
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  const placement = useComposerPlacement();
  const replyKey = useComposerState().composer?.key;
  const [shownForReply, setShownForReply] = useState<ComposerSnapshot["key"] | null>(null);
  const replying = placement === "reply";
  const hidden = replying ? shownForReply !== replyKey : sidebarHidden;
  const toggleSidebar = () => {
    if (replying) {
      setShownForReply(hidden ? (replyKey ?? null) : null);
    } else {
      setSidebarHidden((previous) => !previous);
    }
  };
  const { developerMetrics, stored } = useUiPreferences();
  const appInfo = useQuery(appInfoQuery);
  const composer = useComposerControls();
  const { accounts } = useAccounts();
  const search = Route.useSearch();
  // The account named in the address, else the one viewed last, else the first.
  const viewedAccountId = useViewedAccount();
  const namedAccountId = accounts.some((item) => item.id === search.account)
    ? search.account
    : undefined;
  const accountIds = accounts.map((item) => item.id);
  const scope = resolveScope(accountIds, stored.values.lastViewedAccountId);
  // Without an account in the address, a single-account scope shows that account.
  const shownAccountId = resolveViewAccount(accountIds, scope, namedAccountId, viewedAccountId);
  const account = accounts.find((item) => item.id === shownAccountId);
  const accountId = account?.id ?? null;
  const shortcuts = useShortcuts();
  useShortcutActions([["toggleSidebar", { run: toggleSidebar }]]);
  const syncNow = useSyncNow();
  useShortcutActions([
    [
      "syncNow",
      {
        run: () => {
          if (accountId !== null) {
            syncNow.mutate(accountId);
          }
        },
        unavailable: accountId === null ? "No account is connected." : undefined,
      },
    ],
  ]);
  const status = useAccountStatus();
  const snapshot = useQuery({ ...syncSnapshotQuery(accountId ?? 0), enabled: accountId !== null });
  const setDownloadsPaused = useSetDownloadsPaused();
  const accountStatus = status.data?.accounts.find((item) => item.id === accountId);
  const downloadsPaused = snapshot.data?.downloadsPaused ?? false;
  const downloading =
    accountStatus !== undefined &&
    (isFirstSync(accountStatus, snapshot.data) ||
      accountStatus.syncActivity === "downloadingOlderMail");
  useShortcutActions([
    [
      "toggleDownloads",
      {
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
      },
    ],
  ]);
  const pathname = useLocation().pathname;
  const inInbox = pathname === "/";
  const inDrafts = pathname === "/drafts";
  // A role or category merged across accounts has no mailbox of its own, so a mailbox or folder in
  // the address wins. Under All Accounts the Inbox itself lists every account.
  const named = search.mailbox !== undefined || search.folder !== undefined;
  const mergedInbox = inInbox && showsMergedInbox(scope, search);
  const unified =
    inInbox && !named ? (search.unified ?? (mergedInbox ? "inbox" : undefined)) : undefined;
  const category = inInbox && !named && unified === undefined ? search.category : undefined;
  const folder = search.mailbox === undefined ? search.folder : undefined;
  const view: SidebarView = {
    accountId,
    inInbox,
    inDrafts,
    mailboxId: search.mailbox,
    folder,
    unified,
    category,
  };
  return (
    <div
      ref={shellRef}
      className={`shell ${hidden ? "sidebar-hidden" : ""}`}
      style={{ "--sidebar-width": `${sidebarWidth}px` } as CSSProperties}
    >
      <div className="window-sidebar-toggle">
        <SidebarToggle hidden={hidden} onToggle={toggleSidebar} />
      </div>
      <div className="sidebar-slot" inert={hidden} aria-hidden={hidden}>
        <TooltipProvider delay={300}>
          <Sidebar id="main-sidebar" style={{ width: "var(--sidebar-width)" }}>
            <ResizeHandle
              label="Resize sidebar"
              controls="main-sidebar"
              width={sidebarWidth}
              min={MIN_SIDEBAR_WIDTH}
              max={MAX_SIDEBAR_WIDTH}
              defaultWidth={DEFAULT_SIDEBAR_WIDTH}
              clamp={clampSidebarWidth}
              preview={(width) =>
                shellRef.current?.style.setProperty("--sidebar-width", `${width}px`)
              }
              onResize={setSidebarWidth}
            />
            <SidebarHeader>
              <div className="sidebar-chrome" data-tauri-drag-region />
              <Button className="compose-button" onClick={composer.startNewMessage}>
                <Pencil size={15} />
                Compose<kbd>{shortcuts.label("compose")}</kbd>
              </Button>
              <AccountSelector accounts={accounts} scope={scope} />
            </SidebarHeader>
            <SidebarContent className="sidebar-body">
              <SidebarNavigation accounts={accounts} scope={scope} view={view} />
            </SidebarContent>
            <SidebarFooter className="sidebar-bottom">
              <AttentionIndicator />
              <SidebarStatusLine accounts={accounts} />
              <div className="build-label">
                <span>{appInfo.data ? `${appInfo.data.version} Preview` : null}</span>
                <UpdateIndicator />
                <SidebarSettingsLink accountId={accountId} mailbox={search.mailbox} />
              </div>
            </SidebarFooter>
          </Sidebar>
        </TooltipProvider>
      </div>
      <Outlet />
      <Dialogs />
      <AppToaster>
        <ConfigFileNotices />
      </AppToaster>
      {developerMetrics && <PerformanceMetrics />}
    </div>
  );
}
