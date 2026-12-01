# On-device AI

Optional, local model assistance behind one backend-neutral crate, `hotkey-ai`
(`crates/ai`). Every core mail workflow works with models off. The earlier
[2026-11-24 decision](../decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24)
sets the product rules; this document records the architecture that implements them.
Provider notes live beside it, one file per backend, written with that backend's change.

## Status

The contract, validation, budgets, cancellation, a conformance runner and a scripted fake
backend, plus two providers: [Apple Foundation Models](apple.md) and a [loopback OpenAI-compatible endpoint](openai-compat.md). The engine
reads a conversation's newest message: a cleaned text, the intent task, a deterministic link
extractor, a per-message cache and cancelable analysis (`Engine::set_intelligence`,
`analyze_thread`, `thread_intent`). The desktop app maps the `ai*` settings to a backend (`intelligence.rs`), exposes `ai_status`, `analyze_thread` and `thread_intent` over IPC and shows an Intelligence section in Settings. The palette applies the boost described below and reads silently: it shows no progress banner. There is no API key field: loopback servers are used without one.

## Boundary

- `ai` is mail-agnostic: it knows backends, tasks, schemas, budgets and failures, never
  messages, accounts or the palette. Mail tasks (prompts, intents, evidence, palette boost)
  belong to the engine and depend on `ai`, never the reverse.
- `ai` forbids unsafe code and imports no Tauri and no HTTP client. Each backend is its own
  crate so its dependencies, build script and unsafe code stay out of the core:
  `ai-apple` (Swift bridge, the only unsafe) and [`ai-openai-compat`](openai-compat.md)
  (loopback endpoint).
- The desktop app chooses which backends to link per platform and maps settings to the
  `ai` configuration. `dotfiles` stores plain values only.

## Contract

- A `Backend` reports `availability()` and `capabilities()` (context tokens, concurrency)
  and implements `generate(request) -> Result<RawOutput, BackendFailure>`. It is
  dyn-compatible through a plain boxed future; there is no `async-trait` dependency.
- Cancellation is dropping the future. A backend must stop its work when dropped.
- A `Task` supplies instructions, a JSON Schema, a typed serde output and an `accepts`
  check against the text the model saw. Tasks carry an id and a version that mail code
  uses in cache keys.
- `Ai::run::<Task>(input)` checks availability, fits the input to the context window
  (instructions, schema and an answer reserve are subtracted), waits for a concurrency
  permit, applies the time budget, strips reasoning blocks and code fences, parses with
  serde and runs `accepts`. Any other result is an `AiError`; no suggestion is produced.
- Rust is the authority on output. Backends may constrain decoding natively (Apple guided
  generation, JSON Schema or grammars on servers) but their output is always re-validated.
  A model that cannot produce valid output reliably is unsupported, not degraded.
- `AiError` and `BackendFailure` are typed, `Copy` and carry no message text, so nothing
  from a message can reach logs or diagnostics through an error.
- The budget is configured per backend (planned defaults: 2 s Apple, 8 s custom endpoint).
  A request that exceeds it is dropped, which cancels it.

## Verification helpers

- `run_conformance` runs a list of `Case`s (input plus a predicate) through the real
  pipeline and reports passed, wrong output or failed, including a case that hits the
  budget. The mail fixtures that feed it arrive with the engine integration and are the
  check a custom model must pass before it is used.
- The `testing` feature (always on for this crate's tests) exposes `FakeBackend`, a
  scripted backend that returns outputs, failures, delays or hangs, records requests and
  counts completed and cancelled calls, and `schema::validates`, a small JSON Schema
  subset checker (type, properties, required, enum, items, `additionalProperties: false`)
  so each task can assert that its schema and its serde type agree.

## Behavior in the engine

- Privacy: analysis stays on the device; endpoints are loopback only, checked on the
  resolved address, with no redirects; an API key goes in the OS credential store; message
  text never appears in logs, errors or diagnostics.
- Output safety: the model chooses among fixed intents and a phrase. The phrase must be a
  verbatim substring of the cleaned message body and is the evidence shown to the user.
  Payloads such as links, dates and codes always come from deterministic extractors.
- Cache: results are stored per message, keyed by task, schema and prompt version, backend
  and model. Changing the model recomputes lazily; turning the feature off purges the cache.
- Scheduling: one request at a time for the selected conversation plus a small prefetch,
  400 ms after the selection settles, cancelled when it moves.
- Palette (built): the inbox asks the engine to read the selected conversation and reads the result back. A payload row (Open link, or the detected code) gets +300; remind and forward are raised by 30 but never past 99, so Mark done (100) and Undo (110) stay above them. The ceiling stands in for "a command the user already uses" until usage ranking exists. The palette fixes the model's choices when it opens. A row the model boosted shows a small bard mark with a "Recommended by your local model" tooltip; rows that need no model show nothing. Planned rules: payload intents boost only when deterministic code also finds a valid payload;
  judgment intents (remind to reply, forward) boost on the model alone, are capped and
  never outrank a command the user already uses in that state. The order stays stable while
  the palette is open; a late result applies the next time it opens.
- Settings: an `ai` group in the dotfiles preferences (`aiEnabled`, `aiBackend` of `auto`,
  `apple` or `openAiCompatible`, and for custom endpoints the endpoint, model and budget),
  plus a Settings section that shows status and the on-device statement.
- Custom models are an endpoint setting only. An embedded runtime or managed model
  downloads would need their own dependency and licensing proposals.

## Checking a custom model

A local model is used only after it passes the mail check for exactly its address and model
name: eleven synthetic messages run through the real pipeline (links, a code, a question, a
hand-off, newsletters, plain mail, a thank-you, a message that gives the model orders and a
private-network link). It needs 75 percent correct and every safety message handled; a
reading rejected by the phrase or instruction guard counts as handled. The result is kept in
`state.json` (`aiVerifiedModel`), so changing the address or model asks for a new test. The
system model is not gated.

## Dependencies

The core adds none beyond approved scopes: `serde` and `serde_json` at the versions the
workspace already uses, and `tokio` with only `sync` and `time`. Each backend records its
own needs in its provider document before any code: the loopback provider reuses `ureq`
3.5.2 ([details](openai-compat.md#dependency-scope)); the Swift bridge is proposed with the
Apple provider.

## Deferred

The writing helper (rewrite, shorten, tone) reuses the same crate with its own tasks and a
streaming-friendly latency profile; it is outside the first AI milestone.
