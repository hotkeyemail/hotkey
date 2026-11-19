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
  // @ts-expect-error A message must be sent from an account.
  commands.sendMessage({ to: "", cc: "", bcc: "", subject: "", body: "" }, null);
  // @ts-expect-error Outgoing messages are named by the opaque ID Rust returned, not a number.
  commands.undoSend(1, 5);
  // @ts-expect-error A mailbox page names its account and mailbox.
  commands.mailboxPage({ position: { kind: "newest" }, limit: 25 });
  // @ts-expect-error Stars change through the organize command, not a session toggle.
  commands.toggleStar({ accountId: 1, messageId: 1 });
  // @ts-expect-error Replies come from the engine's draft with a typed mode.
  commands.draftReply(1, 7, "reply-ish");
  commands.saveShortcuts({
    version: 1,
    // @ts-expect-error Invalid preset names are rejected before invocation.
    preset: "unknown",
    singleKeys: true,
    overrides: { superhuman: {}, gmail: {}, outlook: {} },
  });
  // @ts-expect-error An unregistered command must not exist on the client.
  commands.sendRawMime();
}
