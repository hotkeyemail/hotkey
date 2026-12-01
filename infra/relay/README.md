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
local testing with synthetic identities. Gmail ingestion and desktop integration
are tracked in [the roadmap](../../docs/roadmap.md#gmail-relay-build-step-8).

Run `cargo test --locked -p hotkey-relay` to exercise routing over TCP, including
a reconnect and closing an unresponsive session.


## Google identity

Set `HOTKEY_RELAY_GOOGLE_CLIENT_ID` to the desktop OAuth client ID before starting
the relay. Connect to `ws://127.0.0.1:8787/sessions` with
`Authorization: Bearer <Google ID token>` in the upgrade headers. The relay
verifies the token against Google's public keys and closes the socket by the
token's expiry. This mode registers sessions for verified mailboxes and disables
both synthetic routes. Google key requests need network access.

The [desktop refresh check](../../docs/development.md) uses an isolated
Google OAuth client and development account.
