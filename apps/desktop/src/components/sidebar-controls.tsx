import { Button } from "@hotkey/ui";
import { SettingsIcon, SideBarIcon, SidebarUnfoldIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { useShortcuts } from "./shortcuts/provider";

const TRANSLUCENT_GHOST =
  "text-muted-foreground hover:bg-foreground/10 hover:text-foreground aria-expanded:bg-transparent aria-[current=page]:text-foreground dark:hover:bg-foreground/10";

export const MIN_SIDEBAR_WIDTH = 164;
export const DEFAULT_SIDEBAR_WIDTH = 202;
export const MAX_SIDEBAR_WIDTH = 360;
export function clampSidebarWidth(width: number) {
  return Math.max(MIN_SIDEBAR_WIDTH, Math.min(width, MAX_SIDEBAR_WIDTH, window.innerWidth - 680));
}

export function SidebarToggle({ hidden, onToggle }: { hidden: boolean; onToggle: () => void }) {
  const shortcut = useShortcuts().label("toggleSidebar");
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      className={`sidebar-toggle ${TRANSLUCENT_GHOST}`}
      aria-label={hidden ? "Show sidebar" : "Hide sidebar"}
      aria-expanded={!hidden}
      aria-controls="main-sidebar"
      onClick={onToggle}
      title={`${hidden ? "Show sidebar" : "Hide sidebar"} · ${shortcut}`}
    >
      {hidden ? <SidebarUnfoldIcon /> : <SideBarIcon />}
    </Button>
  );
}

export function SidebarSettingsLink({
  accountId,
  mailbox,
}: {
  accountId: number | null;
  mailbox: number | undefined;
}) {
  const shortcut = useShortcuts().label("settings");
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      className={`ml-auto ${TRANSLUCENT_GHOST}`}
      aria-label="Settings"
      title={`Settings · ${shortcut}`}
      render={<Link to="/settings" search={{ account: accountId ?? undefined, mailbox }} />}
    >
      <SettingsIcon />
    </Button>
  );
}
