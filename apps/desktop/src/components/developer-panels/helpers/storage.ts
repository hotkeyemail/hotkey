import type { Rect } from "./layout";

export interface StoredPanel {
  rect?: Rect;
  collapsed: boolean;
}

export type StoredPanels = Readonly<Record<string, StoredPanel>>;

const STORAGE_KEY = "hotkey.developer-panels";

function isRect(value: unknown): value is Rect {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const rect = value as Record<string, unknown>;
  return ["x", "y", "width", "height"].every(
    (key) => typeof rect[key] === "number" && Number.isFinite(rect[key]),
  );
}

export function parseStoredPanels(text: string | null): StoredPanels {
  if (!text) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed !== "object" || parsed === null) {
      return {};
    }
    const panels: Record<string, StoredPanel> = {};
    for (const [id, value] of Object.entries(parsed)) {
      const panel = value as { rect?: unknown; collapsed?: unknown };
      panels[id] = {
        collapsed: panel.collapsed !== false,
        ...(isRect(panel.rect) ? { rect: panel.rect } : {}),
      };
    }
    return panels;
  } catch {
    return {};
  }
}

export function loadStoredPanels(): StoredPanels {
  try {
    return parseStoredPanels(window.localStorage.getItem(STORAGE_KEY));
  } catch {
    return {};
  }
}

export function saveStoredPanels(panels: StoredPanels): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(panels));
  } catch {
    return;
  }
}
