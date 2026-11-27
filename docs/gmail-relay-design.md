# Gmail relay design

Status: implementation design for review, 2026-11-18. The accepted baseline is
[the email engine design](email-engine-design.md#change-notifications-and-the-gmail-relay)
and the M3 milestone in [the roadmap](roadmap.md#m3--reliability-the-relay-and-the-first-release).
The [research](gmail-relay-research.md) contains cost assumptions and alternatives.
A small VPS or similar host is the intended deployment direction; no provider,
dependency, Google Cloud billing account, or change from pull to push is approved
by this document.

## Purpose and constraints

Deliver timely Gmail change hints to connected desktops without making a hosted
Hotkey account or relay necessary for mail. The desktop owns Gmail credentials,
watch registration and synchronization. The relay never fetches mail or holds
Gmail tokens. It is an open-source Rust application in `apps/relay`, runnable
locally. One instance with in-memory routing is the initial deployment target;
there is no database or cross-instance routing in this design.

Notifications are advisory: Google may drop or delay them, the relay may drop them,
and a successful delivery is not proof of synchronization. A desktop always
reconciles against Gmail using its own durable cursor and continues safety polling.
The relay must not log email addresses, history IDs, tokens, bodies or subjects.
The operator can nevertheless observe mailbox activity and timing; document this
privacy cost and the disable control before release.

## Flow

1. The desktop registers `users.watch` for the configured topic using the Gmail
   account's own credential, and renews it daily. The topic and OAuth client must
   belong to the same Google Cloud project.
2. Gmail publishes a notification to Pub/Sub. The relay pulls it, acknowledges
   it promptly, and routes a generic change hint to currently connected sessions
   for the matching mailbox. No connected session means the hint is dropped.
3. A desktop authenticates its WebSocket using a Google ID token. The relay
   verifies the token and associates that connection with the verified mailbox.
   The client uses heartbeats and reconnects with backoff when the stream fails.
4. On a hint, reconnect, or safety poll, the desktop schedules incremental Gmail
   synchronization. Multiple hints can collapse into one pending sync; the
   cursor, not a hint's history ID, determines where recovery starts.

The relay provides at-most-once *forwarding per received delivery*, not end-to-end
exactly-once delivery: Pub/Sub can redeliver, and hints can be duplicated or lost.
Acknowledging before forwarding deliberately permits loss. Never acknowledge a
hint as synchronized merely because it was received.

## Modules and seams

### Relay ingress

Its interface is a stream of validated mailbox-change notifications and an
acknowledgement operation. The production adapter consumes Pub/Sub using a
least-privilege subscriber identity; an in-memory adapter supplies deterministic
inputs and failures in tests. The implementation owns bounded intake, parsing,
acknowledgement and reconnect/backoff. Invalid payloads are acknowledged and
counted without logging their content, to avoid poison-message retry loops.
Temporary subscriber failures are observable and retried with bounded backoff.
Shutdown stops intake and releases resources; an interruption can lose hints.

### Session authentication and routing

The externally visible interface accepts an authenticated connection and routes a
mailbox change to its matching live connections. Authentication verifies Google
signature using cached public keys, issuer, configured audience, expiry and
verified email; reject invalid or unverifiable tokens before registering a session.
Key rotation and bounded refresh must work without allowing a key-fetch storm.
The existing desktop ID-token parsing is not sufficient for tokens received from
clients because it does not verify signatures.

The router owns connection registration, removal, bounded per-session queues and
fan-out. Slow or disconnected clients are dropped rather than blocking ingress;
clients recover by polling. Match verified email to the notification address
case-insensitively; an unmatched or changed address gets no hints. The Google
subject is the stable account identity, but cannot alone route a notification that
contains an email address. Never trust a mailbox address supplied independently by
the client. Multiple devices for a mailbox each receive a hint when connected.
Keep authentication and routing details inside this module, rather than exposing
its maps or token claims to callers.

The WebSocket protocol must be versioned and contain only a generic change hint,
heartbeat and close/error semantics; it must never carry Gmail credentials or mail.
Use TLS in production, bound message sizes, handshake time, connections and queues,
and limit per-IP and per-mailbox connections. Do not put tokens in URLs or logs.
Specify the exact handshake and token-refresh mechanism before implementation;
account for logs at the TLS proxy as well as the relay. Reject excess connections
and make clients back off with jitter. Session lifetime and re-authentication are
open decisions, not a promise that an expired token remains authorized indefinitely.

### Desktop notification channel

Its interface reports channel health and requests a sync for an account. Desktop
Rust owns connection transport, watch renewal, credential access, cancellation and
backoff. The engine owns synchronization policy and the provider-independent
meaning of a change hint; Gmail-specific watch and history behavior stays in the
Gmail adapter. React observes typed status and settings and is not the authority
for mail or connection state.

When disabled, disconnected, unhealthy, or unable to renew a watch, report the
appropriate safe status and poll. Restore the channel with bounded jittered
backoff. A quiet mailbox is not evidence of failure: use connection and heartbeat
health, not absence of mail hints, to detect failure. Always retain a safety poll.
On reconnect request reconciliation even if no hint arrives. Serialize or
coalesce sync requests per account, and cancel background work on shutdown or
account removal. Never let one account's failure block another.

### Configuration and operation

Official builds carry the official OAuth client, topic and relay URL, enable the
relay by default and offer a disable setting. Self-hosted builds default to polling;
operators provide their own matching OAuth client, topic and relay configuration.
Document local fake-based development separately from opt-in live Google testing.
The production host needs TLS, a least-privilege subscriber credential or identity,
resource limits, automatic restart, health monitoring, updates, and a rollback
procedure. Do not commit credentials. Expose aggregate counts and health without
mailbox identifiers or sensitive data; alerts should cover disconnects, backlog,
resource exhaustion and cost. One node is a single point of failure, mitigated by
polling, not high availability.

## Proposed Rust implementation

The following is an implementation proposal, not dependency approval. Use the
workspace's pinned Rust toolchain, edition and lint configuration. Tokio is
already approved for desktop Rust; adding it to the relay, plus any HTTP,
WebSocket, JWT or Pub/Sub dependencies, still needs a concrete scope and approval.
Evaluate maintained, open-source candidates against the repository dependency
policy before changing manifests. No new generic shared crate is justified yet.

```text
apps/relay/
  Cargo.toml               # workspace member, workspace lints
  src/
    main.rs                # config, process exit, signal wiring
    lib.rs                 # composition and run lifecycle
    config.rs              # validated configuration and limits
    ingress.rs             # Pub/Sub adapter, parsing and acknowledgement
    identity.rs            # Google token verification and key cache
    sessions.rs            # registry and hint fan-out
    transport.rs           # HTTP upgrade and WebSocket session lifecycle
    observability.rs       # safe aggregate health and counters
  tests/
    relay_flow.rs          # public behavior with local fakes and sockets
```

This is an initial layout, not a mandate to create empty files. Keep modules
private by default; expose only a small runner and testable entry points. Put
focused unit tests next to their implementation. Inherit `unsafe_code = forbid`;
no production `unwrap()`, and use typed errors with sanitized external messages.
Do not derive `Debug` on credentials, tokens or mailbox-bearing structures unless
it redacts their contents. Do not log third-party error chains without sanitizing.

### Process and ownership

`main` loads validated configuration, starts the runtime and passes shutdown to
`run`. `run` constructs the subscriber, identity verifier, session registry and
listener, then supervises their tasks. A `JoinSet` tracks long-lived tasks and
connection tasks; inspect every result. An unexpected listener or subscriber
termination makes readiness false and causes bounded restart or process failure,
not silent success. Stop accepting connections and deliveries on shutdown, cancel
sessions, allow a bounded drain, then abort and join remaining tasks. Explicitly
check cancellation safety of each selected I/O operation; abandoning an in-flight
ack can lead to redelivery and abandoning a hint can lose it, both acceptable.

Use one bounded semaphore for pre-authentication handshakes and another for active
sessions. A session owns its socket and a bounded notification receiver. The
registry holds a map from an internal normalized mailbox key to session IDs and
senders. Registration returns a guard whose drop unregisters the exact session;
all close, timeout and cancellation paths release its permit and guard. Registry
operations are short and synchronous: copy sender handles while holding a lock,
release it before any network operation or await, then use nonblocking sends.
A full queue may coalesce an already pending hint; if the writer is stalled,
close the session so the client detects failure and polls. Never spawn one task
per hint. Start with one-slot hint queues and configurable connection, inbound
message, handshake and subscriber in-flight limits; validate nonzero and upper
bounds on startup, measure and tune them before deployment.

### Ingress and acknowledgement contract

The subscriber adapter receives a bounded batch of deliveries, each with opaque
acknowledgement data and bounded payload bytes. Parse the Pub/Sub envelope and
Gmail data into a private `MailboxKey`; discard the history ID immediately. An
invalid or oversized delivery is classified as malformed and acknowledged, with
only an aggregate counter. For a valid delivery, submit acknowledgement before
attempting fan-out. If acknowledgement fails or its outcome is unknown, still
make at most one fan-out attempt for that received delivery and record a safe
failure counter: Pub/Sub may redeliver, so duplicate hints are expected. Bound ack
latency and in-flight work; never wait indefinitely on a slow socket. The fake
subscriber controls delivery, acknowledgement results and disconnects, so tests
can assert these observable outcomes without depending on Google.

### Authentication and wire protocol proposal

Use one WebSocket per account. A native desktop opens `GET /v1/stream` over TLS
with `Authorization: Bearer <Google ID token>`; the reverse proxy must redact the
header, and the listener must be reachable only through the trusted TLS proxy in
production. The server validates the token before upgrade: allowlisted algorithm,
signature and key ID, Google issuer, configured audience, expiry, verified email,
and bounded token size. Treat invalid or unavailable verification as rejection;
never accept a token from a client using desktop's unsigned identity parser. Cache
Google keys with bounded size and lifetime, one shared refresh in flight, and a
rate limit for unknown key IDs. No arbitrary key URLs from tokens. Test issuer and
audience variations, stale keys and rotation against synthetic signed fixtures.

After upgrade, server sends `{"type":"ready","version":1}` and then
`{"type":"changed"}` on hints. WebSocket ping/pong provides liveness; reject
unexpected application messages and oversized frames. The client must not treat
`ready` as evidence that a watch exists or synchronization succeeded. Close the
session at token expiry and reconnect with a freshly obtained token; test whether
the existing refresh grant provides one before committing to this policy. If it
does not, resolve the authorization flow before implementation, rather than
extending a session past expiry implicitly. Authenticate before upgrade, return
safe 401/429/503 responses as appropriate, and use jittered client backoff. A
per-account socket avoids defining a multi-account authorization protocol now.
Wire version, close behavior and heartbeat timeout require integration tests and
review before being frozen as a compatibility contract.

### Desktop integration proposal

Add a Gmail-specific watch owner beside the existing Google adapter, and a
notification-channel coordinator in desktop Rust when the synchronization module
exists. It owns one cancellable task per enabled account: obtain an ID token,
connect, register or renew watch, and translate `changed` and successful reconnect
into a sync request. The coordinator never passes a token or address into React.
The engine's synchronization scheduler owns a per-account pending flag: a hint
while a sync is running schedules one further pass, so bursts stay bounded without
losing the request to reconcile. Only successful Gmail synchronization advances a
durable cursor. Watch failures, token failures and socket failures demote the
channel to polling; retry promotion independently. Define exact scheduler types
against the real M1/M2 implementation, rather than creating speculative engine
interfaces now.

### Testing and operational checks

- Unit tests exercise parsing limits, verified identity claims, mailbox matching,
  config validation and redacted diagnostics. Use synthetic accounts and keys.
- Deterministic async tests with controlled time exercise heartbeat timeout,
  renewal, retry and shutdown. Assert externally visible behavior, including
  recovery after a lost hint, an uncertain ack, and concurrent session removal.
- Integration tests run the real listener on loopback with fake subscriber and
  identity/key endpoints. Verify the handshake, wire frames, cross-mailbox
  isolation, fan-out, backpressure, resource cleanup and readiness. No provider
  credentials, network services or personal mail are needed in ordinary tests.
- An opt-in live test uses a dedicated Google test project and mailbox, verifies
  the real subscriber, OAuth refresh, renewal, multi-device behavior and outage
  recovery, and records outcomes without storing mailbox data in the repository.
- Before rollout, load-test idle sockets and burst delivery, establish thresholds
  for capacity, resource use and latency, and test forced termination and restart.
  Metrics are aggregate only; health endpoints must not reveal identities.

Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked
-- -D warnings`, and `cargo test --workspace --locked` after implementation, as
well as applicable root checks. A passing build does not establish live-provider,
security, privacy or production capacity acceptance.

## Delivery sequence and acceptance

1. **Prerequisites:** complete Gmail incremental synchronization and durable cursor
   recovery; establish polling and account lifecycle. The relay is M3 work after
   the M1/M2 foundations. Resolve the choices below and obtain approval for each
   concrete dependency and external service before adoption.
2. **Relay locally:** implement ingress, authentication and routing with fake
   inputs and sockets. Exercise valid and invalid tokens, key rotation, malformed
   notifications, duplicates, dropped hints, multiple devices, queue limits,
   disconnects, failures and shutdown without a provider account.
3. **Desktop integration:** implement watch renewal and channel health around the
   existing synchronization path. Test dropped and duplicate hints, reconnect,
   expired authorization, multiple accounts, disabled relay, and polling recovery.
   Verify durable cursor recovery and that no loss of a hint loses mail.
4. **Operational validation:** provision an approved test project and host; run
   opt-in live checks for watch renewal, delivery, outage/recovery and multi-device
   behavior. Measure idle connection memory, traffic, notification frequency,
   latency and actual cost; record environment and results. Check sanitized logs,
   privacy disclosure and OAuth verification requirements before release.
5. **Release:** document configuration, self-hosting, credential rotation,
   monitoring, rollback and failure behavior. Enable the official relay only once
   the above gates and M3 release gates pass.

## Decisions and evidence still needed

- **Pull or push:** pull is accepted today. Push with authenticated Pub/Sub delivery
  is a research proposal that removes subscriber credentials but needs public HTTPS
  and makes live local development harder. Changing it requires a decision record
  and updated engine design and roadmap.
- **WebSocket protocol:** WebSocket is accepted; SSE is an alternative, not an
  adopted change. Decide account multiplexing, heartbeat interval, precise
  authentication and session expiry after testing token refresh. A separate
  connection per account is a workable initial model but requires capacity measures.
- **Watch policy:** choose the label filter and safety-poll cadence based on measured
  behavior and quota. Verify multi-device watch semantics and whether removing an
  account should ever call `users.stop`; avoid assuming a per-device watch.
- **Hosting and dependencies:** compare concrete host, identity, TLS and Rust crate
  choices with license, maintenance, security, platform, setup and cost evidence;
  obtain explicit approval before adding or installing them. Recheck current prices.
- **Google production requirements:** determine OAuth restricted-scope verification
  and whether this relay triggers a security assessment. Verify that refresh grants
  supply usable ID tokens and test key rotation and address changes.

This document proposes interfaces and tests; it does not claim an implementation,
live integration, performance measurement, or production approval.

## Shared service foundation — 2026-11-27

Gmail ships first, but the same relay process must accommodate Outlook. Transport,
connection limits, lifecycle and fan-out are shared; ingress and identity verification
belong to each provider. Routing keys include the provider, so identical identifiers
from Google and Microsoft never share sessions. Gmail normalizes verified notification
addresses; Outlook keys are opaque and case-sensitive. Their eventual tenant/account
encoding and authenticated webhook registration require a separate design before use.
A routing key is not proof of authentication: only a verified connection or trusted
provider ingress may supply one. No Outlook endpoint or authentication is implemented.

The first router increment bounds total and per-account sessions, rejects session IDs
already in use anywhere in the process, coalesces queued hints and releases capacity
when sessions are removed or disconnected receivers are observed. Socket ownership
must remove sessions on disconnect; the router alone cannot detect stalled writers.
Queue capacity, handshake limits and token validation remain transport responsibilities.

The first desktop test slice will use Pub/Sub pull, desktop-owned `users.watch`,
and the existing engine notification-channel monitor. The server discards history IDs;
the desktop reconciles from its own cursor on hints and reconnect. Polling remains the
fallback. Google ID tokens must be retained/refreshed separately from access tokens:
the current access-token provider discards refreshed ID tokens. Live validation must
prove refresh supplies them before enabling the channel. Local fakes precede Google
project provisioning, which remains separately approved work.

### Dependency scope (approved 2026-11-27)

Approved crates.io scope, pinned exactly:

- `tokio-tungstenite = 0.30.0` (MIT): shared WebSocket implementation for relay and
  desktop Rust; handshake/connect and native TLS for the client. Maintained by the
  Tungstenite project; Rust 1.85 minimum. Avoid a second HTTP framework in this slice.
- `futures-util = 0.3.34` (MIT OR Apache-2.0): `Sink`/`Stream` extensions for those
  connections, scoped to relay and desktop Rust. Maintained by rust-lang futures;
  Reuses the IMAP pin. Enable only async/sink features actually used.
- `jsonwebtoken = 12.0.0` (MIT): relay-only Google ID-token verification using the
  RustCrypto backend, without PEM parsing. Rust 1.88 minimum. Validate only RS256,
  fixed Google issuers, configured audience, expiry and verified email. Never take
  key-fetch URLs from a token. The RustCrypto crypto graph is a material transitive
  addition and needs inspection before acceptance.

Reuse the repository pins for Tokio 1.54.1 (runtime, networking, synchronization,
clock, macros and signals), ureq 3.5.2 with native TLS (bounded blocking Pub/Sub REST
and Google key requests), serde 1.0.229, serde_json 1.0.154 and base64 0.23.1 in the
relay. Extend existing desktop/runtime scopes only where the channel needs them.
No Pub/Sub SDK is proposed: bounded REST pull/ack requests avoid its larger graph.

All are open source and locally runnable. There is no library runtime fee, but
WebSocket buffers/connections consume memory, JWT verification consumes CPU, and
cryptography increases compile time and the security maintenance surface. Native
TLS reuses OS TLS on macOS and needs system TLS libraries on Linux. This proposal
does not approve installing system packages, a host, Google billing or credentials.
Google Pub/Sub usage and public hosting have separate operational costs.

Alternatives: keep polling (no relay dependency), use the existing Hyper server
plus a WebSocket adapter (more upgrade plumbing), or use Axum (adds a framework).
Hand-writing WebSocket or JWT cryptography is rejected. Before committing a resolved
graph, inspect features/licenses/advisories and native libraries; do not claim a
security audit from metadata alone. Test signed synthetic tokens and rotation,
provider isolation, overflow, shutdown, reconnect and polling recovery, then run
workspace verification. Live tests use a dedicated Google project and record results
without mail or credentials. The user approved this scope, including reuse of the existing futures-util 0.3.34 pin.

### Implemented local test slice

The executable now binds loopback only. It pulls bounded REST batches, attempts
acknowledgement before forwarding, verifies RS256 Google identities using a bounded
periodically refreshed key set, expires sessions with their tokens, and sends v1
WebSocket hints with ping/pong health. Tokio queues replace the original synchronous
queues. The shared desktop/headless runtime opens this channel only when both relay
settings are provided. It preserves refreshed ID tokens in memory, registers an
unfiltered Gmail watch and renews at the earlier of one day or one minute before
provider expiration. Reconnect always requests reconciliation. It never calls
`users.stop`, since removing one device must not stop other devices' watch.

The router's Outlook namespace is isolation infrastructure only. Graph subscription
registration, token verification and ingress are not implemented. Production rollout
also remains open: per-IP limits, separate handshake capacity, health/metrics endpoints,
operational credential rotation, TLS proxy logging controls, load measurement and
live Google evidence are not established by the local tests. The current subscriber
uses an operator-supplied access-token file, reread for every pull; it has no embedded
service-account key or automatic service-account credential exchange. A missing,
unreadable or expired token makes subscriber health false and closes active streams,
so desktops return to normal polling. Safe aggregate counters report malformed
deliveries and uncertain acknowledgement outcomes; raw provider errors are discarded.

The WebSocket callback has a narrowly scoped Clippy exception for `result_large_err`
because Tungstenite requires an HTTP response as its rejection type.

Synthetic JWT fixtures use a disposable RSA-2048 key and reserved `.test` mailbox
addresses. Only its public key and signed test tokens are retained; the private key
was discarded. They are not Google-issued credentials.
