# Responsibility-based organization and Rust authority

Date: 2026-11-17

The user requires desktop routes for routing/loading, components for presentation,
focused `lib` modules for reusable logic, generated Specta IPC under `lib/tauri`,
and shared exhaustive error presentation under `lib/error`. A broad frontend
application context must not become the authoritative owner of mail behavior.
Rust owns application data/rules; Router owns navigation; React owns presentation
and editing buffers. The independent engine and desktop adapter retain distinct
responsibilities. These standing principles are recorded in `AGENTS.md`.

The concrete migration plan, including the proposed
Rust-owned temporary star/composer state and typed shortcut settings migration,
was subsequently approved and implemented as recorded below. Session previews remain temporary;
this record does not adopt durable storage, dependencies or additional product
scope. The earlier local repository was inspected as an organizational reference,
including shortcomings to avoid; it is not adopted wholesale.
