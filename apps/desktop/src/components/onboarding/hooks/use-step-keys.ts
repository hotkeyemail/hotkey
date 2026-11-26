import { useEffect, useRef } from "react";
import { stepKeyIntent } from "../../../lib/onboarding";

type StepKeyHandlers = {
  /** Runs on Enter when the focused control does not handle Enter itself. */
  onContinue?: () => void;
  /** Runs on Escape. */
  onBack?: () => void;
};

/** Controls that already act on Enter; the step must not act a second time. */
const SELF_ACTIVATING_CONTROLS =
  'button,a[href],select,textarea,input:not([type="radio"]):not([type="checkbox"])';

/**
 * Lets a setup step be completed from the keyboard alone: Enter continues and
 * Escape goes back. Handlers are read from a ref so the window listener is
 * installed once and still calls the latest callbacks.
 */
export function useStepKeys({ onContinue, onBack }: StepKeyHandlers) {
  const handlers = useRef({ onContinue, onBack });
  handlers.current = { onContinue, onBack };

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const target = event.target instanceof HTMLElement ? event.target : null;
      const focusedControlHandlesEnter = target?.closest(SELF_ACTIVATING_CONTROLS) != null;
      const intent = stepKeyIntent(event, focusedControlHandlesEnter);
      if (intent === null) {
        return;
      }
      const handler = intent === "continue" ? handlers.current.onContinue : handlers.current.onBack;
      if (!handler) {
        return;
      }
      event.preventDefault();
      handler();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);
}
