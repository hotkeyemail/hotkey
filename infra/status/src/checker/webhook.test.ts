import { describe, expect, test } from "bun:test";
import type { RecordedChange } from "./run-checks";
import {
  createWebhookNotifier,
  type DeliveryAttempt,
  parseWebhookConfig,
  payloadFor,
  sign,
  WEBHOOK_ATTEMPTS,
} from "./webhook";

const change: RecordedChange = {
  monitorId: "site",
  from: "degraded",
  to: "down",
  at: 1_796_157_000,
  opensIncident: true,
  closesIncident: false,
  incidentId: 4,
};

function harness(responses: (() => Promise<Response>)[]) {
  const requests: { url: string; init: RequestInit }[] = [];
  const attempts: DeliveryAttempt[] = [];
  let call = 0;
  const notify = createWebhookNotifier({
    config: { url: "https://hooks.test/in", secret: "s3cret" },
    fetch: async (url, init) => {
      requests.push({ url, init });
      const respond = responses[Math.min(call, responses.length - 1)];
      call += 1;
      return (respond as () => Promise<Response>)();
    },
    now: () => 1_796_157_001_000,
    record: async (attempt) => {
      attempts.push(attempt);
    },
  });
  return { notify, requests, attempts };
}

const ok = async () => new Response("", { status: 204 });
const failed = async () => new Response("", { status: 500 });

describe("payloadFor", () => {
  test("carries only the monitor id, the states, the time and the incident", () => {
    expect(payloadFor(change)).toEqual({
      monitor: "site",
      from: "degraded",
      to: "down",
      at: "2026-12-01T20:30:00.000Z",
      incidentId: 4,
    });
  });
});

describe("sign", () => {
  test("is the HMAC-SHA256 of the timestamp and body", async () => {
    const expected = new Bun.CryptoHasher("sha256", "s3cret").update("10.{}").digest("hex");
    expect(await sign("s3cret", 10, "{}")).toBe(`sha256=${expected}`);
  });
});

describe("parseWebhookConfig", () => {
  test("is off without a url or a secret", () => {
    expect(parseWebhookConfig(undefined, "x")).toBeNull();
    expect(parseWebhookConfig("https://h.test", undefined)).toBeNull();
    expect(parseWebhookConfig("", "")).toBeNull();
  });

  test("requires https", () => {
    expect(() => parseWebhookConfig("http://h.test", "x")).toThrow();
    expect(parseWebhookConfig("https://h.test", "x")).toEqual({
      url: "https://h.test",
      secret: "x",
    });
  });
});

describe("webhook delivery", () => {
  test("posts a signed JSON body and records one successful attempt", async () => {
    const { notify, requests, attempts } = harness([ok]);
    await notify([change]);
    expect(requests).toHaveLength(1);
    const { url, init } = requests[0] as (typeof requests)[number];
    expect(url).toBe("https://hooks.test/in");
    const body = String(init.body);
    expect(JSON.parse(body)).toEqual(payloadFor(change));
    const headers = init.headers as Record<string, string>;
    expect(headers["X-Hotkey-Timestamp"]).toBe("1796157001");
    expect(headers["X-Hotkey-Signature"]).toBe(await sign("s3cret", 1_796_157_001, body));
    expect(attempts).toEqual([
      {
        monitorId: "site",
        incidentId: 4,
        attempt: 1,
        attemptedAt: 1_796_157_001,
        statusCode: 204,
        failure: null,
      },
    ]);
  });

  test("retries a failure and stops after the first success", async () => {
    const { notify, attempts } = harness([failed, ok]);
    await notify([change]);
    expect(attempts.map((attempt) => [attempt.attempt, attempt.failure])).toEqual([
      [1, "http"],
      [2, null],
    ]);
  });

  test("gives up after the maximum number of attempts", async () => {
    const { notify, attempts } = harness([failed]);
    await notify([change]);
    expect(attempts).toHaveLength(WEBHOOK_ATTEMPTS);
    expect(attempts.every((attempt) => attempt.failure === "http")).toBe(true);
  });

  test("a failing delivery log does not stop retries or later changes", async () => {
    const posted: string[] = [];
    const notify = createWebhookNotifier({
      config: { url: "https://hooks.test/in", secret: "s3cret" },
      fetch: async (_url, init) => {
        posted.push(String(init.body));
        return new Response("no", { status: 500 });
      },
      now: () => 1_796_157_001_000,
      record: async () => {
        throw new Error("storage unavailable");
      },
    });
    await notify([change, { ...change, monitorId: "other" }]);
    expect(posted).toHaveLength(WEBHOOK_ATTEMPTS * 2);
  });

  test("a network error is recorded without its message", async () => {
    const { notify, attempts } = harness([
      async () => {
        throw new TypeError("connect to https://hooks.test/in?token=abc failed");
      },
    ]);
    await notify([change]);
    expect(attempts[0]).toMatchObject({ statusCode: null, failure: "network" });
    expect(JSON.stringify(attempts)).not.toContain("token");
  });

  test("a timeout is recorded as a timeout", async () => {
    const { notify, attempts } = harness([
      async () => {
        throw new DOMException("timed out", "TimeoutError");
      },
    ]);
    await notify([change]);
    expect(attempts[0]?.failure).toBe("timeout");
  });

  test("delivers every change in order", async () => {
    const { notify, requests } = harness([ok]);
    await notify([change, { ...change, monitorId: "other", incidentId: null }]);
    expect(requests.map((request) => JSON.parse(String(request.init.body)).monitor)).toEqual([
      "site",
      "other",
    ]);
  });
});
