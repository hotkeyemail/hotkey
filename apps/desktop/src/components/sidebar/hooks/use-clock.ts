import { useEffect, useState } from "react";

/** How often "5 min ago" is redrawn. */
const CLOCK_TICK_MILLISECONDS = 30_000;

export function useClock(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_TICK_MILLISECONDS);
    return () => clearInterval(timer);
  }, []);
  return now;
}
