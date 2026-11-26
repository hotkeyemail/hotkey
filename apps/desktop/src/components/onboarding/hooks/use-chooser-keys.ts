import { useEffect, useRef } from "react";
import { type SignInProviderId, type SignInState, signInProviders } from "../../../lib/onboarding";

/** Number keys pick a provider while the list is showing. */
export function useChooserKeys(
  state: SignInState,
  selectProvider: (provider: SignInProviderId) => void,
) {
  // The latest handler, so the listener below never calls one from an old render.
  const selectRef = useRef(selectProvider);
  selectRef.current = selectProvider;

  useEffect(() => {
    if (state.phase !== "choosing") {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) {
        return;
      }
      const provider = signInProviders[Number(event.key) - 1];
      if (provider?.available) {
        event.preventDefault();
        selectRef.current(provider.id);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [state.phase]);
}
