# Command-driven engine candidate

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

*Adopted on 2026-11-18 by the [email engine design](0032-email-engine-design.md); the evaluation text below is kept for history.*

The user requested recording a command-driven engine as an interesting option
for Hotkey. The supplied Photocraft summary motivates evaluating shared command
dispatch across interaction surfaces; its implementation has not been inspected
or validated for Hotkey.

In M1, evaluate typed application commands shared by keyboard shortcuts, menus
and UI controls, with behavior owned by the Rust engine independently of the UI
framework and provider adapters. Start with concrete workflows such as archive,
move and save draft. Read-only queries and background synchronization need not
be forced through the same abstraction.

Before adoption, establish argument/result/error types, account and target
identity, provider capability checks, asynchronous completion and cancellation,
durable acknowledgment semantics, and operation-specific undo. In particular,
command acceptance must not imply successful persistence or provider completion;
uncertain sends must retain the existing recovery guarantees. Test the same
behavior without a UI and ensure email HTML cannot invoke application commands.

Prefer the smallest interface justified by those workflows. A string-ID registry,
serialization format, event sourcing, CLI, JSON control channel and MCP server
are not selected or added to release scope by this evaluation. Future automation
or extensions would require separate permission and exposure design. No new
dependency, crate layout or production implementation is authorized or required
by recording this candidate.
