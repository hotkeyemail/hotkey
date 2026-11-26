import { useContext } from "react";
import { ShortcutContext } from "../context";

export function useShortcuts() {
  const value = useContext(ShortcutContext);
  if (!value) {
    throw new Error("Shortcut context is missing");
  }
  return value;
}
