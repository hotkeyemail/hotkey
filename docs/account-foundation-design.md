# Account authentication, storage and status foundation

Status: consolidated design confirmed by the user, 2026-11-17. Implemented
2026-11-17 for persistence, lifecycle, recovery and status observation with
the macOS Keychain and Google OAuth adapters (identity scopes); see
[the decision record](decisions.md). Frontend subscription/UI remains; the live Google
run passed per the user's report on 2026-11-18. The user asked to start implementation. New dependencies retain their separate approval gate;
production storage adoption retains its measurement gate. Existing M0 acceptance
gaps remain open.

## First outcome

Connect one Gmail development/test account, restart Hotkey, and recover its
connected or reconnect-required state. Model multiple accounts from the start;
prove the first workflow with one account. Synchronization, sending and the full
mail schema follow. Ordinary development and tests remain provider-independent.

Complete the existing [storage experiment gate](storage-design.md) before adopting
production persistence. Account metadata alone cannot validate mail storage.
SQLx is the preferred wrapper candidate, subject to exact dependency approval,
linked SQLite assessment and measured results. Do not install or change manifests
until that proposal is approved. Experiment dependencies also need approval.

## Modules and their interfaces

| Module | Interface and behavior hidden inside |
| --- | --- |
| Account lifecycle | Connect, reconnect, cancel, disconnect and explicitly remove an account; coordinate durable metadata and OS credentials, identity matching and interrupted setup recovery. |
| Persistence | Typed domain reads and durable writes; hide SQLx types, connections, SQL, migrations, transaction policy and bounded scheduling. |
| Account-status observation | Initial snapshot and pushed updates; hide snapshot/update ordering, missed-update recovery and subscription cleanup. |

These are responsibilities, not instructions to create three crates or generic
traits. Keep mail rules and account concepts in the framework-independent engine;
desktop Rust owns OS credential integration, transport and persistence mechanics.
Keep Gmail-specific authorization and identifiers in its concrete adapter.
Place seams where behavior genuinely varies; do not add forwarding repositories
or an abstract database interface merely for hypothetical replacements.

Rust owns application state. TypeScript renders query snapshots and issues typed
commands. Generate commands, status types and safe failures through the existing
Specta exporter under desktop `lib/tauri`; do not duplicate transport types.
Frontend subscription logic belongs in a named `lib` folder, with presentation in
components and loading/navigation in routes. Use the existing centralized safe
error presentation.

## Identity and authentication lifecycle

- Use a stable internal account ID; email addresses are display data, not identity.
  Match Gmail accounts by verified Google identity. Connecting an already-known
  identity updates its existing record; reconnecting with another identity fails
  clearly without replacing the original account.
- One active authentication attempt per account. Repeated starts reuse the active
  attempt. Attempts have cancellation and a finite timeout. Cancellation, timeout
  and disconnect invalidate late callbacks. Also bound attempts for accounts that
  have not yet been identified.
- A connected result is acknowledged only after credentials and account metadata
  are both stored. SQLite and the OS credential store do not share a transaction;
  the lifecycle implementation must reconcile partial writes after interruption.
  Never infer success from opening the browser or receiving an authorization code.
- Credential rejection preserves cached mail and local work, marks reconnect
  required, and pauses operations needing authorization. Temporary network failure
  does not invalidate credentials.
- Disconnect stops provider access and deletes local credentials, preserving local
  mail and work. Remote revocation failures remain visible. Account removal is a
  separate destructive action that discloses local data loss, especially unsent
  drafts and pending operations.
- Secrets never cross IPC or enter diagnostics. OS credential-store access failure
  must remain distinguishable from rejected provider credentials.

The first live OAuth milestone targets development/test accounts. Research public
distribution requirements before choosing the implementation; development success
does not establish distribution readiness.

## Name, color, icon and order

