import { createContext } from "react";
import type { FolderChoice, FolderCreation } from "../../lib/folder-actions";
import type { FolderNode } from "../../lib/folders";
import type { Preferences, Theme } from "../../lib/preferences";
import type { FolderAction } from "../../lib/shortcuts";
import type {
  Account,
  PreferencesState_Serialize as PreferencesState,
} from "../../lib/tauri/generated/bindings";

export type Overlay = "commands" | "shortcuts" | "connect" | null;

export type FolderDestination = { account: Account; node: FolderNode };
type MoveRequest = {
  accountId: number;
  isCurrent: () => boolean;
  onMove: (folder: FolderChoice) => Promise<boolean>;
  onCreate: (name: string) => Promise<FolderCreation>;
};
export type FolderPalettePage =
  | { kind: "folderAccount"; accounts: Account[]; preferredAccountId: number | null }
  | { kind: "folderTarget"; action: FolderAction; destinations: FolderDestination[] }
  | { kind: "folderName"; account: Account; parent: string | null }
  | ({ kind: "folderRename" } & FolderDestination)
  | ({ kind: "folderDelete" } & FolderDestination)
  | { kind: "folderMove"; request: MoveRequest }
  | {
      kind: "folderCreateAndMove";
      request: MoveRequest;
      onCreated: (folder: FolderChoice) => void;
    };

export type PalettePage =
  | FolderPalettePage
  | {
      kind: "remind";
      onRemind: (at: Date) => Promise<boolean>;
      onClear: (() => Promise<boolean>) | undefined;
    };
export type UiPreferences = {
  /** The preferences Rust has stored, and the limits it enforces on them. */
  stored: PreferencesState;
  saveError: string | null;
  /** Whether a change is still being stored; what Rust holds may differ until it ends. */
  saving: boolean;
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
  /** Whether the AI inspector shows. Debug builds only. */
  aiInspector: boolean;
  setAiInspector: (value: boolean) => void;
  motion: boolean;
  setMotion: (value: boolean) => void;
  overlay: Overlay;
  accountIconTarget: number | null;
  palettePages: readonly (PalettePage | null)[];
  openPalettePage: (page: PalettePage, keepPrevious?: boolean) => void;
  backPalettePage: () => void;
  closePalettePage: (page: PalettePage) => void;
  openAccountIconPicker: (target: number) => void;
  setOverlay: (overlay: Overlay) => void;
};

export const Context = createContext<UiPreferences | null>(null);
