import { useEffect, useRef } from "react";

/**
 * Focuses the primary action when a step appears so Enter always continues.
 * Native `autoFocus` is avoided because it also steals focus on later re-renders
 * in some browsers and is flagged by the accessibility lint rules.
 */
export function useAutofocus<ElementType extends HTMLElement>() {
  const ref = useRef<ElementType>(null);
  useEffect(() => {
    ref.current?.focus();
  }, []);
  return ref;
}
