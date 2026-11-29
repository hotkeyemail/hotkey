# Shared Rust libraries

`engine/` owns the initial provider-neutral local mailbox query behavior. It is
independent of Tauri and external dependencies. Create further crates only when
real responsibilities justify a separate boundary.

`imap/` (package `hotkey-imap`) is the generic IMAP adapter, being built to the
[plan](../docs/engine/imap-provider.md). It connects over TLS, signs in and lists folders; it
does not implement the provider contract yet and the app does not use it.

`dotfiles/` (package `hotkey-dotfiles`) owns the files a person edits by hand and
keeps in a dotfiles repository, `config.toml` and `shortcuts.toml`: their schemas,
validation, the symlink-following atomic file store, comment-preserving edits, the
configuration directory rules and the commented default files, plus the
machine-local `state.json`. It has no Tauri and no async runtime so another front
end can reuse it; the desktop app enables its `specta` feature for generated types.
See the [decision](../docs/decisions.md#user-editable-config-files--2026-11-20).

`window-chrome/` is a small platform adapter, not part of the engine: it is the
workspace's only unsafe code (three AppKit calls: hiding the macOS window buttons, resizing a window around its center in one step, and setting its opacity)
behind safe functions, and depends on Tauri.

`ai/` (package `hotkey-ai`) is the backend-neutral on-device model contract: typed tasks
with validated output, time budgets, cancellation by drop and a scripted fake backend. It
knows nothing about mail or any one model and forbids unsafe code; each backend is a separate
crate. See the [AI design](../docs/ai/README.md).

`ai-openai-compat/` (package `hotkey-ai-openai-compat`) is the first `hotkey-ai` backend: a
loopback-only OpenAI-compatible chat endpoint (Ollama, LM Studio, llama.cpp server) over
`ureq`, with no redirects or proxies. See the [provider notes](../docs/ai/openai-compat.md).

`ai-apple/` (package `hotkey-ai-apple`) is the Apple Foundation Models backend: a small Swift
bridge built by `build.rs`, with its single audited unsafe module. It is a stub off macOS.
See [Apple provider](../docs/ai/apple.md).
