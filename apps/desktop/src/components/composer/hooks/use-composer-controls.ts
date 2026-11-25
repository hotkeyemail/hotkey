import { useContext } from "react";
import { type ComposerControls, ControlsContext } from "../context";

export function useComposerControls(): ComposerControls {
  const controls = useContext(ControlsContext);
  if (!controls) {
    throw new Error("Composer context is missing");
  }
  return controls;
}
