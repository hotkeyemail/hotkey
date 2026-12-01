import { useQueryClient, useSuspenseQuery } from "@tanstack/react-query";
import { type ReactNode, useCallback, useState } from "react";
import { describeError } from "../../lib/error";
import {
  appInfoQuery,
  type Preferences,
  preferencesQuery,
  updatePreferences,
} from "../../lib/preferences";
import { Context, type Overlay, type PalettePage } from "./context";
import { useSavePreferences } from "./hooks/use-save-preferences";

/**
 * Preferences live in Rust. The root route loads them before this renders, so the
 * first paint already has the saved theme; changes are saved through IPC.
 */
export function UiPreferencesProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const { data: stored } = useSuspenseQuery(preferencesQuery);
  const { data: appInfo } = useSuspenseQuery(appInfoQuery);
  const savePreferences = useSavePreferences();
  const [{ overlay, accountIconTarget, palettePages }, setDialog] = useState<{
    overlay: Overlay;
    accountIconTarget: number | null;
    palettePages: readonly (PalettePage | null)[];
  }>({ overlay: null, accountIconTarget: null, palettePages: [] });
  const setOverlay = useCallback((overlay: Overlay) => {
    setDialog({ overlay, accountIconTarget: null, palettePages: [] });
  }, []);
  const closePalettePage = useCallback((page: PalettePage) => {
    setDialog((current) =>
      current.palettePages.at(-1) === page
        ? { overlay: null, accountIconTarget: null, palettePages: [] }
        : current,
    );
  }, []);
  const openPalettePage = useCallback((page: PalettePage, keepPrevious = false) => {
    setDialog((current) => {
      if (!keepPrevious || current.overlay !== "commands" || current.accountIconTarget !== null) {
        return { overlay: "commands", accountIconTarget: null, palettePages: [page] };
      }
      const previousPages = current.palettePages.length > 0 ? current.palettePages : [null];
      return { ...current, palettePages: [...previousPages, page] };
    });
  }, []);
  const backPalettePage = useCallback(() => {
    setDialog((current) => {
      if (current.palettePages.length <= 1) {
        return { overlay: null, accountIconTarget: null, palettePages: [] };
      }
      return { ...current, palettePages: current.palettePages.slice(0, -1) };
    });
  }, []);
  const preferences = stored.values;

  const update = (change: Partial<Preferences>) => {
    updatePreferences(queryClient, (next) => savePreferences.mutate(next), change);
  };
  const debugBuild = appInfo.debugBuild;
  return (
    <Context.Provider
      value={{
        stored,
        saving: savePreferences.isPending,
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
        aiInspector: debugBuild && preferences.aiInspector,
        setAiInspector: (aiInspector) => update({ aiInspector }),
        motion: preferences.animations,
        setMotion: (animations) => update({ animations }),
        overlay,
        accountIconTarget,
        palettePages,
        backPalettePage,
        openPalettePage,
        closePalettePage,
        setOverlay,
        openAccountIconPicker: (accountIconTarget) =>
          setDialog({ overlay: "commands", accountIconTarget, palettePages: [] }),
      }}
    >
      {children}
    </Context.Provider>
  );
}
