import { useLocation } from "@tanstack/react-router";
import { settingsOpenedFrom } from "../helpers/settings-address";
import type { Section } from "../sections";

/**
 * The search of a link or navigation into Settings from the current screen. Every way in uses
 * it, so that leaving Settings returns to the same list.
 */
export function useSettingsAddress(): (shown?: {
  section?: Section;
  account?: number;
}) => ReturnType<typeof settingsOpenedFrom> {
  const location = useLocation();
  return (shown) => settingsOpenedFrom(location, shown);
}
