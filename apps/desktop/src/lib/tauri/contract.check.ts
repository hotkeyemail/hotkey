// Compile-only assertions: this module is not imported by the application.
import { commands } from "./generated/bindings";
export function verifyCommandContract() {
  // @ts-expect-error Missing required accountId must be rejected.
  commands.inbox({ position: { kind: "newest" }, limit: 25 });
  // @ts-expect-error IDs cross IPC as numbers, never arbitrary strings.
  commands.inbox({ accountId: "provider-specific-id", position: { kind: "newest" }, limit: 25 });
  // @ts-expect-error Pages are found from a cursor Rust returned, not from an offset.
  commands.inbox({ accountId: 1, offset: 25, limit: 25 });
  // @ts-expect-error Settings must cross IPC as a generated structured value.
  commands.saveShortcuts("{}");
  // @ts-expect-error Preview message targets must include their account.
  commands.toggleStar({ messageId: 1 });
  commands.saveShortcuts({
    version: 1,
    // @ts-expect-error Invalid preset names are rejected before invocation.
    preset: "unknown",
    singleKeys: true,
    overrides: { superhuman: {}, gmail: {}, outlook: {} },
  });
  // @ts-expect-error An unregistered command must not exist on the client.
  commands.sendMail();
}
