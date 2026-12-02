import { useContext } from "react";
import { DeveloperPanelsContext, type DeveloperPanelsContextValue } from "../context";

export function useDeveloperPanels(): DeveloperPanelsContextValue {
  const panels = useContext(DeveloperPanelsContext);
  if (!panels) {
    throw new Error("Developer panels are used outside their layer.");
  }
  return panels;
}
