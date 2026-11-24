import { expect, test } from "bun:test";
import { isThreadReady, type MessageReadiness } from "./readiness";

const settled: MessageReadiness = {
  open: true,
  needsFrame: true,
  frameReady: true,
  attachmentsKnown: true,
};

test("a thread is ready once its open messages are loaded, framed and know their attachments", () => {
  expect(isThreadReady(true, [settled])).toBe(true);
  expect(isThreadReady(false, [])).toBe(false);
  expect(isThreadReady(true, [{ ...settled, frameReady: false }])).toBe(false);
  expect(isThreadReady(true, [{ ...settled, attachmentsKnown: false }])).toBe(false);
});

test("a message with no frame does not wait for one", () => {
  expect(isThreadReady(true, [{ ...settled, needsFrame: false, frameReady: false }])).toBe(true);
});

test("a closed message does not hold the thread back", () => {
  const closed = { open: false, needsFrame: true, frameReady: false, attachmentsKnown: false };
  expect(isThreadReady(true, [closed])).toBe(true);
});
