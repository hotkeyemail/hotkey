import { useEffect, useState } from "react";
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

  useEffect(() => {
    if (draft.trim() === applied) {
      return;
    }
    const timer = setTimeout(() => apply(draft.trim()), delayMs);
    return () => clearTimeout(timer);
  }, [draft, applied, apply, delayMs]);

  const applyNow = (text: string) => {
    setDraft(text);
    apply(text.trim());
  };
  return [draft, setDraft, applyNow];
}
