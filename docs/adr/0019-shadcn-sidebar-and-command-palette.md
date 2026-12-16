# shadcn sidebar and command palette

Date: 2026-11-17

The user approved cmdk 1.1.1 and adapted shadcn Base Lyra sidebar/command source.
Shared UI owns reusable primitives; desktop retains mailbox/account state and
command dispatch. The desktop sidebar remains fixed width, with scrollable content
and a separate footer. Native Tauri sidebar material plus a translucent CSS tint
provides macOS window blur; inbox and settings remain opaque. Reduced transparency
uses a solid sidebar. Native window configuration requires app restart.
Source hashes and adaptation boundaries are in `packages/ui/THIRD_PARTY.md`.
