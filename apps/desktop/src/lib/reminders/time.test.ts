import { describe, expect, it } from "bun:test";
import {
  describeReminderTime,
  detectedDateReminder,
  formatReminderTime,
  parseReminderText,
  reminderPresets,
  reminderUrgency,
} from "./time";

const now = new Date(2026, 10, 25, 10, 30);

function at(year: number, month: number, day: number, hour = 9, minute = 0): Date {
  return new Date(year, month - 1, day, hour, minute);
}

describe("reminder presets", () => {
  it("offers the five choices with their times", () => {
    const presets = reminderPresets(now);
    expect(presets.map((preset) => [preset.id, preset.at])).toEqual([
      ["laterToday", at(2026, 11, 25, 13)],
      ["tomorrow", at(2026, 11, 26)],
      ["weekend", at(2026, 11, 28)],
      ["nextWeek", at(2026, 11, 30)],
      ["nextMonth", at(2026, 12, 25)],
    ]);
  });

  it("drops later today when it would pass the evening or midnight", () => {
    const evening = new Date(2026, 10, 25, 19, 0);
    expect(reminderPresets(evening).some((preset) => preset.id === "laterToday")).toBe(false);
  });

  it("moves the weekend to the next one when it is already Saturday", () => {
    const saturday = new Date(2026, 10, 28, 10, 0);
    const weekend = reminderPresets(saturday).find((preset) => preset.id === "weekend");
    expect(weekend?.at).toEqual(at(2026, 12, 5));
  });
});

describe("typed reminder times", () => {
  it.each([
    ["in 2 hours", new Date(now.getTime() + 2 * 3_600_000)],
    ["in 3 days", new Date(now.getTime() + 3 * 86_400_000)],
    ["tomorrow", at(2026, 11, 26)],
    ["tomorrow 3pm", at(2026, 11, 26, 15)],
    ["tomorrow at 15:30", at(2026, 11, 26, 15, 30)],
    ["friday", at(2026, 11, 27)],
    ["next monday", at(2026, 11, 30)],
    ["wednesday", at(2026, 12, 2)],
    ["next week", at(2026, 11, 30)],
    ["next month", at(2026, 12, 25)],
    ["3pm", at(2026, 11, 25, 15)],
    ["9am", at(2026, 11, 26, 9)],
    ["14:00", at(2026, 11, 25, 14)],
    ["2026-12-03", at(2026, 12, 3)],
    ["2026-12-03 8:00", at(2026, 12, 3, 8)],
    ["dec 3", at(2026, 12, 3)],
    ["3 december 5pm", at(2026, 12, 3, 17)],
    ["jan 2", at(2027, 1, 2)],
  ])("reads %s", (text, expected) => {
    expect(parseReminderText(text, now)).toEqual(expected);
  });

  it.each([
    "",
    "soon",
    "in 0 days",
    "in 2000 hours",
    "25:00",
    "13pm",
    "tomorrow 99",
    "2026-02-30",
    "feb 30",
    "12/3",
    "today 9:00",
  ])("refuses %s", (text) => {
    expect(parseReminderText(text, now)).toBeNull();
  });
});

describe("reminder time formatting", () => {
  it("names the weekday within the coming week", () => {
    expect(formatReminderTime(at(2026, 11, 26), now, "en-US")).toBe("Thu, 9:00 AM");
    expect(formatReminderTime(at(2026, 11, 25, 15, 30), now, "en-US")).toBe("Wed, 3:30 PM");
  });

  it("gives the date once the week is over", () => {
    expect(formatReminderTime(at(2026, 12, 2), now, "en-US")).toBe("Dec 2, 9:00 AM");
    expect(formatReminderTime(at(2026, 12, 25), now, "en-US")).toBe("Dec 25, 9:00 AM");
  });
});

