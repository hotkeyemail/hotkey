import { useQueryClient, useSuspenseQuery } from "@tanstack/react-query";
import { type ReactNode, useCallback, useLayoutEffect, useState } from "react";
import { describeError } from "../../lib/error";
import {
  appInfoQuery,
  applyPreferencesToDocument,
  type Preferences,
  preferencesQuery,
  updatePreferences,
} from "../../lib/preferences";
import { syncWindowTheme } from "../../lib/window";
import { Context, type Overlay } from "./context";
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
  const [{ overlay, accountIconTarget }, setDialog] = useState<{
    overlay: Overlay;
    accountIconTarget: number | null;
  }>({ overlay: null, accountIconTarget: null });
  const setOverlay = useCallback((overlay: Overlay) => {
    setDialog({ overlay, accountIconTarget: null });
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
        setOverlay,
        openAccountIconPicker: (accountIconTarget) =>
          setDialog({ overlay: "commands", accountIconTarget }),
      }}
    >
      {children}
    </Context.Provider>
  );
}
