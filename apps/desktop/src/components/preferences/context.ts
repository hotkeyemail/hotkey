import { createContext } from "react";
import type { Preferences, Theme } from "../../lib/preferences";
import type { PreferencesState_Serialize as PreferencesState } from "../../lib/tauri/generated/bindings";

export type Overlay = "compose" | "commands" | "shortcuts" | "connect" | null;

export type PalettePage = {
  kind: "remind";
  onRemind: (at: Date) => Promise<boolean>;
  onClear: (() => Promise<boolean>) | undefined;
};
export type UiPreferences = {
  /** The preferences Rust has stored, and the limits it enforces on them. */
  stored: PreferencesState;
  saveError: string | null;
  /** Saves a change; the interface shows it at once and Rust confirms or rolls it back. */
  update: (change: Partial<Preferences>) => void;
  theme: Theme;
  setTheme: (theme: Theme) => void;
  compact: boolean;
  setCompact: (value: boolean) => void;
  /** Whether the performance readout shows. Debug builds only. */
  developerMetrics: boolean;
  setDeveloperMetrics: (value: boolean) => void;
  /** Whether the sync inspector shows. Debug builds only. */
  syncInspector: boolean;
  setSyncInspector: (value: boolean) => void;
  motion: boolean;
  setMotion: (value: boolean) => void;
  overlay: Overlay;
  accountIconTarget: number | null;
  palettePage: PalettePage | null;
  openPalettePage: (page: PalettePage) => void;
  closePalettePage: (page: PalettePage) => void;
  openAccountIconPicker: (target: number) => void;
  setOverlay: (overlay: Overlay) => void;
};

export const Context = createContext<UiPreferences | null>(null);
