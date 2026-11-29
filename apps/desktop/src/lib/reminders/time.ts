const DEFAULT_HOUR = 9;
const MONTHS = [
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
];
const WEEKDAYS = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
const UNIT_MILLISECONDS: Record<string, number> = {
  minute: 60_000,
  hour: 3_600_000,
  day: 86_400_000,
  week: 604_800_000,
};
const UNIT_NAMES: Record<string, string> = {
  m: "minute",
  min: "minute",
  minute: "minute",
  h: "hour",
  hr: "hour",
  hour: "hour",
  d: "day",
  day: "day",
  w: "week",
  wk: "week",
  week: "week",
};
const MIN_ABBREVIATION_LENGTH = 3;

function abbreviates(word: string | undefined, name: string): boolean {
  return word !== undefined && word.length >= MIN_ABBREVIATION_LENGTH && name.startsWith(word);
}

function weekdayOf(word: string | undefined): number {
  return WEEKDAYS.findIndex((name) => abbreviates(word, name));
}

function isTomorrow(word: string | undefined): boolean {
  return word === "tmr" || word === "tmrw" || abbreviates(word, "tomorrow");
}

export type ReminderPreset = {
  id: "laterToday" | "tomorrow" | "weekend" | "nextWeek" | "nextMonth";
  label: string;
  at: Date;
};

function atHour(date: Date, hour: number, minute = 0): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate(), hour, minute);
}

function addDays(date: Date, days: number): Date {
  return new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate() + days,
    date.getHours(),
    date.getMinutes(),
  );
}

function nextWeekday(from: Date, weekday: number, strictlyAfter: boolean): Date {
  const ahead = (weekday - from.getDay() + 7) % 7;
  const days = ahead === 0 && strictlyAfter ? 7 : ahead;
  return atHour(addDays(from, days), DEFAULT_HOUR);
}

export function reminderPresets(now: Date): ReminderPreset[] {
  const presets: ReminderPreset[] = [];
  const laterToday = new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours() + 3);
  if (laterToday.getDate() === now.getDate() && laterToday.getHours() <= 21) {
    presets.push({ id: "laterToday", label: "Later today", at: laterToday });
  }
  presets.push({
    id: "tomorrow",
    label: "Tomorrow",
    at: atHour(addDays(now, 1), DEFAULT_HOUR),
  });
  presets.push({
    id: "weekend",
    label: "This weekend",
    at: nextWeekday(now, 6, now.getDay() === 6),
  });
  presets.push({
    id: "nextWeek",
    label: "Next week",
    at: nextWeekday(now, 1, true),
  });
  presets.push({
    id: "nextMonth",
    label: "In a month",
    at: new Date(now.getFullYear(), now.getMonth() + 1, now.getDate(), DEFAULT_HOUR),
  });
  return presets;
}

type Clock = { hour: number; minute: number };

function parseClock(text: string, hourAlone: boolean): Clock | null {
  const match = /^(\d{1,2})(?::?(\d{2}))?\s*(a|p|am|pm)?$/.exec(text);
  if (!match) {
    return null;
  }
  let hour = Number(match[1]);
  const minute = match[2] === undefined ? 0 : Number(match[2]);
  const meridiem = match[3]?.[0] === "a" ? "am" : match[3] === undefined ? undefined : "pm";
  if (minute > 59) {
    return null;
  }
  if (meridiem === undefined) {
    if ((match[2] === undefined && !hourAlone) || hour > 23) {
      return null;
    }
    return { hour, minute };
  }
  if (hour < 1 || hour > 12) {
    return null;
  }
  if (meridiem === "pm" && hour < 12) {
    hour += 12;
  }
  if (meridiem === "am" && hour === 12) {
    hour = 0;
  }
  return { hour, minute };
}

function withClock(date: Date, clock: Clock | null): Date {
  return clock ? atHour(date, clock.hour, clock.minute) : atHour(date, DEFAULT_HOUR);
}

function relativeDate(words: string[], now: Date): { date: Date; rest: string[] } | null {
  const [first, second] = words;
  if (abbreviates(first, "today")) {
    return { date: now, rest: words.slice(1) };
  }
  if (isTomorrow(first)) {
    return { date: addDays(now, 1), rest: words.slice(1) };
  }
  const weekday = weekdayOf(first === "next" ? second : first);
  if (weekday >= 0) {
    return {
      date: nextWeekday(now, weekday, true),
      rest: words.slice(first === "next" ? 2 : 1),
    };
  }
  if (first === "next" && (second === "week" || second === "wk")) {
    return { date: nextWeekday(now, 1, true), rest: words.slice(2) };
  }
  if (first === "next" && second === "month") {
    return {
      date: new Date(now.getFullYear(), now.getMonth() + 1, now.getDate()),
      rest: words.slice(2),
    };
  }
  return null;
}

