# Coding standards

The rules every change is written and reviewed against. Language detail lives in [TypeScript](docs/typescript.md) and [Rust](docs/rust.md).

Every rule names how it is enforced. A rule enforced by a tool is an error with no baseline of tolerated violations. A rule enforced by review is checked by the reviewer, who asks for a change, not a follow-up. Where a rule's tooling is not configured yet, it says so and links the issue that tracks it.

## The domain

### Code uses the glossary's terms

Types, functions, columns and API fields use the terms in the [glossary](GLOSSARY.md). A concept the glossary lacks is added to it before it gets a name in code. A provider's own word, such as IMAP's "folder", is translated at the adapter boundary.

Enforced by: review.

### Provider identifiers stay in adapters

The engine owns mail state and rules and never parses a provider reference, cursor or identifier. Provider protocol behavior lives in adapters ([engine design](docs/engine/README.md)).

Enforced by: crate boundaries, and review.

### Secrets and mail content never reach logs or diagnostics

Logs, traces, metrics and errors never contain message content, addresses, tokens or credentials. Log internal identifiers instead. Production credentials live in the OS credential store; tests use synthetic fixtures.

Enforced by: review.

### Test mail is synthetic

Fixtures are written for the test or generated, never copied from real mailboxes, even when anonymized. Live-provider checks are opt-in.

Enforced by: review.

## Behavior

### Work is persisted before it is acknowledged

Drafts and queued changes are durable before success is shown. Uncertain sends are reconciled before any retry, and recovery states are visible. A draft shows as saved only after `save_draft` succeeds.

Enforced by: tests with fake providers for each failure and recovery path, and review.

### Matching on a union or enum names every member

A `switch` on a union or `match` on an enum lists each member, so adding one fails the build until every site decides what to do. Failures from Rust cross IPC as exhaustive generated types, with a safe fallback for unknown transport failures.

Enforced by: the type check for TypeScript; review for Rust, until the Clippy `wildcard_enum_match_arm` rollout lands ([#193](https://github.com/hotkeyemail/hotkey/issues/193)).

### Failures are never silently dropped

A failure is handled for the specific expected case or passed to the caller. Dropping one on purpose is logged with the reason. Raw diagnostics never reach the UI.

Enforced by: Biome and Clippy's correctness lints, and review. Stricter frontend rules are tracked in [#194](https://github.com/hotkeyemail/hotkey/issues/194).

### Expensive work stays off the UI thread, with bounds

Queues and concurrency are bounded, and workers have cancellation and shutdown paths. Locks are released before awaiting.

Enforced by: review.

### Email content is isolated

Email scripting is disabled, remote images are blocked by default and rendering is isolated from app commands.

Enforced by: review, and the native isolation checks recorded in [development](docs/development.md).

### Dependencies are approved before they are added

Adding, upgrading, replacing or installing an external dependency, tool, service or vendored code needs explicit approval with exact version, source, license, costs and verification. The index is [dependencies](docs/dependencies.md).

Enforced by: review, and the audit workflow for advisories.

## Structure

### Modules are deep

A module offers a small interface over a large implementation. A module that mostly forwards calls to another adds an interface without adding behavior. Dependencies are passed in, and results are returned rather than produced as side effects where possible. Shared crates exist only for concrete boundaries.

Enforced by: review.

### React stays declarative

No `useEffect` in new code. Prefer event handlers, derived state, TanStack Query and explicit state transitions. If an integration cannot, surface the design tradeoff before adding one. Avoid `setTimeout`, `setInterval` and `requestAnimationFrame`; order work with state transitions, query invalidation, CSS transitions or platform APIs.

Enforced by: review.

### Frontend layers keep their direction

`lib/` is React-free and shared by two or more features. Hooks live in the feature that uses them, one per `use-<name>.ts` file. Detail in [TypeScript](docs/typescript.md#frontend-layout).

Enforced by: Biome `noRestrictedImports` on `lib/`, and review for the rest.

### Every lint suppression gives its reason

A suppression names the rule and says why it is wrong for that line. A suppression of a whole category is not accepted.

Enforced by: Biome's suppression comment checks.

## Documentation

### Public items and modules are documented

Public Rust items and modules carry a doc comment. Its first sentence fits on one line and says what the item is or does; the rest covers errors, panics and limits. Exported TypeScript functions have explicit types.

Enforced by: review, until `missing_docs` is enabled ([#193](https://github.com/hotkeyemail/hotkey/issues/193)).

### Comments explain why, never what or how it came to be

An inline comment explains what the code cannot: an RFC section, a provider quirk, a platform limit. It never restates the code or narrates its history. Rationale for decisions goes in an [ADR](docs/adr/README.md).

Enforced by: review.

### Documentation has one home per fact

Each document answers one question; others link to it. Update the owner as [CONTRIBUTING](CONTRIBUTING.md#documentation) lists, and keep prose short enough to read in five minutes.

Enforced by: review.

## Testing

### Tests check behavior through the public interface

A test uses a module the way its callers do. Mock only at system boundaries. Never mock Hotkey's own modules; change the interface if something is hard to test. Consequential failure and recovery paths use fake providers.

Enforced by: review.

### Every test can fail for a bug you can name

Name the plausible bug a test catches before writing it. A test that restates a constant or repeats the code's own logic passes by construction. Fixes ship with a regression test.

Enforced by: review.

## Languages

- [TypeScript and React](docs/typescript.md)
- [Rust](docs/rust.md)
