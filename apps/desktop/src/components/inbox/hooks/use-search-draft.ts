import { useEffect, useRef, useState } from "react";
import { SEARCH_DEBOUNCE_MS } from "../../../lib/search";

/**
 * Text being typed into the search box, applied after a pause. `applied` is the
 * text the page currently searches for; it replaces the draft when it changes from
 * outside (clearing the search, leaving for another mailbox).
 */
export function useSearchDraft(
  applied: string,
  apply: (text: string) => void,
  delayMs: number = SEARCH_DEBOUNCE_MS,
): [draft: string, setDraft: (text: string) => void, applyNow: (text: string) => void] {
  const [draft, setDraft] = useState(applied);
  const [appliedBefore, setAppliedBefore] = useState(applied);
  if (applied !== appliedBefore) {
    setAppliedBefore(applied);
    setDraft(applied);
  }

  const pending = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const cancelPending = () => {
    clearTimeout(pending.current);
    pending.current = undefined;
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: A search applied from navigation cancels any pending input.
  useEffect(() => () => clearTimeout(pending.current), [applied]);

  const changeDraft = (text: string) => {
    cancelPending();
    setDraft(text);
    const trimmed = text.trim();
    if (trimmed !== applied) {
      pending.current = setTimeout(() => apply(trimmed), delayMs);
    }
  };
  const applyNow = (text: string) => {
    cancelPending();
    setDraft(text);
    apply(text.trim());
  };
  return [draft, changeDraft, applyNow];
}
