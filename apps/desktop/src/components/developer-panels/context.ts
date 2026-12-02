import { createContext } from "react";
import type { Rect, Size } from "./helpers/layout";

export interface DeveloperPanelsContextValue {
  viewport: Size;
  rects: Readonly<Record<string, Rect>>;
  isCollapsed: (id: string) => boolean;
  stackIndex: (id: string) => number;
  gestureId: string | null;
  obstaclesFor: (id: string) => Rect[];
  raise: (id: string) => void;
  toggleCollapsed: (id: string) => void;
  beginGesture: (id: string) => void;
  commit: (id: string, rect: Rect) => void;
}

export const DeveloperPanelsContext = createContext<DeveloperPanelsContextValue | null>(null);
