import { useContext } from "react";
import { Context, type UiPreferences } from "../context";

export function useUiPreferences(): UiPreferences {
  const preferences = useContext(Context);
  if (!preferences) {
    throw new Error("UI preferences context is missing");
  }
  return preferences;
}
