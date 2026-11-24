import { Button } from "@hotkey/ui";
import { SideBarIcon, SidebarUnfoldIcon } from "@hotkey/ui/icons";
import { useShortcuts } from "./shortcuts/provider";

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
