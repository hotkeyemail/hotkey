import { useSyncExternalStore } from "react";
import { dialogOf, type OverlayDialog } from "../../../lib/overlays";
import { useOverlays } from "./use-overlays";

/** The dialog that is open. Moving between palette pages does not change it. */
export function useOpenDialog(): OverlayDialog | null {
  const overlays = useOverlays();
  return useSyncExternalStore(overlays.subscribe, () => dialogOf(overlays.snapshot()));
}
