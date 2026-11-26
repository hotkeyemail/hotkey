import { useEffect, useRef, useState } from "react";

/**
 * Whether the open conversation's subject has scrolled up out of the reader, so the toolbar can
 * carry it instead. An observer on the subject avoids measuring layout on every scroll event.
 */
export function useSubjectScrolledAway(threadKey: string | null) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [hidden, setHidden] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each conversation remounts the scroll area, so its subject is observed afresh.
  useEffect(() => {
    setHidden(false);
    const root = scrollRef.current;
    const subject = root?.querySelector("h1");
    if (!root || !subject) {
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry) {
          setHidden(
            !entry.isIntersecting &&
              entry.boundingClientRect.bottom <= (entry.rootBounds?.top ?? 0),
          );
        }
      },
      { root },
    );
    observer.observe(subject);
    return () => observer.disconnect();
  }, [threadKey]);
  return [scrollRef, hidden] as const;
}
