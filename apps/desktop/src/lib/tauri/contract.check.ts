import { commands } from "./generated/bindings";
export function verifyCommandContract() {
  commands.conversationPage({
    // @ts-expect-error A mailbox list names its account.
    scope: { kind: "mailbox", mailboxId: null },
    position: { kind: "newest" },
    limit: 25,
    unreadOnly: false,
  });
  commands.conversationPage({
    // @ts-expect-error IDs cross IPC as numbers, never arbitrary strings.
    scope: { kind: "mailbox", accountId: "provider-specific-id", mailboxId: null },
    position: { kind: "newest" },
    limit: 25,
    unreadOnly: false,
  });
  commands.conversationPage({
    scope: { kind: "unifiedInbox" },
    // @ts-expect-error Pages are found from a cursor Rust returned, not from an offset.
    position: { kind: "offset", offset: 25 },
    limit: 25,
    unreadOnly: false,
  });
  commands.conversationPage({
    scope: { kind: "unifiedInbox" },
    // @ts-expect-error A cursor can only request older conversations.
    position: { kind: "newerThan", cursor: "1.2.3" },
    limit: 25,
    unreadOnly: false,
  });
  // @ts-expect-error Settings must cross IPC as a generated structured value.
  commands.saveShortcuts("{}");
  // @ts-expect-error A stored draft is sent by the opaque ID Rust returned, not a number.
  commands.sendDraft(1, 5);
  // @ts-expect-error The undo window is a stored preference Rust applies, not a per-send argument.
  commands.sendDraft(1, "5", 30);
  commands.savePreferences(
    {
      version: 1,
      // @ts-expect-error Invalid themes are rejected before invocation.
      theme: "sepia",
      compact: false,
      animations: true,
      performanceMetrics: false,
      syncInspector: false,
      undoWindowSeconds: 10,
      pollIntervalSeconds: 60,
      uncertainRecheckSeconds: 60,
      draftPushDelaySeconds: 5,
    },
    {},
  );
  // @ts-expect-error A draft is saved for an account, with its stored ID or null to create it.
  commands.saveDraft({ to: "", cc: "", bcc: "", subject: "", body: "", inReplyTo: null });
  // @ts-expect-error Drafts are named by the opaque ID Rust returned, not a number.
  commands.discardDraft(1, 5);
  // @ts-expect-error The session preview was replaced by stored drafts.
  commands.updateDraft({ accountId: 1, to: "", subject: "", body: "" });
  // @ts-expect-error Outgoing messages are named by the opaque ID Rust returned, not a number.
  commands.undoSend(1, 5);
  // @ts-expect-error Stars change through the organize command, not a session toggle.
  commands.toggleStar({ accountId: 1, messageId: 1 });
  // @ts-expect-error Replies come from the engine's draft with a typed mode.
  commands.draftReply(1, 7, "reply-ish");
  commands.saveShortcuts(
    {
      version: 1,
      // @ts-expect-error Invalid preset names are rejected before invocation.
      preset: "unknown",
      singleKeys: true,
      overrides: { superhuman: {}, gmail: {}, outlook: {} },
    },
    { version: 1, preset: "gmail", singleKeys: true, overrides: {} },
    [],
  );
  commands.checkForUpdates();
  commands.downloadUpdate();
  commands.restartToUpdate();
  // @ts-expect-error The webview cannot select an endpoint or signing key.
  commands.checkForUpdates("https://example.test", "key");
  // @ts-expect-error Verification cannot be disabled by the caller.
  commands.downloadUpdate(false);
  // @ts-expect-error An unregistered command must not exist on the client.
  commands.sendRawMime();
}
