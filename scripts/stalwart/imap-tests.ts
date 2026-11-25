import { layout, start, stop } from "./server";

export async function testImap(repositoryRoot: string): Promise<number> {
  const endpoint = await start(repositoryRoot);
  try {
    const tests = Bun.spawn(
      ["cargo", "test", "--locked", "-p", "hotkey-imap", "--test", "stalwart", "--", "--ignored"],
      {
        cwd: repositoryRoot,
        env: {
          ...process.env,
          HOTKEY_STALWART_CA: endpoint.caCertificate,
          HOTKEY_STALWART_USERNAME: endpoint.username,
          HOTKEY_STALWART_PASSWORD: endpoint.password,
          HOTKEY_STALWART_IMAP_TLS_PORT: String(endpoint.ports.imapTls),
          HOTKEY_STALWART_IMAP_STARTTLS_PORT: String(endpoint.ports.imapStartTls),
        },
        stdout: "inherit",
        stderr: "inherit",
      },
    );
    return await tests.exited;
  } finally {
    await stop(layout(repositoryRoot));
  }
}
