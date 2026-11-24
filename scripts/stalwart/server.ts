import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { connect } from "node:tls";
import { assetFor, downloadUrl, STALWART_VERSION, verifySha256 } from "./release";

const MANAGEMENT_URL = "http://127.0.0.1:8080";
const DOMAIN = "hotkey.test";
const ACCOUNT = "alice";

export const PORTS = { imapTls: 1993, imapStartTls: 1143, smtpTls: 1465, smtpStartTls: 1587 };

export interface Endpoint {
  readonly version: string;
  readonly host: string;
  readonly ports: typeof PORTS;
  readonly username: string;
  readonly password: string;
  readonly caCertificate: string;
  readonly imapCapabilities: readonly string[];
}

interface Layout {
  readonly root: string;
  readonly binary: string;
  readonly runDir: string;
  readonly pidFile: string;
  readonly endpointFile: string;
}

export function layout(repositoryRoot: string): Layout {
  const root = resolve(repositoryRoot, "target", "stalwart");
  const runDir = join(root, "run");
  return {
    root,
    binary: join(root, STALWART_VERSION, "stalwart"),
    runDir,
    pidFile: join(runDir, "pid"),
    endpointFile: join(root, "endpoint.json"),
  };
}

async function ensureBinary(paths: Layout): Promise<void> {
  if (existsSync(paths.binary)) {
    return;
  }
  const asset = assetFor(process.platform, process.arch);
  const response = await fetch(downloadUrl(asset));
  if (!response.ok) {
    throw new Error(`Stalwart download failed: HTTP ${response.status}`);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  verifySha256(bytes, asset.sha256);
  const directory = join(paths.root, STALWART_VERSION);
  mkdirSync(directory, { recursive: true });
  const archive = join(directory, "stalwart.tar.gz");
  writeFileSync(archive, bytes);
  await run(["tar", "-xzf", archive, "-C", directory]);
  rmSync(archive);
  await run(["chmod", "755", paths.binary]);
}

async function run(command: string[]): Promise<void> {
  const process = Bun.spawn(command, { stdout: "ignore", stderr: "pipe" });
  const code = await process.exited;
  if (code !== 0) {
    throw new Error(`${command[0]} failed: ${await new Response(process.stderr).text()}`);
  }
}

async function generateCertificate(runDir: string): Promise<{ certificate: string; key: string }> {
  const certificatePath = join(runDir, "cert.pem");
  const keyPath = join(runDir, "key.pem");
  await run([
    "openssl",
    "req",
    "-x509",
    "-newkey",
    "ec",
    "-pkeyopt",
    "ec_paramgen_curve:prime256v1",
    "-nodes",
    "-keyout",
    keyPath,
    "-out",
    certificatePath,
    "-days",
    "30",
    "-subj",
    "/CN=localhost",
    "-addext",
    "subjectAltName=DNS:localhost,IP:127.0.0.1",
  ]);
  return { certificate: readFileSync(certificatePath, "utf8"), key: readFileSync(keyPath, "utf8") };
}

function childEnvironment(adminPassword: string): Record<string, string | undefined> {
  const { CONFIG_PATH: _inherited, ...environment } = process.env;
  return { ...environment, STALWART_RECOVERY_ADMIN: `admin:${adminPassword}` };
}

function startProcess(paths: Layout, adminPassword: string, logName: string): number {
  const child = Bun.spawn([paths.binary, "-c", join(paths.runDir, "config.json")], {
    cwd: paths.runDir,
    env: childEnvironment(adminPassword),
    stdout: Bun.file(join(paths.runDir, logName)),
    stderr: Bun.file(join(paths.runDir, logName)),
  });
  child.unref();
  writeFileSync(paths.pidFile, String(child.pid));
  return child.pid;
}

async function waitUntil(description: string, ready: () => Promise<boolean>): Promise<void> {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    if (await ready().catch(() => false)) {
      return;
    }
    await Bun.sleep(200);
  }
  throw new Error(`Timed out waiting for ${description}`);
}

