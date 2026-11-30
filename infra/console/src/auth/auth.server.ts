import { Database } from "bun:sqlite";
import process from "node:process";
import { betterAuth } from "better-auth";
import { drizzleAdapter } from "better-auth/adapters/drizzle";
import { admin, twoFactor } from "better-auth/plugins";
import { and, eq } from "drizzle-orm";
import { drizzle } from "drizzle-orm/bun-sqlite";
import * as schema from "./schema";

const sessionLifetimeSeconds = 8 * 60 * 60;

const allowedActions = new Set([
  "sign-in/email",
  "sign-out",
  "change-password",
  "two-factor/enable",
  "two-factor/verify-totp",
  "two-factor/verify-backup-code",
]);

export function openDatabase(path: string, create = false) {
  const sqlite = new Database(path, { create, readwrite: true });
  sqlite.exec("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;");
  return { sqlite, db: drizzle(sqlite, { schema }) };
}

export function consoleConfig() {
  const { CONSOLE_URL, CONSOLE_SECRET, CONSOLE_DB, CONSOLE_PROXY_IP_HEADER } = process.env;
  if (!CONSOLE_URL || !CONSOLE_SECRET || !CONSOLE_DB || CONSOLE_SECRET.length < 32) {
    throw new Error(
      "Set CONSOLE_URL, CONSOLE_DB, and a randomly generated CONSOLE_SECRET of at least 32 characters.",
    );
  }
  const url = new URL(CONSOLE_URL);
  const loopback = ["localhost", "127.0.0.1"].includes(url.hostname);
  if (
    url.href !== `${url.origin}/` ||
    (url.protocol !== "https:" && !(loopback && url.protocol === "http:"))
  ) {
    throw new Error("CONSOLE_URL must be an HTTPS origin or an HTTP loopback origin.");
  }
  if (CONSOLE_PROXY_IP_HEADER && !/^[a-zA-Z0-9-]+$/.test(CONSOLE_PROXY_IP_HEADER)) {
    throw new Error("CONSOLE_PROXY_IP_HEADER must be a header name.");
  }
  return {
    baseURL: url.origin,
    secret: CONSOLE_SECRET,
    path: CONSOLE_DB,
    ipHeader: CONSOLE_PROXY_IP_HEADER,
  };
}

type ConsoleConfig = ReturnType<typeof consoleConfig>;
type ConsoleDatabase = ReturnType<typeof openDatabase>["db"];

export function createConsoleAuth(db: ConsoleDatabase, config: ConsoleConfig) {
  const auth = betterAuth({
    appName: "Hotkey Console",
    baseURL: config.baseURL,
    secret: config.secret,
    database: drizzleAdapter(db, { provider: "sqlite" }),
    emailAndPassword: { enabled: true, disableSignUp: true, minPasswordLength: 16 },
    session: { expiresIn: sessionLifetimeSeconds, disableSessionRefresh: true },
    databaseHooks: {
      session: {
        create: {
          async before(session) {
            const deadline = session.createdAt.getTime() + sessionLifetimeSeconds * 1000;
            return {
              data: {
                ...session,
                expiresAt: new Date(Math.min(session.expiresAt.getTime(), deadline)),
              },
            };
          },
        },
      },
    },
    rateLimit: { enabled: true },
    logger: { disabled: true },
    telemetry: { enabled: false },
    advanced: {
      useSecureCookies: config.baseURL.startsWith("https:"),
      ipAddress: {
        ipAddressHeaders: config.ipHeader ? [config.ipHeader] : [],
      },
    },
    plugins: [admin({ defaultRole: "viewer" }), twoFactor({ issuer: "Hotkey Console" })],
  });

  async function getAccess(
    headers: Headers,
  ): Promise<"signed-out" | "enroll" | "reauthenticate" | "admin" | "viewer"> {
    const current = await auth.api.getSession({ headers });
    if (!current || (current.user.role !== "admin" && current.user.role !== "viewer")) {
      return "signed-out";
    }
    if (!current.user.twoFactorEnabled) {
      return "enroll";
    }
    const verification = db
      .select({ verified: schema.session.secondFactorVerified })
      .from(schema.session)
      .where(eq(schema.session.id, current.session.id))
      .get();
    return verification?.verified ? current.user.role : "reauthenticate";
  }

  const enrolling = new Set<string>();

  async function handle(request: Request): Promise<Response> {
    const path = new URL(request.url).pathname;
    const action = path.slice("/api/auth/".length);
    if (
      request.method !== "POST" ||
      !path.startsWith("/api/auth/") ||
      !allowedActions.has(action)
    ) {
      return new Response(null, { status: 404 });
    }
    if (request.headers.get("origin") !== config.baseURL) {
      return new Response(null, { status: 403 });
    }
    if (action === "sign-in/email" || action === "sign-out") {
      return auth.handler(request);
    }

    const current = await auth.api.getSession({ headers: request.headers });
    if (action === "change-password") {
      const access = await getAccess(request.headers);
      if (access !== "admin" && access !== "viewer") {
        return new Response(null, { status: 403 });
      }
      const { currentPassword, newPassword } = (await request.json().catch(() => ({}))) ?? {};
      return auth.handler(
        authRequest(request, { currentPassword, newPassword, revokeOtherSessions: true }),
      );
    }

    if (current) {
      if (action === "two-factor/verify-backup-code" || enrolling.has(current.user.id)) {
        return new Response(null, { status: 403 });
      }
      enrolling.add(current.user.id);
      try {
        if ((await getAccess(request.headers)) !== "enroll") {
          return new Response(null, { status: 403 });
        }
        return await auth.handler(request);
      } finally {
        enrolling.delete(current.user.id);
      }
    }

    if (action === "two-factor/enable") {
      return new Response(null, { status: 403 });
    }
    const { code } = (await request.json().catch(() => ({}))) ?? {};
    if (typeof code !== "string") {
      return new Response(null, { status: 400 });
    }

    const response = await auth.handler(authRequest(request, { code, trustDevice: false }));
    if (!response.ok) {
      return response;
    }

    const result = await response.clone().json();
    if (typeof result?.token !== "string" || typeof result?.user?.id !== "string") {
      return new Response(null, { status: 500 });
    }
    const verified = db
      .update(schema.session)
      .set({ secondFactorVerified: true })
      .where(and(eq(schema.session.token, result.token), eq(schema.session.userId, result.user.id)))
      .returning({ id: schema.session.id })
      .get();
    return verified ? response : new Response(null, { status: 500 });
  }

  return { auth, getAccess, handle };
}

function authRequest(request: Request, body: Record<string, unknown>): Request {
  const headers = new Headers(request.headers);
  headers.set("content-type", "application/json");
  headers.delete("content-length");
  return new Request(request.url, { method: "POST", headers, body: JSON.stringify(body) });
}

let consoleAuth: ReturnType<typeof createConsoleAuth> | undefined;

export function getConsoleAuth(): ReturnType<typeof createConsoleAuth> {
  if (!consoleAuth) {
    const config = consoleConfig();
    consoleAuth = createConsoleAuth(openDatabase(config.path).db, config);
  }
  return consoleAuth;
}