describe("shorthand", () => {
  it.each([
    ["mon 9a", at(2026, 11, 30, 9)],
    ["mon 9", at(2026, 11, 30, 9)],
    ["thu 3:30p", at(2026, 11, 26, 15, 30)],
    ["fri 1530", at(2026, 11, 27, 15, 30)],
    ["tmrw 9a", at(2026, 11, 26, 9)],
    ["tom 5p", at(2026, 11, 26, 17)],
    ["next tue", at(2026, 12, 1, 9)],
    ["2h", new Date(now.getTime() + 7_200_000)],
    ["in 3d", at(2026, 11, 28, 10, 30)],
    ["30 min", new Date(now.getTime() + 1_800_000)],
    ["next wk", at(2026, 11, 30, 9)],
    ["sept 3", at(2027, 9, 3, 9)],
    ["5p", at(2026, 11, 25, 17)],
  ])("reads %s", (text, expected) => {
    expect(parseReminderText(text, now)).toEqual(expected);
  });

  it.each(["mo 9a", "9", "mon 25", "mon 9x"])("still refuses %s", (text) => {
    expect(parseReminderText(text, now)).toBeNull();
  });
});

describe("reminder time description", () => {
  it("writes the day out in full", () => {
    expect(describeReminderTime(at(2026, 11, 30), now, "en-US")).toBe("On Monday at 9 AM");
    expect(describeReminderTime(at(2026, 11, 26, 15, 30), now, "en-US")).toBe(
      "Tomorrow at 3:30 PM",
    );
    expect(describeReminderTime(at(2026, 11, 25, 17), now, "en-US")).toBe("Today at 5 PM");
    expect(describeReminderTime(at(2026, 12, 2), now, "en-US")).toBe("On December 2 at 9 AM");
  });
});

describe("reminder urgency", () => {
  it("separates what is due, what is due today and what is later", () => {
    expect(reminderUrgency(at(2026, 11, 25, 9), now)).toBe("overdue");
    expect(reminderUrgency(at(2026, 11, 25, 17), now)).toBe("today");
    expect(reminderUrgency(at(2026, 11, 26, 9), now)).toBe("later");
  });
});

describe("a clock time that has passed today", () => {
  it("moves to tomorrow and keeps its minutes", () => {
    expect(parseReminderText("3:30pm", at(2026, 11, 25, 16))).toEqual(at(2026, 11, 26, 15, 30));
  });
});

it("a detected date with a year is a reminder at nine that morning, never in the past", () => {
  const received = new Date(2026, 10, 20, 15);
  const now = new Date(2026, 10, 28, 10);

  expect(detectedDateReminder("2026-12-03", received, now)).toEqual(new Date(2026, 11, 3, 9));
  expect(detectedDateReminder("2026-11-28", received, now)).toBeNull();
  expect(detectedDateReminder("2026-11-29", received, now)).toEqual(new Date(2026, 10, 29, 9));
  expect(detectedDateReminder("2025-12-03", received, now)).toBeNull();
});

it("a detected date without a year is the first such day on or after the message", () => {
  const now = new Date(2026, 10, 28, 10);

  expect(detectedDateReminder("--12-03", new Date(2026, 10, 20), now)).toEqual(
    new Date(2026, 11, 3, 9),
  );
  expect(detectedDateReminder("--11-20", new Date(2026, 10, 20, 18), now)).toBeNull();
  expect(detectedDateReminder("--01-05", new Date(2026, 10, 20), now)).toEqual(
    new Date(2027, 0, 5, 9),
  );
  expect(detectedDateReminder("--12-03", new Date(2025, 11, 20), now)).toBeNull();
});

it("a detected date that does not exist or is not a date is refused", () => {
  const now = new Date(2026, 10, 28, 10);

  expect(detectedDateReminder("--02-29", new Date(2026, 0, 5), now)).toBeNull();
  expect(detectedDateReminder("--02-29", new Date(2027, 9, 5), new Date(2027, 9, 6))).toEqual(
    new Date(2028, 1, 29, 9),
  );
  expect(detectedDateReminder("soon", new Date(2026, 10, 20), now)).toBeNull();
});
