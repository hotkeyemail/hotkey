import { expect, test } from "bun:test";
import { calendarSuggestion, type InviteSummary, inviteTimeLabel, rsvpSuggestions } from "./index";

const invite: InviteSummary = {
  attachmentId: "9",
  summary: "Design review",
  location: "Room 4",
  startsAt: String(Date.UTC(2026, 11, 3, 14, 30)),
  time: "wall",
  canReply: true,
};

test("a written time is shown as written, whatever the viewer's zone", () => {
  expect(inviteTimeLabel(invite, "en-US")).toBe("Dec 3, 2026, 2:30 PM");
});

test("an all-day event shows no time", () => {
  expect(inviteTimeLabel({ ...invite, time: "allDay" }, "en-US")).toBe("Dec 3, 2026");
});

test("an exact instant is shown in the viewer's zone", () => {
  const label = inviteTimeLabel({ ...invite, time: "utc" }, "en-US");
  expect(label).toMatch(/^Dec [234], 2026, /);
});

test("an invitation becomes an add-to-calendar row that names its file", () => {
  expect(calendarSuggestion(invite, "en-US")).toMatchObject({
    id: "calendar:9",
    title: "Add to calendar",
    evidence: "Design review, Dec 3, 2026, 2:30 PM",
    icon: "calendar",
    attachmentId: "9",
  });
});

test("no invitation offers no row", () => {
  expect(calendarSuggestion(null)).toBeUndefined();
  expect(calendarSuggestion(undefined)).toBeUndefined();
});

test("an invitation the account is invited to offers three answers", () => {
  const rows = rsvpSuggestions(invite, "en-US");

  expect(rows.map((row) => row.answer)).toEqual(["accept", "tentative", "decline"]);
  expect(rows.map((row) => row.id)).toEqual([
    "rsvp-accept:9",
    "rsvp-tentative:9",
    "rsvp-decline:9",
  ]);
  expect(rows[0]).toMatchObject({
    title: "Accept invitation",
    evidence: "Design review, Dec 3, 2026, 2:30 PM",
    icon: "calendar",
  });
});

test("no answer is offered when the invitation cannot be replied to", () => {
  expect(rsvpSuggestions({ ...invite, canReply: false })).toEqual([]);
  expect(rsvpSuggestions(null)).toEqual([]);
});
