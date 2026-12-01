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
