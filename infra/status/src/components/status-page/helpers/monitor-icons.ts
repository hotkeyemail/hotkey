import { GlobeIcon, ProfileIcon, RefreshCwIcon } from "@hotkey/ui/icons";
import type { MonitorIcon } from "../../../checker/types";

export const MONITOR_ICONS: Record<MonitorIcon, typeof GlobeIcon> = {
  globe: GlobeIcon,
  refresh: RefreshCwIcon,
  profile: ProfileIcon,
};
