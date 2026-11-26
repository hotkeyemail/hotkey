import { useContext } from "react";
import { type ComposerState, StateContext } from "../context";

/** The message being written. Re-renders on every edit; use sparingly. */
export function useComposerState(): ComposerState {
  const state = useContext(StateContext);
  if (!state) {
    throw new Error("Composer context is missing");
  }
  return state;
}
