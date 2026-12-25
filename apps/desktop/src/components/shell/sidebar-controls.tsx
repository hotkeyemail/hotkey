import { Button, buttonVariants } from "@hotkey/ui";
import { SettingsIcon, SideBarIcon, SidebarUnfoldIcon } from "@hotkey/ui/icons";
import { Link } from "@tanstack/react-router";
import { useSettingsAddress } from "../settings/hooks/use-settings-address";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";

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
      variant="ghost-translucent"
      size="icon-sm"
      className="sidebar-toggle"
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

export function SidebarSettingsLink() {
  const settingsAddress = useSettingsAddress();
  const shortcut = useShortcuts().label("settings");
  return (
    <Link
      to="/settings"
      search={settingsAddress()}
      className={buttonVariants({
        variant: "ghost-translucent",
        size: "icon-sm",
        className: "ml-auto",
      })}
      aria-label="Settings"
      title={`Settings · ${shortcut}`}
    >
      <SettingsIcon />
    </Link>
  );
}
