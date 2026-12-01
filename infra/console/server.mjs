import process from "node:process";
import { fileURLToPath } from "node:url";
import server from "./dist/server/server.js";
import { consoleConfig } from "./src/auth/auth.server.ts";

process.umask(0o077);
const config = consoleConfig();
if (!(await Bun.file(config.path).exists())) {
  throw new Error("Initialize the console database with bun run auth migrate.");
}
const port = Number(process.env.CONSOLE_PORT ?? (new URL(config.baseURL).port || "3000"));
if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Error("Invalid console port.");

const hostname = process.env.CONSOLE_HOST || "127.0.0.1";

const clientPath = fileURLToPath(new URL("./dist/client/", import.meta.url));
const assets = {};
for (const path of new Bun.Glob("assets/*").scanSync({ cwd: clientPath })) {
  assets[`/${path}`] = new Response(Bun.file(`${clientPath}${path}`), {
    headers: { "Cache-Control": "public, max-age=31536000, immutable", "X-Content-Type-Options": "nosniff" },
  });
}

Bun.serve({
  hostname,
  port,
  maxRequestBodySize: 16 * 1024,
  routes: {
    ...assets,
    "/licenses/hotkey-ui-LICENSE.txt": new Response(
      Bun.file(`${clientPath}licenses/hotkey-ui-LICENSE.txt`),
    ),
  },
  async fetch(request) {
    const response = await server.fetch(request);
    const headers = new Headers(response.headers);
    headers.set("Cache-Control", "no-store");
    headers.set("X-Content-Type-Options", "nosniff");
    headers.set("X-Frame-Options", "DENY");
    return new Response(response.body, { status: response.status, headers });
  },
});

process.stdout.write(`Hotkey Console listening on http://${hostname}:${port}\n`);
