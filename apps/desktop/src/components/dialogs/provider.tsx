import { type ReactNode, useState } from "react";
import { createOverlays } from "../../lib/overlays";
import { OverlaysContext } from "./context";
import type { PalettePage } from "./palette-page";

/** Gives the mail shell its overlays. Only what reads the open overlay renders when it changes. */
export function OverlaysProvider({ children }: { children: ReactNode }) {
  const [overlays] = useState(() => createOverlays<PalettePage>());
  return <OverlaysContext.Provider value={overlays}>{children}</OverlaysContext.Provider>;
}
