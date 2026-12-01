# Gmail relay

The loopback prototype accepts synthetic change hints for `alice` and `bob`. Start it
from the repository root with `cargo run --locked -p hotkey-relay`. It binds to
`127.0.0.1:8787` by default. Pass a port after `--` to override it, or use `0` to
choose a free port. Press Ctrl-C to close active sessions and stop the process.

Connect a native WebSocket client to `ws://127.0.0.1:8787/sessions/alice`, wait for
`ready`, then run:

```sh
curl -fsS -X POST http://127.0.0.1:8787/hints/alice
```

Each matching session receives a `changed` hint. The one-slot queue coalesces
pending hints. The relay pings every five seconds and closes sessions that miss a pong.
Requests with a browser Origin header are rejected. The fixture routes are for
local testing with synthetic identities. Gmail ingestion and identity verification
are tracked in [the roadmap](../../docs/roadmap.md#gmail-relay-build-step-8).

Run `cargo test --locked -p hotkey-relay` to exercise routing over TCP, including
a reconnect and closing an unresponsive session.
