const instant = new Intl.DateTimeFormat("en", {
  timeZone: "UTC",
  dateStyle: "medium",
  timeStyle: "short",
});

const dayLabel = new Intl.DateTimeFormat("en", {
  timeZone: "UTC",
  dateStyle: "medium",
});

export function formatInstant(value: string): string {
  return `${instant.format(new Date(value))} UTC`;
}

export function formatDay(day: string): string {
  return dayLabel.format(new Date(`${day}T00:00:00Z`));
}

export function formatUptime(percent: number | null): string {
  if (percent === null) {
    return "No data";
  }
  const truncated = Math.floor(percent * 100) / 100;
  return `${truncated.toFixed(2)}%`;
}

export function formatDuration(from: string, to: string): string {
  const minutes = Math.max(1, Math.round((Date.parse(to) - Date.parse(from)) / 60_000));
  if (minutes < 60) {
    return `${minutes} min`;
  }
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}

const monthDay = new Intl.DateTimeFormat("en", { timeZone: "UTC", month: "long", day: "numeric" });

const clock = new Intl.DateTimeFormat("en", {
  timeZone: "UTC",
  hour: "numeric",
  minute: "2-digit",
});

export function formatMinutes(minutes: number): string {
  if (minutes < 60) {
    return `${minutes}m`;
  }
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? `${hours}h` : `${hours}h ${rest}m`;
}

export function formatRange(from: string, to: string): string {
  const start = `${monthDay.format(new Date(from))} at ${clock.format(new Date(from))}`;
  const sameDay = from.slice(0, 10) === to.slice(0, 10);
  const end = sameDay
    ? clock.format(new Date(to))
    : `${monthDay.format(new Date(to))} at ${clock.format(new Date(to))}`;
  return `${start} - ${end} (UTC)`;
}