Each account also stores how the person sees it: a name, a color, an icon, its place in
their order and when it was first connected (`accounts.name`, `color`, `icon`, `position`,
`connected_at`, migration `0002`). They belong to the account's lifetime and go with its row.
Rust owns the closed sets of colors and icons and the defaults a new account starts with
(Personal, Work, then Account N; the provider's color or the next free swatch; the provider's
icon), and writes them when the account is created, so an account never exists without an
identity. Names are unique ignoring ASCII case. Editing a name and reordering are
all-or-nothing writes that publish a new status revision. See
[the decision](decisions.md#account-identity-and-the-account-scoped-sidebar--2026-11-23).

## Responsive status

Represent independent dimensions rather than one mutually exclusive status:

| Dimension | Agreed conceptual states |
| --- | --- |
| Connection | Checking, online, offline |
| Authentication | Disconnected, connecting, authenticated, reconnect required |
| Synchronization | Idle, fetching, backing off, failed |

Authenticated means usable credentials are available, not that Google has just
validated them. Online means a recent successful provider request, not a guarantee
of current connectivity. Startup/unknown connectivity is checking. Use actual
request outcomes and OS network changes rather than continuous probe requests.
Distinguish temporary provider failures from network unavailability and credential
rejection. Status must never imply synchronization exists before fetching is
implemented.

Rust supplies a snapshot followed by pushed changes. Reconcile after subscription
reconnection or missed updates. The implementation must prevent updates between
snapshot and subscription from being lost, reject stale updates, bound buffering,
and release subscriptions on teardown. The wire mechanism, revision format and
queue bounds remain implementation details to specify and verify. A frontend
snapshot is not an authoritative account store; frontend timers must not invent
provider state.

## SQLx evaluation

Use checked macros for static queries, committed `.sqlx` metadata, offline ordinary
builds, and a metadata drift check against a disposable SQLite database built from
migrations. Typed row mapping alone does not validate SQL against the schema at
compile time. Keep dynamically composed queries limited and behavior-tested.

Assess SQLx, CLI, runtime features and the actual linked SQLite engine separately.
Disable unnecessary defaults and drivers. Retain the storage document's WAL-fix
requirement, FTS5 verification, durability settings, bounded concurrency and
foreground-priority experiments. Do not select a runtime or loosen durability
merely because the wrapper offers those options.

## Verification and delivery order

1. Confirm this consolidated design and prepare concrete dependency proposals.
2. Run the approved synthetic storage experiment; record measurements, recovery
   results and limitations before production adoption.
3. Implement durable account lifecycle and credential coordination with
   deterministic fault injection for interrupted writes and late callbacks.
4. Expose generated status snapshots/updates; test ordering, missed updates,
   account isolation, reconnect and cleanup through the observation interface.
5. Exercise the live development-account browser flow separately and opt-in;
   restart, rejection and network-loss behavior must match fixture tests.

Cover duplicate identities, reconnect mismatch, cancellation, timeout, disconnect
during authorization, credential-store failures, metadata write failures, partial
setup recovery and stale status delivery. Use real disposable SQLite databases for
persistence tests. Ordinary tests require no live provider account. Production
checks still include pinned rustfmt, warnings-as-errors Clippy, Rust/frontend tests,
binding drift, strict TypeScript, formatting and lint. Manual native responsiveness
and remaining M0 acceptance are not established by passing builds.

## Primary research references

- [Google desktop OAuth flow](https://developers.google.com/identity/protocols/oauth2/native-app).
- [Google stable identity and validation](https://developers.google.com/identity/openid-connect/openid-connect).
- [Gmail scopes](https://developers.google.com/workspace/gmail/api/auth/scopes).
- [Refresh-token expiration](https://developers.google.com/identity/protocols/oauth2#expiration).
- [Restricted-scope distribution requirements](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification).
- [SQLx checked queries and offline metadata](https://docs.rs/sqlx/latest/sqlx/macro.query.html).
- [SQLx 0.9.0 feature/dependency manifest](https://github.com/transact-rs/sqlx/blob/v0.9.0/Cargo.toml).

Research is not a completed dependency/security audit. Exact OAuth scopes,
callback and token-validation libraries, runtime choice, schema layout and recovery
write protocol require concrete proposals or implementation design before coding.