async function jmap(
  adminPassword: string,
  methodCalls: unknown[],
): Promise<Record<string, unknown>[]> {
  const response = await fetch(`${MANAGEMENT_URL}/jmap`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      authorization: `Basic ${Buffer.from(`admin:${adminPassword}`).toString("base64")}`,
    },
    body: JSON.stringify({
      using: ["urn:ietf:params:jmap:core", "urn:stalwart:jmap"],
      methodCalls,
    }),
  });
  const body = (await response.json()) as {
    methodResponses: [string, Record<string, unknown>][];
  };
  for (const [name, result] of body.methodResponses) {
    if (name === "error" || result.notCreated !== undefined) {
      throw new Error(`Stalwart management call failed: ${JSON.stringify(result)}`);
    }
  }
  return body.methodResponses.map(([, result]) => result);
}

async function provision(
  adminPassword: string,
  accountPassword: string,
  certificate: { certificate: string; key: string },
): Promise<void> {
  const [domain] = await jmap(adminPassword, [
    ["x:Domain/set", { create: { domain: { name: DOMAIN } } }, "domain"],
  ]);
  const domainId = (domain as { created: { domain: { id: string } } }).created.domain.id;
  await jmap(adminPassword, [
    [
      "x:Account/set",
      {
        create: {
          account: {
            "@type": "User",
            name: ACCOUNT,
            domainId,
            credentials: { "0": { "@type": "Password", secret: accountPassword } },
          },
        },
      },
      "account",
    ],
    [
      "x:Certificate/set",
      {
        create: {
          certificate: {
            certificate: { "@type": "Text", value: certificate.certificate },
            privateKey: { "@type": "Text", secret: certificate.key },
          },
        },
      },
      "certificate",
    ],
  ]);
  const [listed] = await jmap(adminPassword, [
    ["x:NetworkListener/get", { ids: null, properties: ["name"] }, "listeners"],
  ]);
  const ids = Object.fromEntries(
    (listed as { list: { id: string; name: string }[] }).list.map((l) => [l.name, l.id]),
  );
  await jmap(adminPassword, [
    [
      "x:NetworkListener/set",
      {
        destroy: ["smtp", "pop3s", "sieve", "https"].map((name) => ids[name] as string),
        update: {
          [ids.http as string]: { bind: { "127.0.0.1:8080": true } },
          [ids.imaps as string]: { bind: { [`127.0.0.1:${PORTS.imapTls}`]: true } },
          [ids.submissions as string]: { bind: { [`127.0.0.1:${PORTS.smtpTls}`]: true } },
        },
        create: {
          imap: {
            name: "imap",
            protocol: "imap",
            bind: { [`127.0.0.1:${PORTS.imapStartTls}`]: true },
            useTls: true,
            implicitTls: false,
          },
          submission: {
            name: "submission",
            protocol: "smtp",
            bind: { [`127.0.0.1:${PORTS.smtpStartTls}`]: true },
            useTls: true,
            implicitTls: false,
          },
        },
      },
      "listeners",
    ],
  ]);
}

const PROBE_DEADLINE_MS = 5000;

