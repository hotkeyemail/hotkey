import { connect } from "cloudflare:sockets";
import handler from "@tanstack/react-start/server-entry";
import { createD1Database } from "./checker/d1-database";
import { monitors } from "./checker/monitors.config";
import { createProbe } from "./checker/probe";
import { handleScheduled } from "./checker/scheduled";
import { createStore } from "./checker/store";

interface Env {
  DB: D1Database;
}

export default {
  fetch: handler.fetch,
  async scheduled(controller: ScheduledController, env: Env): Promise<void> {
    await handleScheduled(controller.cron, {
      monitors,
      probe: createProbe({
        fetch: (input, init) => fetch(input, { ...init, redirect: "follow" }),
        connect,
        now: Date.now,
      }),
      store: createStore(createD1Database(env.DB)),
      now: Date.now,
      location: "cloudflare",
    });
  },
};
