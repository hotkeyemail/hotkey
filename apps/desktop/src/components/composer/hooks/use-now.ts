import { useEffect, useState } from "react";

const COUNTDOWN_TICK_MILLISECONDS = 250;

/** The current time in milliseconds, redrawn while `active` so a countdown can follow it. */
export function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) {
      return;
    }
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), COUNTDOWN_TICK_MILLISECONDS);
    return () => clearInterval(timer);
  }, [active]);
  return now;
}
