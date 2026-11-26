import { useLocation } from "@tanstack/react-router";
import { type ComposerPlacement, composerPlacement } from "../helpers/placement";
import { useComposerState } from "./use-composer-state";

export function useComposerPlacement(): ComposerPlacement | null {
  const { composer, replyHome } = useComposerState();
  const location = useLocation();
  return composerPlacement(composer !== null, replyHome, location);
}
