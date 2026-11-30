import process from "node:process";
import { eq } from "drizzle-orm";
import { migrate } from "drizzle-orm/bun-sqlite/migrator";
import { consoleConfig, createConsoleAuth, openDatabase } from "./auth.server";
import { account, user } from "./schema";

const signInEmail =
  /^(?:[A-Za-z0-9_'+-]+\.)*[A-Za-z0-9_'+-]*[A-Za-z0-9_+-]@(?:[A-Za-z0-9][A-Za-z0-9-]*\.)+[A-Za-z]{2,}$/;

process.umask(0o077);

async function main(): Promise<void> {
  const [, , action, email, name] = process.argv;
  if (action !== "migrate" && action !== "bootstrap" && action !== "invite") {
    throw new Error(
      "Usage: bun run auth migrate | bootstrap <email> <name> | invite <email> <name>",
    );
  }
  const config = consoleConfig();
  const { sqlite, db } = openDatabase(config.path, action === "migrate");
  try {
    if (action === "migrate") {
      migrate(db, { migrationsFolder: "drizzle" });
      return;
    }

    const password = process.env.CONSOLE_INITIAL_PASSWORD;
    if (
      !email ||
      !signInEmail.test(email) ||
      !name?.trim() ||
      !password ||
      password.length < 16 ||
      new TextEncoder().encode(password).length > 128
    ) {
      throw new Error(
        "Provide an email, a name, and CONSOLE_INITIAL_PASSWORD (16–128 characters, at most 128 UTF-8 bytes).",
      );
    }
    const { auth } = createConsoleAuth(db, config);
    const passwordHash = await (await auth.$context).password.hash(password);
    const role = action === "bootstrap" ? "admin" : "viewer";
    db.transaction(
      (transaction) => {
        const admin = transaction
          .select({ id: user.id })
          .from(user)
          .where(eq(user.role, "admin"))
          .get();
        if (action === "bootstrap" && admin) {
          throw new Error("The console administrator already exists.");
        }
        if (action === "invite" && !admin) {
          throw new Error("Bootstrap the console administrator first.");
        }
        const id = crypto.randomUUID();
        const now = new Date();
        transaction
          .insert(user)
          .values({
            id,
            email: email.toLowerCase(),
            name: name.trim(),
            role,
            createdAt: now,
            updatedAt: now,
          })
          .run();
        transaction
          .insert(account)
          .values({
            id: crypto.randomUUID(),
            accountId: id,
            providerId: "credential",
            userId: id,
            password: passwordHash,
            createdAt: now,
            updatedAt: now,
          })
          .run();
      },
      { behavior: "immediate" },
    );
    process.stdout.write(
      role === "admin" ? "Console administrator created.\n" : "Console viewer created.\n",
    );
  } finally {
    sqlite.close();
  }
}

try {
  await main();
} catch (error) {
  const message =
    error instanceof Error && !("code" in error) ? error.message : "Console auth operation failed.";
  process.stderr.write(`${message}\n`);
  process.exitCode = 1;
}
