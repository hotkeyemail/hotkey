import { useQueryClient, useSuspenseQuery } from "@tanstack/react-query";
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useLayoutEffect,
  useState,
} from "react";
import { describeError } from "../lib/error";
import {
  appInfoQuery,
  applyPreferencesToDocument,
  type Preferences,
  preferencesQuery,
  type Theme,
  updatePreferences,
  useSavePreferences,
} from "../lib/preferences";
import type { PreferencesState_Serialize as PreferencesState } from "../lib/tauri/generated/bindings";
import { syncWindowTheme } from "../lib/window";

type Overlay = "compose" | "commands" | "shortcuts" | "connect" | null;
export type PalettePage = {
  kind: "remind";
  onRemind: (at: Date) => Promise<boolean>;
  onClear: (() => Promise<boolean>) | undefined;
};
type UiPreferences = {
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
const Context = createContext<UiPreferences | null>(null);

/**
 * Preferences live in Rust. The root route loads them before this renders, so the
 * first paint already has the saved theme; changes are saved through IPC.
 */
export function UiPreferencesProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const { data: stored } = useSuspenseQuery(preferencesQuery);
  const { data: appInfo } = useSuspenseQuery(appInfoQuery);
  const savePreferences = useSavePreferences();
  const [{ overlay, accountIconTarget, palettePage }, setDialog] = useState<{
    overlay: Overlay;
    accountIconTarget: number | null;
    palettePage: PalettePage | null;
  }>({ overlay: null, accountIconTarget: null, palettePage: null });
  const setOverlay = useCallback((overlay: Overlay) => {
    setDialog({ overlay, accountIconTarget: null, palettePage: null });
  }, []);
  const closePalettePage = useCallback((page: PalettePage) => {
    setDialog((current) =>
      current.palettePage === page
        ? { overlay: null, accountIconTarget: null, palettePage: null }
        : current,
    );
  }, []);
  const openPalettePage = useCallback((palettePage: PalettePage) => {
    setDialog({ overlay: "commands", accountIconTarget: null, palettePage });
  }, []);
  const preferences = stored.values;

  useLayoutEffect(() => {
    applyPreferencesToDocument(preferences, document.documentElement);
  }, [preferences]);
  useLayoutEffect(() => {
    void syncWindowTheme(preferences.theme);
  }, [preferences.theme]);

  const update = (change: Partial<Preferences>) => {
    updatePreferences(queryClient, (next) => savePreferences.mutate(next), change);
  };
  // Developer surfaces exist only in debug builds, whatever an old file says.
  const debugBuild = appInfo.debugBuild;
  return (
    <Context.Provider
      value={{
        stored,
        saveError: savePreferences.isError ? describeError(savePreferences.error) : null,
        update,
        theme: preferences.theme,
        setTheme: (theme) => update({ theme }),
        compact: preferences.compact,
        setCompact: (compact) => update({ compact }),
        developerMetrics: debugBuild && preferences.performanceMetrics,
        setDeveloperMetrics: (performanceMetrics) => update({ performanceMetrics }),
        syncInspector: debugBuild && preferences.syncInspector,
        setSyncInspector: (syncInspector) => update({ syncInspector }),
        motion: preferences.animations,
        setMotion: (animations) => update({ animations }),
        overlay,
        accountIconTarget,
        palettePage,
        openPalettePage,
        closePalettePage,
        setOverlay,
        openAccountIconPicker: (accountIconTarget) =>
          setDialog({ overlay: "commands", accountIconTarget, palettePage: null }),
      }}
    >
      {children}
    </Context.Provider>
  );
}
export function useUiPreferences(): UiPreferences {
  const preferences = useContext(Context);
  if (!preferences) {
    throw new Error("UI preferences context is missing");
  }
  return preferences;
}
