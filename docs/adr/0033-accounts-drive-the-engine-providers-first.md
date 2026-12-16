# Accounts drive the engine; providers first

Date: 2026-11-18

The user decided how the [email engine](../engine/README.md) joins the
existing account foundation:

- **Ownership:** the account lifecycle (desktop Rust, `app.sqlite`, Keychain,
  Google sign-in) decides whether an account exists and is authenticated; the
  engine owns everything about its mail. Lifecycle events drive the engine:
  recovery opens stores, a confirmed connect starts the worker, rejected
  credentials found during sync call `credentials_rejected`, disconnect pauses
  the worker before credentials are deleted, and removal discloses unsent work,
  is recorded as pending, deletes `accounts/<id>/` and then the row, with a
  startup sweep for interrupted removals.
- **Tokens:** the engine defines an access-token interface; desktop Rust
  implements it from the Keychain refresh token and the existing Google token
  client. Access tokens stay in memory and never cross IPC. The sign-in flow
  stays in desktop Rust; `crates/gmail` only consumes access tokens.
- **Status:** the synchronization dimension is added, fed by the engine, with
  online/offline derived from real engine requests.
- **Gmail consent at sign-in, full access:** sign-in requests
  `https://mail.google.com/` together with `openid email`, superseding the
  identity-only first milestone. Accounts connected with identity only must
  reconnect once. Full access is a restricted scope; official distribution needs
  Google's restricted-scope verification and security assessment, which must be
  researched before public release. Narrowing to `gmail.modify` can be revisited.
- **Demo accounts removed:** the synthetic demo accounts and `fixture-mail/`
  databases are removed so development starts directly with real providers.
  Ordinary tests stay account-free through the Gmail-like and IMAP-like fake
  providers. **Principle change, accepted by the user:** running the app for
  development now requires a Gmail development account; the earlier rule that
  local fixture-based development needs no provider account no longer holds for
  running the app. The IMAP adapter (M4) can restore account-free development
  with a local open-source IMAP server.
- **Order:** the Gmail adapter's read path is built right after the store moves
  into the engine, alongside the synchronization core, rather than after a
  fixture-only milestone.
