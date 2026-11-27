import { describe, expect, test } from "bun:test";
import { acceptRecipient, matchingPeople, recipientText } from "./recipients";

const ana = { name: "Ana García", address: "ana@example.test" };
const bo = { name: null, address: "bo@work.test" };

describe("recipient completion", () => {
  test("matches the start of an address, a name word or a domain", () => {
    expect(matchingPeople("an", [ana, bo])).toEqual([ana]);
    expect(matchingPeople("gar", [ana, bo])).toEqual([ana]);
    expect(matchingPeople("work", [ana, bo])).toEqual([bo]);
    expect(matchingPeople("xample", [ana, bo])).toEqual([]);
  });

  test("completes only the entry being typed and skips people already added", () => {
    expect(matchingPeople("", [ana])).toEqual([]);
    expect(matchingPeople("ana@example.test, ", [ana])).toEqual([]);
    expect(matchingPeople("ana@example.test, an", [ana])).toEqual([]);
    expect(matchingPeople("ana@example.test, bo", [ana, bo])).toEqual([bo]);
  });

  test("keeps earlier entries, including a quoted comma", () => {
    expect(acceptRecipient('"Doe, Jo" <jo@example.test>, b', bo)).toBe(
      '"Doe, Jo" <jo@example.test>, bo@work.test, ',
    );
    expect(acceptRecipient("a", ana)).toBe("Ana García <ana@example.test>, ");
  });

  test("quotes names that hold punctuation", () => {
    expect(recipientText({ name: 'Jo "J" Doe, PhD', address: "jo@example.test" })).toBe(
      '"Jo \\"J\\" Doe, PhD" <jo@example.test>',
    );
  });
});

test("an escaped quote in an earlier recipient does not hide the following entry", () => {
  const earlier = recipientText({ name: 'Jo "J', address: "jo@example.test" });
  expect(acceptRecipient(`${earlier}, b`, bo)).toBe(`${earlier}, bo@work.test, `);
});

test("duplicate filtering compares whole mailboxes", () => {
  expect(matchingPeople("joana@example.test, an", [ana])).toEqual([ana]);
  expect(matchingPeople("Ana <ANA@example.test>, an", [ana])).toEqual([]);
});
