import type { RecordedChange } from "./run-checks";

export const WEBHOOK_ATTEMPTS = 3;
export const WEBHOOK_TIMEOUT_MS = 5_000;

export interface WebhookConfig {
  url: string;
  secret: string;
}

export interface WebhookPayload {
  monitor: string;
  from: string;
  to: string;
  at: string;
  incidentId: number | null;
}

export interface DeliveryAttempt {
  monitorId: string;
  incidentId: number | null;
  attempt: number;
  attemptedAt: number;
  statusCode: number | null;
  failure: "http" | "network" | "timeout" | null;
}

export interface WebhookDependencies {
  config: WebhookConfig;
  fetch: (input: string, init: RequestInit) => Promise<Response>;
  now: () => number;
  record: (attempt: DeliveryAttempt) => Promise<void>;
}

export type ChangeNotifier = (changes: readonly RecordedChange[]) => Promise<void>;

export function parseWebhookConfig(
  url: string | undefined,
  secret: string | undefined,
): WebhookConfig | null {
  if (url === undefined || url === "" || secret === undefined || secret === "") {
    return null;
  }
  if (new URL(url).protocol !== "https:") {
    throw new Error("The webhook URL must use https");
  }
  return { url, secret };
}

export function payloadFor(change: RecordedChange): WebhookPayload {
  return {
    monitor: change.monitorId,
    from: change.from,
    to: change.to,
    at: new Date(change.at * 1000).toISOString(),
    incidentId: change.incidentId,
  };
}

export async function sign(secret: string, timestamp: number, body: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signature = await crypto.subtle.sign(
    "HMAC",
    key,
    new TextEncoder().encode(`${timestamp}.${body}`),
  );
  const hex = [...new Uint8Array(signature)]
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
  return `sha256=${hex}`;
}

export function createWebhookNotifier(dependencies: WebhookDependencies): ChangeNotifier {
  return async (changes) => {
    for (const change of changes) {
      await deliver(dependencies, change);
    }
  };
}

async function deliver(dependencies: WebhookDependencies, change: RecordedChange): Promise<void> {
  const body = JSON.stringify(payloadFor(change));
  for (let attempt = 1; attempt <= WEBHOOK_ATTEMPTS; attempt += 1) {
    const attemptedAt = Math.floor(dependencies.now() / 1000);
    const result = await send(dependencies, attemptedAt, body);
    await dependencies
      .record({
        monitorId: change.monitorId,
        incidentId: change.incidentId,
        attempt,
        attemptedAt,
        ...result,
      })
      .catch(() => undefined);
    if (result.failure === null) {
      return;
    }
  }
}

async function send(
  dependencies: WebhookDependencies,
  timestamp: number,
  body: string,
): Promise<Pick<DeliveryAttempt, "statusCode" | "failure">> {
  try {
    const response = await dependencies.fetch(dependencies.config.url, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-Hotkey-Timestamp": String(timestamp),
        "X-Hotkey-Signature": await sign(dependencies.config.secret, timestamp, body),
      },
      body,
      redirect: "manual",
      signal: AbortSignal.timeout(WEBHOOK_TIMEOUT_MS),
    });
    await response.body?.cancel();
    return response.ok
      ? { statusCode: response.status, failure: null }
      : { statusCode: response.status, failure: "http" };
  } catch (error) {
    const timedOut = error instanceof DOMException && error.name === "TimeoutError";
    return { statusCode: null, failure: timedOut ? "timeout" : "network" };
  }
}
