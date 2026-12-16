# Modular shortcut system

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

The user approved the [shortcut design](../shortcut-system.md) and implementation:
provider-independent Superhuman/default, Gmail and Outlook-web presets; shared UI
command catalog; context-aware resolution; per-preset durable overrides;
validated recording/reassignment; native input protection; sequence hints and
cancellation; repeat policy and accessible single-character disablement. This
catalog does not adopt a Rust engine registry or public scripting/plugin API.
The implementation uses existing dependencies and keeps unavailable mail actions
and session-only previews explicit.
