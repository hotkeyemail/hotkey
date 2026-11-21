import { beforeEach, expect, mock, test } from "bun:test";

let calls: { command: string; args: unknown }[] = [];
let answer: string | null | { kind: string } = null;
const core = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...core,
  invoke: async (command: string, args?: unknown) => {
    calls.push({ command, args });
    if (typeof answer === "object" && answer !== null) {
      throw answer;
    }
    return answer;
  },
}));
const { createQueryClient } = await import("../query");
const { canShowSenderLogo, senderLogoQuery } = await import("./index");

const subject = { accountId: 2, messageId: 9, enabled: true, authenticated: true };

beforeEach(() => {
  calls = [];
  answer = null;
});

test("a logo is requested only while the setting is on and the sender is authenticated", () => {
  expect(canShowSenderLogo({ enabled: true, authenticated: true })).toBe(true);
  expect(canShowSenderLogo({ enabled: false, authenticated: true })).toBe(false);
  expect(canShowSenderLogo({ enabled: true, authenticated: false })).toBe(false);
  expect(senderLogoQuery(subject).enabled).toBe(true);
  expect(senderLogoQuery({ ...subject, enabled: false }).enabled).toBe(false);
  expect(senderLogoQuery({ ...subject, authenticated: false }).enabled).toBe(false);
});

test("the request names the message and nothing else, so Rust picks the domain", async () => {
  answer = "data:image/png;base64,iVBORw==";
  const client = createQueryClient();
  expect(await client.fetchQuery(senderLogoQuery(subject))).toBe(answer);
  expect(calls).toEqual([
    { command: "sender_logo", args: { request: { accountId: 2, messageId: 9 } } },
  ]);
});

test("no logo is a normal answer and is remembered per message", async () => {
  const client = createQueryClient();
  expect(await client.fetchQuery(senderLogoQuery(subject))).toBeNull();
  expect(await client.fetchQuery(senderLogoQuery(subject))).toBeNull();
  expect(calls).toHaveLength(1);
  await client.fetchQuery(senderLogoQuery({ ...subject, messageId: 10 }));
  expect(calls).toHaveLength(2);
});

test("a failed read is not retried in a loop and shows no logo", async () => {
  answer = { kind: "messageNotFound" };
  const client = createQueryClient();
  await expect(client.fetchQuery(senderLogoQuery(subject))).rejects.toBeDefined();
  expect(calls).toHaveLength(1);
});
