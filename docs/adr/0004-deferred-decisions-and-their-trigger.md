# Deferred decisions and their trigger

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

- HTML integration: production isolation and interaction validation.
- Persistence/search adoption and concurrency implementation: validate the
  [provisional storage direction](../engine/storage.md) and approve concrete
  dependencies before implementation. Gmail uses the REST API and IMAP shapes the adapter contract; see the [email engine design](../engine/README.md).
- Gmail authentication and distribution constraints: current official documentation research in M2.
- Exact license: dependency review before public distribution.
- Memory/CPU budgets: production measurements.
- Minimum macOS version and supported hardware: production requirements, finalized before release.
- Signing, packaging, updates, rollback, and diagnostics policy: before public binary distribution.
  The [updater service design](../services/updater.md) records the agreed policy and remaining native release gates.
- Outlook account types: before the Outlook adapter.
- Extension runtime, sandboxing, and permission enforcement: before public extension support.
- Local model/runtime selection and distribution licenses: before AI implementation.
- Next desktop platform and JMAP implementation: demand and capacity review after the core release.
- Timeline: maintainer capacity and milestone evidence; no date currently promised.
