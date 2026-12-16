# Account foundation implementation

Date: 2026-11-17

The user reviewed the first synthetic storage probe and chose to proceed to real
code without extending it to the full measurement gate. Consequences:

- SQLx 0.9.0, Tokio 1.54.1 and the bundled SQLite 3.51.3 are production
  dependencies of desktop Rust (still absent from the engine). The measurement gate
  in [engine/storage.md](../engine/storage.md) is **not** satisfied: sustained mixed
  load, crash/interruption recovery, multiple accounts, checkpoint/FTS maintenance
  and native UI latency remain unmeasured and must be recorded before the mail
  schema is built on this choice.
- The shared `app.sqlite` holds only account metadata. Per-account mail databases
  and attachment files remain future work.
- Account rules (identity, state, recovery decisions) live in the engine; desktop
  Rust coordinates SQLite, credentials and provider through two seams. The OS
  credential store and the Gmail adapter are **not implemented**: their crates need
  separate approval, so the app ships inert placeholders that report themselves
  unavailable. No account can be connected yet.
- Status has connection and authentication dimensions only. Synchronization is
  omitted until fetching exists, so status cannot imply it.
- Unacknowledged setup is hidden, never reported as connected. Recovery repairs
  database/credential disagreements; an unreadable credential store never changes
  stored state and is distinguished from rejected credentials.
- Disconnect records owed revocation before deleting local credentials; a failed or
  interrupted revocation stays visible. Removal is refused if credentials cannot
  be deleted, so none are orphaned.
