import { expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { symmetricDecrypt } from "better-auth/crypto";
import { migrate } from "drizzle-orm/bun-sqlite/migrator";
import { createConsoleAuth, openDatabase } from "./auth.server";
import { session, twoFactor, user } from "./schema";

const origin = "http://localhost:3000";
const email = "console-fixture@example.com";
const password = "synthetic-console-credential";

test("console access requires a second factor for each session, including after enrollment", async () => {
  const { sqlite, db } = openDatabase(":memory:", true);
  try {
    migrate(db, { migrationsFolder: "drizzle" });
    const { auth, getAccess, handle } = createConsoleAuth(db, {
      baseURL: origin,
      path: ":memory:",
      secret: "synthetic-console-secret-fixture-for-tests",
      ipHeader: "x-test-client-ip",
    });
    let requestId = 0;
    function post(action: string, body: Record<string, unknown> = {}, headers = new Headers()) {
      requestId += 1;
      return handle(
        new Request(`${origin}/api/auth/${action}`, {
          method: "POST",
          headers: {
            origin,
            "content-type": "application/json",
            "x-test-client-ip": `192.0.2.${requestId}`,
            ...Object.fromEntries(headers),
          },
          body: JSON.stringify(body),
        }),
      );
    }

    expect((await post("sign-up/email", { email, password, name: "Fixture" })).status).toBe(404);
    expect((await post("admin/create-user", { email, password, name: "Fixture" })).status).toBe(
      404,
    );
    expect(
      (
        await post(
          "sign-in/email",
          { email, password },
          new Headers({ origin: "http://example.com" }),
        )
      ).status,
    ).toBe(403);
    await auth.api.createUser({ body: { email, password, name: "Fixture", role: "admin" } });

    const enrolling = cookies(await post("sign-in/email", { email, password, rememberMe: false }));
    const firstSession = db.select().from(session).get();
    expect(firstSession.expiresAt.getTime() - firstSession.createdAt.getTime()).toBe(
      8 * 60 * 60 * 1000,
    );
    const stale = cookies(await post("sign-in/email", { email, password }));
    expect(await getAccess(enrolling)).toBe("enroll");
    expect(
      (await post("change-password", { currentPassword: password, newPassword: password }, stale))
        .status,
    ).toBe(403);

    const enrollment = await post("two-factor/enable", { password }, enrolling);
    expect(enrollment.status).toBe(200);
    const setup = await enrollment.json();
    const security = db.select().from(twoFactor).get();
    expect(security).toBeDefined();
    const { code } = await auth.api.generateTOTP({
      body: {
        secret: await symmetricDecrypt({
          data: security.secret,
          key: (await auth.$context).secretConfig,
        }),
      },
    });

    const enrolled = await post("two-factor/verify-totp", { code }, enrolling);
    expect(enrolled.status).toBe(200);
    expect(await getAccess(cookies(enrolled))).toBe("reauthenticate");
    expect(await getAccess(stale)).toBe("reauthenticate");
    expect((await post("two-factor/enable", { password }, stale)).status).toBe(403);
    expect((await post("two-factor/verify-totp", { code }, stale)).status).toBe(403);

    const signIn = await post("sign-in/email", { email, password });
    expect((await signIn.clone().json()).twoFactorRedirect).toBe(true);
    const challenge = cookies(signIn);
    expect(await getAccess(challenge)).toBe("signed-out");
    const verified = await post("two-factor/verify-totp", { code, trustDevice: true }, challenge);
    expect(verified.status).toBe(200);
    expect(verified.headers.getSetCookie().some((cookie) => cookie.includes("trust_device"))).toBe(
      false,
    );
    expect(await getAccess(cookies(verified))).toBe("admin");

    const recoveryChallenge = cookies(await post("sign-in/email", { email, password }));
    const recovered = await post(
      "two-factor/verify-backup-code",
      { code: setup.backupCodes[0] },
      recoveryChallenge,
    );
    expect(recovered.status).toBe(200);
    expect(await getAccess(cookies(recovered))).toBe("admin");
    const reused = await post(
      "two-factor/verify-backup-code",
      { code: setup.backupCodes[0] },
      cookies(await post("sign-in/email", { email, password })),
    );
    expect(reused.ok).toBe(false);
  } finally {
    sqlite.close();
  }
});

function cookies(response: Response): Headers {
  const values = response.headers
    .getSetCookie()
    .filter((cookie) => !cookie.includes("Max-Age=0"))
    .map((cookie) => cookie.split(";")[0]);
  return new Headers({ cookie: values.join("; ") });
}

test("a migrated database can be reopened without creating a missing file", () => {
  const directory = mkdtempSync(join(tmpdir(), "hotkey-console-test-"));
  try {
    const path = join(directory, "console.sqlite");
    expect(() => openDatabase(path)).toThrow();
    const created = openDatabase(path, true);
    try {
      migrate(created.db, { migrationsFolder: "drizzle" });
    } finally {
      created.sqlite.close();
    }
    const reopened = openDatabase(path);
    try {
      expect(reopened.db.select().from(user).all()).toEqual([]);
    } finally {
      reopened.sqlite.close();
    }
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});

test("bootstrap rejects addresses that sign-in cannot accept", () => {
  const directory = mkdtempSync(join(tmpdir(), "hotkey-console-bootstrap-"));
  const path = join(directory, "console.sqlite");
  try {
    function manage(...args: string[]) {
      return Bun.spawnSync([process.execPath, "src/auth/manage.ts", ...args], {
        env: {
          ...process.env,
          CONSOLE_URL: origin,
          CONSOLE_DB: path,
          CONSOLE_SECRET: "synthetic-bootstrap-secret-fixture-for-tests",
          CONSOLE_INITIAL_PASSWORD: password,
        },
      }).exitCode;
    }

    expect(manage("migrate")).toBe(0);
    expect(manage("bootstrap", "a..b@example.com", "Operator")).toBe(1);
    expect(manage("bootstrap", "operator@example.com", "Operator")).toBe(0);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
