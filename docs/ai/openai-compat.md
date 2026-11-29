# OpenAI-compatible loopback provider

`crates/ai-openai-compat` (package `hotkey-ai-openai-compat`) runs the `hotkey-ai`
contract against a model server on the same machine that speaks the OpenAI chat
completions API: Ollama, LM Studio, the llama.cpp server and similar. It is how a user
brings a custom model, such as a DeepSeek variant, on macOS, Windows or Linux with no
embedded runtime. See the [architecture](README.md).

## Scope

- One request is `POST {endpoint}/chat/completions` with a system message (the task
  instructions), a user message (the cleaned text), `temperature` 0 and `stream` false.
  The answer is `choices[0].message.content`; anything else is a protocol failure.
- `Constraint::JsonSchema` (default) sends the task schema as a strict `response_format`.
  `Constraint::Prompt` sends no `response_format` and appends the schema to the system
  message, for servers that reject structured output. Either way `hotkey-ai` re-validates
  the result, strips reasoning blocks and code fences, and rejects anything off schema.
- Capabilities come from configuration: context tokens (default 4096) and one request at
  a time. Availability is always `Available`; an unreachable server surfaces on the first
  request as `Unavailable(Unreachable)`.
- The model must pass the conformance check before use. That runner is in `hotkey-ai`;
  the mail fixtures arrive with the engine integration.

## Privacy rules enforced here

- Loopback only. `Endpoint::parse` accepts `http://` with `localhost`, a `127.0.0.0/8`
  address or `[::1]`. It rejects `https`, userinfo, query and fragment, and every other
  host, including names that merely resolve to loopback.
- `localhost` is resolved at request time and every returned address must be loopback.
  The request then connects to that literal address, so a name cannot change between the
  check and the connection.
- Redirects are never followed, and the client ignores proxy settings from the
  environment (`ureq` reads them by default), so message text cannot be forwarded by a
  redirect or an `HTTP_PROXY`.
- Responses are limited to 1 MiB. The request timeout equals the task budget.
- An optional API key is sent as a bearer token. It is a printable-ASCII newtype whose
  `Debug` is redacted. Storage in the OS credential store belongs to the desktop layer.
- Errors are the typed `BackendFailure` values only: 400, 401, 403, 404 and 422 are
  `Refused`, 5xx and transport errors are `Transport`, a refused connection is
  `Unavailable(Unreachable)`, and any other status or body is `Protocol`. No server text
  or message content is carried.
- Plain `http` is acceptable only because traffic never leaves the device. Remote or LAN
  endpoints, and `https` to loopback with a private certificate, need a separate policy
  decision and are refused.

## Dependency scope

The crate adds no new crate to the lock file except itself.

| Dependency | Version and features | Use | License |
| --- | --- | --- | --- |
| ureq | 3.5.2, `default-features = false`, no TLS feature | Blocking HTTP/1.1 client for the loopback POST, run through `spawn_blocking` | MIT OR Apache-2.0 |

`ureq` 3.5.2 is already approved and adopted for the account, Gmail, glyphs and updater
crates ([account foundation](../account-foundation.md)). This is a new component using
the same version, so it is recorded here; the build resolves to the same packages already
in the lock file and needs no TLS because the endpoint is plain loopback. `serde_json` and
`tokio` (`rt` only, for `spawn_blocking`) use the workspace versions.

## Known limits

- Dropping a request cancels the future but not the blocking call. The thread ends when the
  server answers or the budget timeout fires, and the server may keep generating until
  then. One request at a time bounds the cost. An async client would close the socket on
  drop; it needs a new dependency decision and is deferred until measurements justify it.
- A server that rejects `response_format` returns 400 and shows up as `Refused`; the user
  switches to `Constraint::Prompt`. There is no automatic retry because retrying would
  send the text twice.
- No model digest is tracked. Changing the model name in settings is what invalidates
  cached results.
