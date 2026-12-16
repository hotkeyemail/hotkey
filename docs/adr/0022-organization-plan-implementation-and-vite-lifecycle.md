# Organization plan implementation and Vite lifecycle

Date: 2026-11-17

The user approved the organization plan, including
Rust-owned temporary star/composer state. `features/` and the mixed application
context are removed. Routes own loading/navigation, focused components own
presentation, and library modules own keyboard/error/transport logic. Generated
Specta commands/types live under `lib/tauri/generated`, with deterministic export
and drift checks retained. Rust desktop owns structured shortcut configuration
and bounded/validated JSON storage; the browser owns key interpretation and
context resolution. Unknown IPC failures use sanitized presentation messages.

The user also explicitly approved `@tailwindcss/vite@4.3.5` replacing the desktop
CLI and direct desktop `serde_json@1.0.154`; see the [assessment and resolved
adoption](../dependency-records.md#refactor-dependency-proposal). Tauri starts Vite directly, which owns
Tailwind CSS/HMR, eliminating `dev.ts` and intermediate generated theme CSS. Root
verification now includes frontend tests. Biome's non-null assertion rule again
matches the accepted strict policy. No production storage/provider integration
or durable draft acknowledgement is adopted.
