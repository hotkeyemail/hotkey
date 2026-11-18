import { createContext, type ReactNode, useContext, useEffect, useState } from "react";
import { syncWindowTheme } from "../lib/window";

type Theme = "system" | "light" | "dark";
type UiPreferences = {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  compact: boolean;
  setCompact: (value: boolean) => void;
  developerMetrics: boolean;
  syncInspector: boolean;
  setSyncInspector: (value: boolean) => void;
  setDeveloperMetrics: (value: boolean) => void;
  motion: boolean;
  setMotion: (value: boolean) => void;
  /** Whether to fetch and display sender brand icons in the reader avatar. Enabled by default. */
  showSenderIcons: boolean;
  setShowSenderIcons: (value: boolean) => void;
  overlay: "compose" | "commands" | "shortcuts" | "connect" | null;
  setOverlay: (overlay: UiPreferences["overlay"]) => void;
};
const Context = createContext<UiPreferences | null>(null);
export function UiPreferencesProvider({ children }: { children: ReactNode }) {
  const [theme, setTheme] = useState<Theme>("system");
  const [compact, setCompact] = useState(false);
  const [developerMetrics, setDeveloperMetrics] = useState(false);
  const [syncInspector, setSyncInspector] = useState(false);
  const [motion, setMotion] = useState(true);
  const [showSenderIcons, setShowSenderIcons] = useState(true);
  const [overlay, setOverlay] = useState<UiPreferences["overlay"]>(null);
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.dataset.density = compact ? "compact" : "comfortable";
    document.documentElement.dataset.motion = motion ? "on" : "off";
  }, [theme, compact, motion]);
  useEffect(() => {
    void syncWindowTheme(theme);
  }, [theme]);
  return (
    <Context.Provider
      value={{
        theme,
        setTheme,
        compact,
        setCompact,
        developerMetrics,
        setDeveloperMetrics,
        syncInspector,
        setSyncInspector,
        motion,
        setMotion,
        showSenderIcons,
        setShowSenderIcons,
        overlay,
        setOverlay,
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
