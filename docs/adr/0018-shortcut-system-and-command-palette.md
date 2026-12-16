# Shortcut system and command palette

Date: 2026-11-26

Status: accepted

## Context

Hotkey needs consistent keyboard behavior across providers and a way to discover commands in the current mail context. Shortcut settings also need to preserve users' explicit bindings as presets evolve.

## Decision

- Rust owns the stored shortcut schema and validates and persists settings. Browser code interprets key events, resolves context, protects native input, and handles key sequences. Use provider-independent presets for Superhuman (the default), Gmail, and Outlook for Mac desktop. Preserve explicit per-preset overrides. Support disabling single-key shortcuts. Require an acknowledged save and guard against leaving settings with unsaved edits.
- Use one command definition for keyboard and palette actions that overlap. The palette can also expose actions with no keyboard binding. Search matches names and aliases with stable relevance ordering. With an empty search, contextual actions appear before global ones. The keyboard and palette share eligibility rules. Hide irrelevant actions and explain why relevant but unavailable actions cannot run. Keep an accessible dialog name, contain focus while the palette is open, and return focus when it closes. Keep ranking independent of usage and collect no command usage data.
- Use the palette for creating, renaming, and deleting folders and for choosing move destinations. Carry account and folder context from the invoking surface and prompt for a target when the active context does not supply one. Require explicit delete confirmation. Preserve entered values on failure and reuse a destination already created if the subsequent move fails.
- Send archive, trash, and read-state actions from the keyboard, palette, and reader toolbar through the single `organize_message` IPC path. Refresh affected data from Rust, including after a transport failure.

## Consequences

Changes to command eligibility affect both keyboard and palette dispatch. Folder workflows must retain enough state to recover when a provider operation partially succeeds. Detailed mappings and key behavior live in the [shortcut system design](../shortcut-system.md).
