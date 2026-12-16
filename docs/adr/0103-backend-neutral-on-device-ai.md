# Backend-neutral on-device AI

Date: 2026-11-29

The user wants on-device model assistance to run Apple Foundation Models or a custom model
on macOS, Windows and Linux. This supersedes the Apple-only wording of **On-device model**
in the [2026-11-24 decision](0079-context-aware-palette-reminders-and-on-device-suggestions.md);
its privacy, budget, scheduling and cache rules stand. The design is in [on-device AI](../ai/README.md).

- **Crates.** `ai` is mail-agnostic and forbids unsafe code. `ai-apple` holds the Swift bridge
  and the only unsafe code. `ai-openai-compat` talks to a loopback endpoint. The engine
  depends on `ai` alone; the desktop chooses backends.
- **Custom models** are an endpoint setting only: loopback addresses, checked on the
  resolved address, no redirects, no proxy, the key in the OS credential store.
- **Intents.** The model names one of `none`, `remind_to_reply`, `forward`, `open_link` or
  `copy_code` and a phrase that must appear verbatim in the cleaned newest message.
  Links come from a deterministic `https`-only extractor that refuses loopback and
  private targets, and codes from the signals layer. A payload intent with no payload
  gives nothing.
- **Palette weights** (desktop work still to come). A model-detected intent ranks above the
  predictive rows. Payload intents boost only with their payload; judgment intents
  (remind to reply, forward) boost on the model alone, are capped and never outrank a
  command the user already uses in that state. Order stays fixed while the palette is
  open; a late result applies the next time it opens.
- **Cache.** One reading per message, keyed by task version and a backend-and-model
  fingerprint; a change recomputes lazily and turning the feature off deletes every row.
- **Dependencies.** The engine adds `hotkey-ai`, `serde` and `serde_json` at the versions
  `ai` already uses; the backends' own needs are in their provider documents.
- **Deferred.** The writing helper, a streaming latency profile, per-script token
  estimates, and mail conformance fixtures for custom models.
