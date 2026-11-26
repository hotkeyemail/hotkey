import { useEffect, useRef, useState } from "react";

/**
 * Whether the open conversation's subject has scrolled up out of the reader, so the header can
 * carry it instead. An observer on the subject avoids measuring layout on every scroll event.
 */
export function useSubjectScrolledAway(threadKey: string | null) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [hiddenFor, setHiddenFor] = useState<string | null>(null);
  useEffect(() => {
    setHiddenFor(null);
    const root = scrollRef.current;
    const subject = root?.querySelector("h1");
    if (!root || !subject) {
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry) {
          const away =
            !entry.isIntersecting &&
            entry.boundingClientRect.bottom <= (entry.rootBounds?.top ?? 0);
          setHiddenFor(away ? threadKey : null);
        }
      },
      { root },
    );
    observer.observe(subject);
    return () => observer.disconnect();
  }, [threadKey]);
  return [scrollRef, threadKey !== null && hiddenFor === threadKey] as const;
}
