import { useQueryClient, useSuspenseQuery } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { describeError } from "../../lib/error";
import {
  appInfoQuery,
  type Preferences,
  preferencesQuery,
  updatePreferences,
} from "../../lib/preferences";
import { Context } from "./context";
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
        motion: preferences.animations,
        setMotion: (animations) => update({ animations }),
      }}
    >
      {children}
    </Context.Provider>
  );
}