function readCapabilities(
  caCertificate: string,
  credentials?: { username: string; password: string },
): Promise<string[]> {
  return new Promise((resolveCapabilities, reject) => {
    const socket = connect({
      host: "127.0.0.1",
      port: PORTS.imapTls,
      ca: caCertificate,
      servername: "localhost",
    });
    socket.setTimeout(PROBE_DEADLINE_MS, () => {
      socket.destroy(new Error("IMAP capability probe timed out"));
    });
    let received = "";
    let loginSent = false;
    let settled = false;
    const finish = (outcome: () => void): void => {
      if (!settled) {
        settled = true;
        outcome();
      }
    };
    const capabilitiesIn = (text: string): string[] =>
      /\[CAPABILITY ([^\]]+)\]/.exec(text)?.[1]?.split(" ") ?? [];
    socket.on("data", (chunk) => {
      received += chunk.toString("utf8");
      if (!received.includes("\r\n")) {
        return;
      }
      if (credentials === undefined) {
        finish(() => resolveCapabilities(capabilitiesIn(received)));
        socket.end();
      } else if (!loginSent) {
        loginSent = true;
        received = "";
        socket.write(`a1 LOGIN "${credentials.username}" "${credentials.password}"\r\n`);
      } else {
        const reply = received.split("\r\n").find((line) => line.startsWith("a1 "));
        if (reply !== undefined) {
          finish(() =>
            reply.startsWith("a1 OK")
              ? resolveCapabilities(capabilitiesIn(reply))
              : reject(new Error(`IMAP login was refused: ${reply}`)),
          );
          socket.end();
        }
      }
    });
    socket.on("error", (error) => finish(() => reject(error)));
    socket.on("close", () =>
      finish(() => reject(new Error("IMAP connection closed before the probe finished"))),
    );
  });
}

async function isHarnessProcess(paths: Layout, pid: number): Promise<boolean> {
  const ps = Bun.spawn(["ps", "-ww", "-p", String(pid), "-o", "command="], {
    stdout: "pipe",
    stderr: "ignore",
  });
  const command = await new Response(ps.stdout).text();
  await ps.exited;
  const executable = command.trim();
  return executable === paths.binary || executable.startsWith(`${paths.binary} `);
}

export async function stop(paths: Layout): Promise<void> {
  if (!existsSync(paths.pidFile)) {
    return;
  }
  const pid = Number(readFileSync(paths.pidFile, "utf8"));
  if (!(await isHarnessProcess(paths, pid))) {
    rmSync(paths.pidFile);
    return;
  }
  process.kill(pid, "SIGTERM");
  await waitUntil("Stalwart to stop", async () => !(await isHarnessProcess(paths, pid)));
  rmSync(paths.pidFile);
}

export async function start(repositoryRoot: string): Promise<Endpoint> {
  const paths = layout(repositoryRoot);
  await stop(paths);
  await ensureBinary(paths);
  try {
    return await launch(paths);
  } catch (error) {
    await stop(paths);
    throw error;
  }
}

async function launch(paths: Layout): Promise<Endpoint> {
  rmSync(paths.runDir, { recursive: true, force: true });
  mkdirSync(paths.runDir, { recursive: true });
  writeFileSync(
    join(paths.runDir, "config.json"),
    JSON.stringify({ "@type": "RocksDb", path: join(paths.runDir, "data") }),
  );
  const certificate = await generateCertificate(paths.runDir);
  const adminPassword = randomBytes(16).toString("hex");
  const accountPassword = randomBytes(16).toString("hex");

  startProcess(paths, adminPassword, "first-start.log");
  await waitUntil(
    "the management API",
    async () => (await fetch(`${MANAGEMENT_URL}/healthz/live`)).ok,
  );
  await provision(adminPassword, accountPassword, certificate);
  await stop(paths);

  startProcess(paths, adminPassword, "server.log");
  await waitUntil(
    "the IMAP listener",
    async () => (await readCapabilities(certificate.certificate)).length > 0,
  );

  const endpoint: Endpoint = {
    version: STALWART_VERSION,
    host: "127.0.0.1",
    ports: PORTS,
    username: `${ACCOUNT}@${DOMAIN}`,
    password: accountPassword,
    caCertificate: join(paths.runDir, "cert.pem"),
    imapCapabilities: await readCapabilities(certificate.certificate, {
      username: `${ACCOUNT}@${DOMAIN}`,
      password: accountPassword,
    }),
  };
  writeFileSync(paths.endpointFile, JSON.stringify(endpoint, null, 2));
  return endpoint;
}
