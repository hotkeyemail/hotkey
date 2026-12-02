import type { Anchor, Size } from "./layout";

export type PanelId = "performance" | "ai";

export const PANEL_SPECS: Record<PanelId, { anchor: Anchor; size: Size }> = {
  performance: { anchor: "bottom-left", size: { width: 420, height: 380 } },
  ai: { anchor: "bottom-right", size: { width: 560, height: 520 } },
};
