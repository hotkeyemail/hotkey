import { connect } from "cloudflare:sockets";
import handler from "@tanstack/react-start/server-entry";
import { createD1Database } from "./checker/d1-database";
import { monitors } from "./checker/monitors.config";
import { createProbe } from "./checker/probe";
import { handleScheduled } from "./checker/scheduled";
import { createStore } from "./checker/store";
import { createWebhookNotifier, parseWebhookConfig, type WebhookConfig } from "./checker/webhook";

interface Env {
  DB: D1Database;
  WEBHOOK_URL?: string;
  WEBHOOK_SECRET?: string;
}

function readWebhookConfig(env: Env): WebhookConfig | null {
  try {
    return parseWebhookConfig(env.WEBHOOK_URL, env.WEBHOOK_SECRET);
  } catch {
    return null;
  }
}

export default {
  fetch: handler.fetch,
  async scheduled(controller: ScheduledController, env: Env): Promise<void> {
    const store = createStore(createD1Database(env.DB));
    const webhook = readWebhookConfig(env);
    await handleScheduled(controller.cron, {
      monitors,
      probe: createProbe({
        fetch: (input, init) => fetch(input, { ...init, redirect: "follow" }),
        connect,
        now: Date.now,
      }),
      store,
      now: Date.now,
      location: "cloudflare",
      notify:
        webhook === null
          ? undefined
          : createWebhookNotifier({
              config: webhook,
              fetch,
              now: Date.now,
              record: (attempt) => store.recordDelivery(attempt),
            }),
    });
  },
};
