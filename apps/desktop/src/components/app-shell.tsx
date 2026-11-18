import {
  Button,
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@hotkey/ui";
import {
  ArchiveIcon as Archive,
  ArrowUpRightIcon as ArrowUpRight,
  CircleIcon as Circle,
  DraftIcon as FileText,
  InboxIcon as Inbox,
  PencilIcon as Pencil,
  SentIcon as Send,
  SettingsIcon as Settings,
  StarIcon as Star,
  TerminalIcon as Terminal,
} from "@hotkey/ui/icons";
import { getRouteApi, Link, Outlet, useLocation, useNavigate } from "@tanstack/react-router";
import { type CSSProperties, useEffect, useState } from "react";
import { useAccounts, useSession } from "../lib/mail";
import { Dialogs } from "./dialogs";
import { useShortcuts } from "./shortcuts/provider";
import {
  clampSidebarWidth,
  DEFAULT_SIDEBAR_WIDTH,
  SidebarResizeHandle,
  SidebarToggle,
} from "./sidebar-controls";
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
  const app = useUiPreferences();
  const { accounts } = useAccounts();
  const { session, error: sessionError } = useSession();
  const search = Route.useSearch();
  const accountId = search.account ?? accounts[0]?.id ?? null;
  const starredOnly = search.starred === true;
  const shortcuts = useShortcuts();
  useEffect(() => shortcuts.register("toggleSidebar", { run: toggleSidebar }));
  const starCount = session?.stars.filter((target) => target.accountId === accountId).length ?? 0;
  const inInbox = useLocation().pathname === "/";
  const navigate = useNavigate();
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
            <Button className="compose-button" onClick={() => app.setOverlay("compose")}>
              <Pencil size={15} />
              Compose<kbd>{shortcuts.label("compose")}</kbd>
            </Button>
            <button
              type="button"
              className="command-launcher"
              aria-label="Open command palette"
              title={`Find and run a command · ${shortcuts.label("commands")}`}
              onClick={() => app.setOverlay("commands")}
            >
              <Terminal size={15} />
              <span>Commands</span>
            </button>
          </SidebarHeader>
          <SidebarContent>
            <SidebarGroup>
              <nav aria-label="Main navigation" className="main-nav">
                <SidebarMenu>
                  <SidebarMenuItem>
                    <SidebarMenuButton
                      render={<Link to="/" search={{ account: accountId ?? undefined }} />}
                      isActive={inInbox && !starredOnly}
                    >
                      <Inbox />
                      <span>Inbox</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                  <SidebarMenuItem>
                    <SidebarMenuButton
                      render={
                        <Link to="/" search={{ account: accountId ?? undefined, starred: true }} />
                      }
                      isActive={inInbox && starredOnly}
                    >
                      <Star />
                      <span>Starred</span>
                      {starCount > 0 && <span className="nav-count">{starCount}</span>}
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                  {[
                    { name: "Archive", icon: Archive },
                    { name: "Sent", icon: Send },
                    { name: "Drafts", icon: FileText },
                  ].map((item) => (
                    <SidebarMenuItem key={item.name}>
                      <SidebarMenuButton
                        className="future-item"
                        disabled
                        title="Not available in this demo"
                      >
                        <item.icon />
                        <span>{item.name}</span>
                        <small>Soon</small>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  ))}
                </SidebarMenu>
              </nav>
            </SidebarGroup>
            <SidebarGroup className="account-section">
              <SidebarGroupLabel className="section-label">
                Accounts{" "}
                <button
                  type="button"
                  aria-label="Preview account setup"
                  onClick={() => app.setOverlay("connect")}
                >
                  +
                </button>
              </SidebarGroupLabel>
              {accounts.map((account, index) => (
                <button
                  type="button"
                  className={`account-item ${accountId === account.id ? "active" : ""}`}
                  key={account.id}
                  onClick={() => {
                    void navigate({
                      to: "/",
                      search: { account: account.id, starred: starredOnly || undefined },
                    });
                  }}
                >
                  <span className="account-monogram">{index === 0 ? "P" : "W"}</span>
                  <span>
                    {account.label}
                    <small>Synthetic provider</small>
                  </span>
                  {accountId === account.id && <span className="account-dot" />}
                </button>
              ))}
            </SidebarGroup>
          </SidebarContent>
          <SidebarFooter className="sidebar-bottom">
            <nav aria-label="Application">
              <Link
                to="/settings"
                search={{
                  account: accountId ?? undefined,
                  starred: starredOnly || undefined,
                }}
                className="nav-item"
              >
                <Settings />
                <span>Settings</span>
                <kbd>{shortcuts.label("settings")}</kbd>
              </Link>
            </nav>
            <div className="build-label">
              <Circle size={7} fill="currentColor" />
              Demo workspace
              <span>
                v0.0.0 <ArrowUpRight size={10} />
              </span>
            </div>
          </SidebarFooter>
        </Sidebar>
      </div>
      {sessionError && <p role="alert">{sessionError}</p>}
      <Outlet />
      <Dialogs />
    </div>
  );
}
