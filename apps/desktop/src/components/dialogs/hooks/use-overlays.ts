import { useContext } from "react";
import { type AppOverlays, OverlaysContext } from "../context";

/** The operations on overlays. Reading them does not render again when an overlay changes. */
export function useOverlays(): AppOverlays {
  const overlays = useContext(OverlaysContext);
  if (!overlays) {
    throw new Error("Overlays context is missing");
  }
  return overlays;
}