function calendarDate(words: string[], now: Date): { date: Date; rest: string[] } | null {
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(words[0] ?? "");
  if (iso) {
    const date = new Date(Number(iso[1]), Number(iso[2]) - 1, Number(iso[3]));
    return date.getMonth() === Number(iso[2]) - 1 ? { date, rest: words.slice(1) } : null;
  }
  const named = [words[0], words[1]];
  const reversed = [words[1], words[0]];
  for (const [month, day] of [named, reversed]) {
    const monthIndex = MONTHS.findIndex((name) => month !== undefined && name.startsWith(month));
    const dayNumber = Number(day?.replace(/(st|nd|rd|th)$/, ""));
    if (
      month !== undefined &&
      month.length >= 3 &&
      monthIndex >= 0 &&
      Number.isInteger(dayNumber) &&
      dayNumber >= 1 &&
      dayNumber <= 31
    ) {
      let date = new Date(now.getFullYear(), monthIndex, dayNumber);
      if (date.getMonth() !== monthIndex) {
        return null;
      }
      if (atHour(date, 23, 59) < now) {
        date = new Date(now.getFullYear() + 1, monthIndex, dayNumber);
      }
      return { date, rest: words.slice(2) };
    }
  }
  return null;
}

export function parseReminderText(input: string, now: Date): Date | null {
  const text = input.trim().toLowerCase().replace(/\s+/g, " ");
  if (text === "") {
    return null;
  }
  const relative = /^(?:in )?(\d+) ?(m|min|minute|h|hr|hour|d|day|w|wk|week)s?$/.exec(text);
  if (relative) {
    const amount = Number(relative[1]);
    const unit = UNIT_MILLISECONDS[UNIT_NAMES[relative[2] ?? ""] ?? ""];
    if (unit === undefined || amount < 1 || amount > 1000) {
      return null;
    }
    return new Date(now.getTime() + amount * unit);
  }
  const words = text.replace(/^at /, "").split(" ");
  const dated = relativeDate(words, now) ?? calendarDate(words, now);
  if (dated) {
    const clockText = dated.rest.join("").replace(/^at/, "");
    const clock = clockText === "" ? null : parseClock(clockText, true);
    if (clockText !== "" && clock === null) {
      return null;
    }
    const result = withClock(dated.date, clock);
    return result > now ? result : null;
  }
  const clock = parseClock(words.join(""), false);
  if (!clock) {
    return null;
  }
  const today = atHour(now, clock.hour, clock.minute);
  return today > now ? today : addDays(today, 1);
}

const MS_PER_DAY = 86_400_000;

function daysBetween(from: Date, to: Date): number {
  const startOfDay = (date: Date) =>
    new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  return Math.round((startOfDay(to) - startOfDay(from)) / MS_PER_DAY);
}

export function formatReminderTime(at: Date, now: Date, locale?: string): string {
  const days = daysBetween(now, at);
  const day = new Intl.DateTimeFormat(
    locale,
    days >= 0 && days < 7 ? { weekday: "short" } : { month: "short", day: "numeric" },
  ).format(at);
  const time = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).format(at);
  return `${day}, ${time}`;
}

export function describeReminderTime(at: Date, now: Date, locale?: string): string {
  const days = daysBetween(now, at);
  const time = new Intl.DateTimeFormat(locale, {
    hour: "numeric",
    ...(at.getMinutes() === 0 ? {} : { minute: "2-digit" }),
  }).format(at);
  if (days === 0) {
    return `Today at ${time}`;
  }
  if (days === 1) {
    return `Tomorrow at ${time}`;
  }
  const day = new Intl.DateTimeFormat(
    locale,
    days > 1 && days < 7 ? { weekday: "long" } : { month: "long", day: "numeric" },
  ).format(at);
  return `On ${day} at ${time}`;
}

export type ReminderUrgency = "overdue" | "today" | "later";

export function reminderUrgency(at: Date, now: Date): ReminderUrgency {
  if (at <= now) {
    return "overdue";
  }
  return daysBetween(now, at) === 0 ? "today" : "later";
}

const DETECTED_DATE_WINDOW_DAYS = 180;
const DETECTED_DATE = /^(?:(\d{4})|-)-(\d{2})-(\d{2})$/;

export function detectedDateReminder(value: string, receivedAt: Date, now: Date): Date | null {
  const parts = DETECTED_DATE.exec(value);
  if (!parts) {
    return null;
  }
  const month = Number(parts[2]) - 1;
  const day = Number(parts[3]);
  const resolve = (year: number) => new Date(year, month, day, DEFAULT_HOUR);
  const year = parts[1] === undefined ? undefined : Number(parts[1]);
  let date = resolve(year ?? receivedAt.getFullYear());
  if (year === undefined && date < atHour(receivedAt, 0)) {
    date = resolve(receivedAt.getFullYear() + 1);
  }
  const withinWindow =
    year !== undefined ||
    date.getTime() - receivedAt.getTime() <= DETECTED_DATE_WINDOW_DAYS * MS_PER_DAY;
  return date.getMonth() === month && date.getDate() === day && date > now && withinWindow
    ? date
    : null;
}
