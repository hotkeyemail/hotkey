import { expect, test } from "bun:test";
import {
  bufferFromReply,
  bufferFromTakenBackDraft,
  EMPTY_DRAFT,
  isDisposable,
  newMessageBuffer,
  sameDraft,
} from "./index";

const reply = {
  to: "someone@example.test",
  cc: "",
  bcc: "",
  subject: "Re: Hello",
  body: "",
  inReplyTo: 7,
};

test("there is nothing to protect without a buffer or while a new message is blank", () => {
  expect(isDisposable(null)).toBe(true);
  expect(isDisposable(newMessageBuffer(1))).toBe(true);
});

test("typing into a new message makes it worth protecting", () => {
  const buffer = newMessageBuffer(1);

  expect(isDisposable({ ...buffer, draft: { ...EMPTY_DRAFT, body: "Dear…" } })).toBe(false);
});

test("an untouched reply can be replaced because Rust can prefill it again", () => {
  expect(isDisposable(bufferFromReply(1, reply))).toBe(true);
});

test("editing a reply protects it, even back to a blank body", () => {
  const buffer = bufferFromReply(1, reply);

  expect(isDisposable({ ...buffer, draft: { ...reply, body: "Thanks" } })).toBe(false);
  expect(isDisposable({ ...buffer, draft: { ...reply, cc: "other@example.test" } })).toBe(false);
});

test("a message taken back from the outbox is always protected, as Rust no longer holds it", () => {
  expect(isDisposable(bufferFromTakenBackDraft(1, reply))).toBe(false);
  expect(isDisposable(bufferFromTakenBackDraft(1, EMPTY_DRAFT))).toBe(true);
});

test("drafts are equal only when every field, including the threaded message, matches", () => {
  expect(sameDraft(reply, { ...reply })).toBe(true);
  expect(sameDraft(reply, { ...reply, inReplyTo: null })).toBe(false);
  expect(sameDraft(reply, { ...reply, bcc: "hidden@example.test" })).toBe(false);
});
