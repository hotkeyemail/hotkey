const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/**
 * How long ago something happened, in the largest sensible unit: "just now", "5 minutes ago",
 * "2 days ago", "8 months ago", "a year ago". `at` is Unix milliseconds as Rust sends it, a
 * string that keeps the integer whole.
 */
export function describeAgo(at: string, now: number): string {
  const elapsed = now - Number(at);
  if (!Number.isFinite(elapsed) || elapsed < MINUTE) {
    return "just now";
  }
  const formatter = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  if (elapsed < HOUR) {
    return formatter.format(-Math.floor(elapsed / MINUTE), "minute");
  }
  if (elapsed < DAY) {
    return formatter.format(-Math.floor(elapsed / HOUR), "hour");
  }
  if (elapsed < 30 * DAY) {
    return formatter.format(-Math.floor(elapsed / DAY), "day");
  }
  if (elapsed < 365 * DAY) {
    return formatter.format(-Math.floor(elapsed / (30 * DAY)), "month");
  }
  return formatter.format(-Math.floor(elapsed / (365 * DAY)), "year");
}

/** The exact date and time, for a tooltip. */
export function describeMoment(at: string): string {
  return new Date(Number(at)).toLocaleString();
}

/** A count for the details panel: "3,120", with "so far" while the history is still arriving. */
export function describeCount(count: number, complete: boolean): string {
  const text = count.toLocaleString();
  return complete ? text : `${text} so far`;
}
