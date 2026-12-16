# Account foundation design

Date: 2026-11-17

The user confirmed the [account foundation design](../account-foundation.md)
and requested implementation. First prove connect/restart/recover for one Gmail
development account, with multiple-account identity modeled from the start.
Rust coordinates durable account metadata, OS credentials and safe typed status
observation. Connection, authentication and synchronization are separate status
dimensions, delivered through generated IPC snapshots and pushed updates.
Disconnect preserves local work; removal is separately destructive. Authentication
attempts are bounded/cancellable and late callbacks cannot reconnect an account.
SQLx with checked queries and committed offline metadata is the preferred wrapper
candidate. Exact dependencies require separate approval; the existing synthetic
storage validation gate still precedes production database adoption.
