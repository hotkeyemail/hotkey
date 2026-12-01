# Gmail relay

Status: implementation design for review, 2026-11-18, with the cost and operation
research from the same date consolidated here. The accepted baseline is
[the email engine design](../engine/README.md#change-notifications-and-the-gmail-relay)
and the M3 milestone in [the roadmap](../roadmap.md#m3--reliability-the-relay-and-the-first-release).
A small VPS or similar host is the intended deployment direction; no provider,
dependency, Google Cloud billing account, or change from pull to push is approved
by this document.


## Purpose and constraints

Deliver timely Gmail change hints to connected desktops without making a hosted
Hotkey account or relay necessary for mail. The desktop owns Gmail credentials,
watch registration and synchronization. The relay never fetches mail or holds
Gmail tokens. It is an open-source Rust application in `infra/relay`, runnable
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
infra/relay/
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

After upgrade, server sends the text frame `ready` and then `changed` on hints. The
prototype speaks these plain frames, not JSON; add a version before freezing the wire. WebSocket ping/pong provides liveness; reject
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

The coordinator in `apps/desktop/src-tauri/src/relay_channel` follows this proposal.
`crates/relay-client` owns the WebSocket session, `PushChannel` in `hotkey-mail` owns the
watch and the ID token, and the coordinator runs one task per authenticated account.
Each attempt gets an ID token, connects, registers the watch (so its first notification
arrives on the open session), then requests a sync on `ready` and on every `changed`.
It renews the watch daily on the open session and reconnects with jittered backoff after
any failure. A watch is not stopped when an account leaves; it lapses within seven days
and the relay drops hints for unconnected mailboxes. Each account's state (connecting, connected, retrying or unavailable) is published on a
status board and reaches the interface as a typed snapshot, `relay_status`, refreshed by
the `relay-status-changed` event. The `relayPush` setting (default on) starts and stops
the tasks without a restart, and a build without `HOTKEY_RELAY_URL` reports
`notConfigured`. The relay URL and topic come from `HOTKEY_RELAY_URL` and
`HOTKEY_RELAY_TOPIC`.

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

## Cost and operation research

Research date: 2026-11-18 (all pricing pages accessed that day). Recommendation
only; no dependency adoption, service or design change. Wherever this note departs
from the accepted design, the departure is labelled **proposal** and listed under
[open questions](#decisions-and-open-questions).

## Recommendation

**Proposal: run one small Rust relay process on a cheap VPS, fed by one Pub/Sub topic with
a push subscription authenticated by OIDC. Desktops hold one long-lived stream
for all their accounts.** Expected cost at small scale is the VPS price, about
€6–12 a month. Google-side cost stays in single dollars until roughly 10k watched
mailboxes and scales linearly after that, about $7 per 10k mailboxes with push
or $2 with streaming pull.

Why this shape:

- **Pub/Sub is not the cost problem.** Notifications are tiny, but each is billed
  at a 1 KB minimum per request. At an assumed 100 notifications per mailbox per
  day, the free 10 GiB a month covers about 1.5k mailboxes. After that it costs
  about $0.07 per million notifications for publish and push delivery together.
  ([Pub/Sub pricing](https://cloud.google.com/pubsub/pricing))
- **Idle connections decide hosting cost.** Cloud Run caps an instance at 1,000
  concurrent requests and keeps every instance with an open WebSocket billed as
  active. That works out to about $45 per 1,000 connected clients a month. A VPS
  costs a flat fee whatever the connection count, up to memory limits.
  ([Cloud Run WebSockets](https://docs.cloud.google.com/run/docs/triggering/websockets),
  [concurrency](https://docs.cloud.google.com/run/docs/about-concurrency),
  [pricing](https://cloud.google.com/run/pricing))
- **Push removes the relay's only Google credential (proposal).** With push, the
  relay verifies Google-signed JWTs using public keys and holds no service-account
  key and no Pub/Sub client library. The cost is extra GCP internet egress, about
  $5 a month at 10k mailboxes. ([push auth](https://cloud.google.com/pubsub/docs/authenticate-push-subscriptions),
  [subscription types](https://docs.cloud.google.com/pubsub/docs/subscriber))
- **The relay also protects the Gmail API quota.** Gmail quota is counted per
  Cloud project, so it is shared by every official-build user. Above a daily
  threshold, Google plans to start billing later in 2026. Reliable hints let the
  desktop lower its polling frequency, and polling is what consumes that quota
  ([Gmail quota](#gmail-api-quota-is-a-shared-project-budget)).

### Rough monthly cost

Assumptions: 100 Gmail notifications per watched mailbox per day, all watched
mailboxes counted (watches stay active for 7 days whether or not the desktop is
open), one desktop connection per mailbox, a reconnect every hour, about 1.5 KB
on the wire per push request and about 0.3 KB per message for streaming pull.
GCP Premium-tier egress to North America or Europe costs $0.12/GiB after the
first free GiB. VPS prices are Hetzner Regular Performance in EUR excluding VAT;
everything else is USD. The notification rate is the biggest uncertainty: every
Google-side figure scales linearly with it.

| Watched mailboxes | VPS + push (recommended) | VPS + streaming pull | Cloudflare Workers + Durable Objects | Cloud Run WebSockets |
| --- | --- | --- | --- | --- |
| 1k | CPX02 €5.49–6.49 + ~$0.40 | CPX02 €5.49–6.49 + $0 | ~$6 | ~$44 |
| 10k | CPX12 €9.99–11.99 + ~$7 | CPX12 €9.99–11.99 + ~$2 | ~$23 | ~$490 |
| 100k | CPX32 €30.49–35.99 + ~$72 | CPX32 €30.49–35.99 + ~$22 | ~$220 | ~$4,900 |

How these were derived is shown per option below. VPS sizes are guesses at the
memory needed for idle TLS connections, which has **not been measured**.

## Gmail push mechanics and limits

- **Setup.** Create a topic, grant `gmail-api-push@system.gserviceaccount.com`
  publish rights on it, and create a push or pull subscription. Organisations with
  domain-restricted sharing may block that grant. ([push guide](https://developers.google.com/workspace/gmail/api/guides/push))
- **Same project.** The project ID in `topicName` "must exactly match" the
  Google developer project that executes `watch`. Only OAuth clients of the relay's
  own project can point mailboxes at its topic. ([users.watch](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch))
- **Request.** `topicName`, optional `labelIds` and `labelFilterBehavior`
  (`include`/`exclude`). `labelFilterAction` is deprecated. Any of these scopes
  works: `https://mail.google.com/`, `gmail.modify`, `gmail.readonly`,
  `gmail.metadata`. Hotkey's existing scope (`https://mail.google.com/`, see
  `apps/desktop/src-tauri/src/accounts/google/mod.rs`) is sufficient.
- **Response.** `historyId` and `expiration` (epoch milliseconds). A successful
  watch immediately publishes one notification.
- **Renewal.** Call `watch` at least every 7 days; Google recommends once a day.
  `stop` ends notifications "within a few minutes". ([push guide](https://developers.google.com/workspace/gmail/api/guides/push))
- **Payload.** Base64url JSON `{emailAddress, historyId}` inside a `PubsubMessage`
  (`messageId`, `publishTime`). The client then calls `history.list` from its own
  stored history ID.
- **Rate.** At most one notification per second per watched user; anything above
  that is dropped. Delivery usually takes seconds, but notifications can be
  delayed or dropped, so a fallback `history.list` poll is required. For
  user-owned devices, Google recommends the polling sync guide.
- **History window.** History is "typically available for at least one week"
  but can be "significantly shorter". An expired start ID returns 404 and forces a
  full sync. ([sync guide](https://developers.google.com/workspace/gmail/api/guides/sync))
- **One topic for all users.** The docs describe a single topic receiving
  notifications for every watched mailbox without stating a limit, and each
  message names its mailbox. Mimestream and Inbox Zero both use one topic for all
  users ([Mimestream Private Push](https://mimestream.com/trust/private-push);
  Inbox Zero reads one `GOOGLE_PUBSUB_TOPIC_NAME` in
  [`utils/gmail/watch.ts`](https://github.com/elie222/inbox-zero/blob/main/apps/web/utils/gmail/watch.ts)).
- **One watch per mailbox per project (unverified in Google docs).** Inbox Zero
  handles a Gmail 400 error matching "only one user push notification client
  allowed per developer" by calling `stop` and then `watch` again
  ([`utils/gmail/retry.ts`](https://github.com/elie222/inbox-zero/blob/main/apps/web/utils/gmail/retry.ts)).
  If this holds, every Hotkey device on a mailbox shares one watch. Two
  consequences follow:
  - All devices must send an identical topic and label filter.
  - One device's `stop`, for example when the account is removed on that device,
    silences push for every other device until its next renewal.

  Possible responses: never call `stop` on per-device removal, and re-watch when
  the relay stream reconnects.

### Gmail API quota is a shared project budget

The Gmail API quota counts against the OAuth client's project, so every
official-build installation draws on one shared budget.
([Gmail quota](https://developers.google.com/workspace/gmail/api/reference/quota))

| Limit or method | Value |
| --- | --- |
| Per project, per minute | 1,200,000 units |
| Per user, per project, per minute | 6,000 units |
| Per project, per day | 80,000,000 units; cannot be raised |
| `watch` | 100 units |
| `stop` | 50 units |
| `history.list` | 2 units |
| `getProfile` | 1 unit |

The quota page says usage under the daily threshold is not billed. It also says
that exceeding quota "is planned to incur charges … later in 2026", with
"at least 90 days' notice" and full billing details still to be published.
Google's [tools-safety page](https://developers.google.com/workspace/tools-safety)
adds that quota increases will require billing to be enabled. No prices had been
published as of 2026-11-18.

Rough per-user daily usage, computed from the
[design's](../engine/README.md#channel-selection-and-fallback) polling defaults:

| Pattern | Units per user per day | Users before the 80M threshold |
| --- | --- | --- |
| Polling only: 30 s for 8 h focused, 3 min otherwise | ~2,000 (960 + 320 `history.list` calls × 2) | ~40k |
| Relay hints: 100 hint-triggered `history.list` calls, 15 min safety poll, daily `watch` | ~500 (200 + 192 + 100) | ~160k |

These are estimates, not measurements. A healthy relay channel should therefore
lengthen the polling interval. Whether to do so is an engine policy decision.

## Pub/Sub cost model

All figures are from [Pub/Sub pricing](https://cloud.google.com/pubsub/pricing).

- **Throughput.** Publish and subscribe bytes are both billed. The first 10 GiB
  per billing account each month is free, then $40/TiB in every region.
- **Minimum size.** "A minimum of 1 KB is assessed for each request,
  independent of the message sizes in the request."
  - Gmail's publishes are billed to the project that owns the topic. It is
    assumed that each notification is its own publish request, so 1 KB.
  - Push delivers "one message per request", so another 1 KB per notification.
  - Pull and StreamingPull responses can batch messages, so delivery is billed
    close to the real size of a few hundred bytes.
    ([subscription types](https://docs.cloud.google.com/pubsub/docs/subscriber))
- **Storage.** $0.27/GiB-month, charged only for:
  - topic retention;
  - retained acknowledged messages;
  - snapshots;
  - unacknowledged backlog older than one day.

  A relay that acknowledges immediately and leaves retention at default pays no
  storage.
- **Data transfer.** Internet egress follows VPC network rates: Premium Tier,
  from us-central1 to North America or Europe, costs $0.12/GiB from 1 GiB to
  1 TiB a month. ([network pricing](https://cloud.google.com/vpc/network-pricing))
  Delivering to a host outside Google Cloud pays this rate. Delivering within the
  same region does not.
- **Cross-project billing.** Publishing is billed to the topic's project and
  subscribing to the subscription's project.

**Unit cost per notification.** Push is about 2 KB billed: $0.073 per million
notifications after the free tier, plus egress of about $0.17 per million at
1.5 KB. StreamingPull is about 1.15 KB billed: $0.042 per million, plus egress of
about $0.03 per million.

**Proposed subscription settings** (from [subscription properties](https://docs.cloud.google.com/pubsub/docs/subscription-properties)):

- Message retention at the 10-minute minimum, so a relay outage cannot replay
  hours of stale hints.
- No ordering, exactly-once delivery or dead-letter topic: hints are idempotent
  and at-most-once.
- Expiration set to never. The default 31-day inactivity expiry is reset by
  activity, but there is no reason to rely on that.
- Ack deadline left at its default of 10 s.

### Push versus pull

| | Push + OIDC | StreamingPull |
| --- | --- | --- |
| Relay credentials | None. It verifies a Google-signed JWT with public keys. | A Google identity with `pubsub.subscriber`, held on the relay host: a service-account key, or workload identity federation from outside GCP. |
| Rust dependencies | HTTP server and JWT/JWKS verification (needed anyway for client auth) | Additionally `google-cloud-pubsub` 1.8.0, Google's official crate (Apache-2.0). Its subscriber docs on docs.rs were thin. |
| Endpoint | Public HTTPS with a CA-signed certificate. Domain ownership verification is no longer required. ([create push](https://docs.cloud.google.com/pubsub/docs/create-push-subscription)) | No inbound endpoint |
| Acknowledgement | HTTP 102/200/201/202/204 acknowledges; anything else is a nack, with backoff of 100 ms to 60 s. ([push](https://docs.cloud.google.com/pubsub/docs/push)) | Explicit ack |
| Billed bytes | ~2 KB per notification | ~1.15 KB per notification |
| Egress outside GCP | Larger: each request carries the JWT | Smaller, because messages are batched |
| Local development against real Gmail | Needs a public URL or tunnel | Works from a laptop with credentials |
| Multiple relay nodes | Pub/Sub sends each message to one node only, so nodes need shared routing | One subscription per node gives each node every message (limit: 10,000 subscriptions per topic). Throughput cost multiplies by the node count. ([quotas](https://docs.cloud.google.com/pubsub/quotas)) |

Push authentication: Pub/Sub sends an RS256 OIDC JWT in the `Authorization`
header. The relay checks:

- the signature against Google's certificates;
- `iss` is `accounts.google.com` or `https://accounts.google.com`;
- `aud` is the configured audience;
- `email` is the push service account;
- `email_verified` is true.

Setup requires granting `roles/iam.serviceAccountTokenCreator` to the Pub/Sub
service agent. Tokens "may be up to an hour old", so verified tokens can be
cached. ([push auth](https://cloud.google.com/pubsub/docs/authenticate-push-subscriptions))

Inbox Zero, by contrast, authenticates its push endpoint with a shared secret in
the URL query ([`app/api/google/webhook/route.ts`](https://github.com/elie222/inbox-zero/blob/main/apps/web/app/api/google/webhook/route.ts)).
That makes requests smaller, but the secret can leak through logs. Prefer OIDC.

Capacity limits are far beyond our needs: push throughput is 40–440 MB/s per
region, and StreamingPull allows 24k–72k open streams per region
([quotas](https://docs.cloud.google.com/pubsub/quotas)).

## Hosting options

### Small VPS (recommended)

- **Hetzner Regular Performance** ([plans](https://www.hetzner.com/cloud/regular-performance/)),
  EU locations, IPv4 and 20 TB of traffic included. Additional traffic costs
  €1.00 per TB in EU/US; the page wording was garbled when fetched, so verify.

  | Plan | vCPU | RAM | HEL / FSN price |
  | --- | --- | --- | --- |
  | CPX02 | 1 | 1 GB | €5.49 / €6.49 |
  | CPX12 | 1 | 2 GB | €9.99 / €11.99 |
  | CPX22 | 2 | 4 GB | €16.99 / €19.99 |
  | CPX32 | 4 | 8 GB | €30.49 / €35.99 |

  US locations cost more and include less traffic: CPX11 (2 vCPU, 2 GB, 1 TB)
  is €17.99.
- **Fly.io** ([pricing](https://docs.fly.io/about/pricing)):
  - shared-cpu-1x: $2.19 (256 MB), $3.69 (512 MB), $6.70 (1 GB) a month;
  - egress $0.02/GB in NA/EU;
  - dedicated IPv4 $2/month (shared IPv4 is free);
  - no free tier, but bills under $5 are waived for personal organisations.

  The platform handles TLS and anycast, so there is less to operate than on a
  VPS, but deploys restart machines and force every client to reconnect.
- **Why it fits.** The relay is a single process with in-memory routing. One node
  avoids cross-node fan-out entirely. Heartbeat and hint traffic is tiny compared
  with included transfer. The real limit is memory per idle TLS connection. A
  CPX32 for 100k connections is a guess to measure with a load test; it is not a
  measured figure.
- **Operational burden.**
  - TLS certificates, via ACME or a reverse proxy. Either is a new dependency.
  - OS patching and restarts.
  - Raised file-descriptor limits.
  - Load test before launch.
  - Deploys drop all connections, so clients need jittered reconnect.
  - Single point of failure. The design already makes the relay optional, with
    polling as fallback.

### Google Cloud Run

- WebSockets need no extra configuration, but every request, including a
  WebSocket, has a timeout of at most 60 minutes. Clients must reconnect at least
  hourly. ([WebSockets](https://docs.cloud.google.com/run/docs/triggering/websockets),
  [timeout](https://docs.cloud.google.com/run/docs/configuring/request-timeout))
- Any instance with an open WebSocket "counts as active". Concurrency per
  instance is at most 1,000. ([concurrency](https://docs.cloud.google.com/run/docs/about-concurrency))
  Below 1 vCPU, concurrency is forced to 1, so a WebSocket instance needs at
  least 1 vCPU. ([CPU](https://docs.cloud.google.com/run/docs/configuring/services/cpu))
- Instance-based pricing (us-central1) is $0.000018 per vCPU-second and $0.000002
  per GiB-second, with 240k vCPU-seconds and 450k GiB-seconds free each month.
  ([pricing](https://cloud.google.com/run/pricing)) One always-active
  instance with 1 vCPU and 0.5 GiB costs about $44 a month. Every further 1,000
  connections adds about $49.
- Pub/Sub push to Cloud Run in the same region avoids internet egress. However,
  an incoming push lands on any instance, so routing it to the instance holding
  the client needs shared state such as Memorystore, which Google's own WebSocket
  page recommends. That is more cost and more parts.
- Verdict: good for a stateless push receiver, poor for many idle connections.

### Cloudflare Workers + Durable Objects

- **Model.** Pub/Sub pushes to a Worker. The Worker verifies the JWT and forwards
  the hint to a Durable Object named after the mailbox, which sends it to that
  mailbox's hibernated WebSockets. This routes per mailbox with no shared store.
- **Idle cost is nearly zero.**
  - Hibernated objects incur no duration charges.
  - The runtime answers ping frames without waking the object.
  - Outgoing messages and incoming protocol pings are free.
  - Incoming messages are billed at 20:1.
  - An object becomes hibernatable after 10 s idle.

  ([DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/),
  [WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/),
  [lifecycle](https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/))
- **Per-notification cost dominates.**
  - Workers Paid costs $5/month and includes 10M requests, then $0.30 per
    million. Egress is free. ([Workers pricing](https://developers.cloudflare.com/workers/platform/pricing/))
  - Durable Objects include 1M requests, then $0.15 per million; WebSocket
    connects count as requests.
  - The free plan allows 100k requests a day, which 1k mailboxes at 100
    notifications a day already exhaust.
  - GCP egress for push still applies.
  - Estimate: ~$6, ~$23 and ~$220 at 1k, 10k and 100k mailboxes, before short
    active-duration charges that were not quantified.
- **Rust.** `workers-rs` (`worker` 0.9.0, Apache-2.0) exposes
  `accept_web_socket` and `set_websocket_auto_response` for Durable Objects
  ([source](https://github.com/cloudflare/workers-rs/blob/main/worker/src/durable.rs)).
  It compiles to WebAssembly, so it would share little code with a Tokio relay.
- **Principles.** The runtime (`workerd`, Apache-2.0) and Wrangler are open
  source and run locally. The production platform, however, is a proprietary
  service that self-hosters could only reproduce with `workerd`. The relay is
  optional, so the "required service" rule in the [specification](../project-spec.md)
  is not strictly triggered. Even so, this conflicts with the design's
  `infra/relay` (Rust, runnable locally) as normally understood. It would be a
  new service and need approval.
- **Verdict.** The lowest operational burden, and the cheapest option below about
  1k mailboxes. Beyond that it costs more than a VPS, and it ties the official
  relay to a vendor.

## Transport to the desktop

| Option | Cost and server load | Latency | Desktop impact | Notes |
| --- | --- | --- | --- | --- |
| WebSocket (accepted design) | One idle connection; RFC 6455 ping/pong | Seconds | Needs a WebSocket client crate. The desktop uses blocking `ureq` today. | Bidirectional, so in-band re-authentication is possible. Required for Cloudflare hibernation. |
| Server-Sent Events | Same as a WebSocket on a VPS. Heartbeats are comment lines. ([HTML SSE](https://html.spec.whatwg.org/multipage/server-sent-events.html)) | Seconds | A streamed HTTP response. Could probably be read with the existing `ureq` (unverified), so no new desktop crate. | One-way only, which is enough for hints. Re-authentication means reconnecting. No Cloudflare hibernation. |
| Long polling | A request per hint or timeout, so more TLS work and more requests on metered platforms | Seconds | Simple | Worse than SSE in every respect, except tolerance of hostile proxies |
| Relay sets a per-user flag that the desktop polls | A request per poll per user | Up to one poll interval | — | Gives no latency gain over polling Gmail `history.list` (2 units) directly. Its only benefit is Gmail quota, which plain hints already provide. Not recommended. |

**Proposal:** one stream per desktop that carries every Gmail account, instead of
one per account. This divides connection count and memory by the number of
accounts per user.

**Proposal:** client-driven liveness. The desktop pings, and the stream is
considered dead after N missed responses. This is free on Cloudflare and cheap
anywhere.

**Proposal:** coalesce hints per mailbox in the relay, for example one per 2 s.
Gmail can emit one per second, and every hint triggers a `history.list` call.

Battery and network: an idle TLS stream with heartbeats every 30–60 s costs
little next to `history.list` polling every 30 s. Its main cost is one wake-up per
heartbeat. Heartbeat interval should be a tested setting, not a guess.

## Client authentication

- **Verification.** Check the ID token's signature against Google's JWKS, then
  `iss`, `aud` (the official client ID) and `exp`.
  - Fetch keys through the discovery document's `jwks_uri` and cache them as long
    as `Cache-Control` allows.
  - `tokeninfo` is for debugging and is throttled.

  ([verify ID token](https://developers.google.com/identity/gsi/web/guides/verify-google-id-token),
  [OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect))

  The relay must verify signatures. The desktop's `identity.rs` deliberately
  skips that step because its token comes straight from the token endpoint, so
  it cannot be reused.
- **Mailbox matching.** Notifications carry `emailAddress`, not `sub`, so routing
  has to compare email addresses. Google warns that `email` can change and should
  not be used as an identifier. The relay should:
  - require `email_verified`;
  - compare addresses case-insensitively;
  - treat a mismatch as "no hints", which is safe because polling continues.
- **Cost.** RS256 verification with cached keys is cheap compared with the TLS
  handshake that comes before it. Key fetching is occasional, and the keys should
  be prefetched so a flood cannot trigger fetches.
- **Lifetime.** User ID tokens are "valid for one hour, and can't be revoked"
  ([token types](https://docs.cloud.google.com/docs/authentication/token-types)).

  **Proposal:** accept an unexpired token when the stream opens, keep the stream
  until a server-side maximum (for example 12–24 h), then let the client reconnect
  with a fresh token. Re-authenticating every hour adds complexity for little
  benefit, because a token cannot be revoked anyway and a hint reveals nothing
  the account owner does not already know. On Cloud Run the 60-minute limit forces
  hourly reconnects regardless.
- **Fresh tokens.** Google's docs imply, without stating it, that a refresh-token
  grant returns a new `id_token`. `token_client.rs` already models `id_token` as
  optional, so verify this with a live grant before relying on it.

## Abuse and scaling risks

- **Another project using our topic.** Not possible: the topic's project must
  equal the project of the client calling `watch`. Anyone can, however, use the
  official client ID, which an installed app cannot keep secret, to watch their
  own mailboxes into our topic. Cost is bounded by 1 notification per second per
  mailbox: about 2.6M notifications a month per mailbox, roughly $0.20 in Pub/Sub
  plus egress. A sudden traffic spike would show this, and the relay can drop
  hints for mailboxes with no connected client.
- **Connection floods.**
  - Authenticate during the HTTP upgrade or request, before allocating per-stream
    state.
  - Time out handshakes.
  - Cap streams per IP and per mailbox.
  - Bound global connections and memory.
  - Return 429 with `Retry-After`.
  - Give desktops jittered exponential backoff.

  These are general engineering recommendations.
- **Push endpoint abuse.** Reject requests without a valid Pub/Sub OIDC JWT.
  Return 2xx quickly even when hints are dropped; a non-2xx triggers retries and
  backoff for the whole subscription.
- **OAuth verification (open risk).** `https://mail.google.com/` is a restricted
  scope. Google requires an independent security assessment, renewed annually,
  for apps that "store or transmit restricted scope data on servers" or can reach
  it "through a third-party server".
  ([restricted scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification))
  The relay receives only `emailAddress` and `historyId`, which Gmail sends to our
  topic. Whether Google treats that as restricted-scope data on a server, turning
  an otherwise local-only client into one that needs an assessment, is **not
  answered** by the docs. This belongs with the M2 provider-authentication gate.

## How other clients do it

- **Mimestream** (closed source, documented): Private Push matches Hotkey's design
  closely.
  - The app calls `users.watch` itself against a Mimestream-owned Pub/Sub topic.
  - It presents a short-lived Google OIDC identity token that "proves identity
    only".
  - The service has no OAuth tokens and forwards `{emailAddress, historyId}`
    unmodified, over a direct encrypted connection to `push.mimestream.com` on
    macOS and through APNs on iOS.
  - It stores email address, APNs device token and a device identifier.
  - It is the default on macOS 26 and later. Older macOS uses IMAP IDLE, which
    fails when Workspace admins disable IMAP.

  ([Private Push](https://mimestream.com/trust/private-push),
  [push help](https://mimestream.com/help/user-guide/push-notifications),
  [privacy](https://mimestream.com/privacy))
- **Inbox Zero** (AGPL-3.0, server-side product): a push subscription to a Next.js
  webhook with a query-string token. It watches `INBOX` and `SENT` with `include`.
  It logs email address and history ID, which Hotkey's design forbids
  ([webhook](https://github.com/elie222/inbox-zero/blob/main/apps/web/app/api/google/webhook/route.ts),
  [watch](https://github.com/elie222/inbox-zero/blob/main/apps/web/utils/gmail/watch.ts)).
- **Thunderbird for Android** (formerly K-9): push is IMAP IDLE (`ImapFolderPusher`,
  `ImapBackendPusher` in `backend/imap`). No Gmail API backend appears in the
  source tree ([repository](https://github.com/thunderbird/thunderbird-android/tree/main/backend/imap)).
- **Mailspring** (GPL-3.0 sync engine): IMAP IDLE in
  [`MailSync/SyncWorker.cpp`](https://github.com/Foundry376/Mailspring-Sync/blob/master/MailSync/SyncWorker.cpp),
  with no Gmail push relay.
- EmailEngine's Gmail Pub/Sub page could not be fetched. Superhuman publishes no
  primary documentation of its push design. Neither is used here.

The pattern is consistent. Open-source desktop clients avoid relays by using IMAP
IDLE. The one comparable Gmail API desktop client, Mimestream, runs essentially
the relay Hotkey designed.

## Decisions and open questions

The accepted design is pull, WebSocket and a per-account stream. Items marked
**proposal** would change it. Any new crate, tool or hosted service needs a
proposal and approval under `AGENTS.md`.

### Transport and hosting

- **Pull or push:** pull is accepted today. Push with authenticated Pub/Sub delivery
  removes the relay's subscriber credential but needs public HTTPS and makes live
  local development harder. It costs about $5 a month more at 10k mailboxes. An
  alternative is to start with push and adopt StreamingPull past roughly 50k
  mailboxes, or to support local pull for development. Changing it requires a
  decision record and updated engine design and roadmap.
- **WebSocket or SSE:** WebSocket is accepted; SSE is an alternative, not an adopted
  change. SSE costs the same and may need no new desktop crate, but is one-way and
  loses in-band re-authentication and Cloudflare hibernation.
- **Hosting:** a single-node VPS (Hetzner or Fly.io) is the recommendation. Cloud Run
  is poor for idle connections. Cloudflare Durable Objects is cheapest below about
  1k mailboxes and has the lowest operational burden, but is a proprietary platform
  with a non-Tokio code base. Every option is a new service that needs approval,
  including the Google Cloud billing account for Pub/Sub.
- **One stream per desktop:** proposed for all accounts, instead of one per account.
  It divides connection count and memory by the number of accounts per user.
- **Client-driven liveness:** proposed; the desktop pings and treats the stream as
  dead after N missed responses. Cheap everywhere and free on Cloudflare.
- **Relay-side coalescing:** proposed; one hint per mailbox per couple of seconds,
  since Gmail can emit one per second and every hint triggers `history.list`.
- **Session lifetime:** decide after testing whether a refresh grant returns a new
  `id_token`. Long sessions re-authenticated on reconnect are proposed rather than
  hourly re-authentication.

### Watch and quota policy

- **Watch label filter:** choose between no filter, which delivers every change, and
  `["INBOX"]` with `include`, which means fewer notifications and `history.list`
  calls. With the filter, changes elsewhere rely on the safety poll. Whether
  archiving still notifies under the filter is unverified and must be tested. If one
  watch per mailbox per project holds, all devices must agree on the filter.
- **`users.stop`:** it probably affects every device on the mailbox (unverified).
  Recommend never calling it on per-device removal, and re-watching on stream
  reconnect.
- **Polling cadence when the relay is healthy:** lengthening the safety poll preserves
  the shared Gmail project quota ahead of Google's planned billing. This is an engine
  policy change.

### Authentication and production

- **WebSocket protocol:** decide account multiplexing, heartbeat interval, precise
  authentication and session expiry after testing token refresh. A separate
  connection per account is a workable initial model but requires capacity measures.
- **Google production requirements:** determine OAuth restricted-scope verification
  and whether this relay triggers a security assessment. Verify that refresh grants
  supply usable ID tokens and test key rotation and address changes.

### Before launch

- Notifications per mailbox per day with and without the label filter.
- Memory per idle TLS stream in the chosen Rust stack.
- Actual push request size on the wire.
- Whether refresh grants return an `id_token`.
- Compare concrete host, identity, TLS and Rust crate choices with license,
  maintenance, security, platform, setup and cost evidence; obtain explicit
  approval before adding or installing them. Recheck current prices.

This document proposes interfaces and tests; it does not claim an implementation,
live integration, performance measurement, or production approval.

## Limitations

- This note is the only file changed. No code, manifest or lockfile was touched,
  and nothing was built, deployed, benchmarked or tested against live Google
  services.
- Prices are list prices as of 2026-11-18, before tax, discounts or Google's
  planned Gmail quota billing.
- The notification rate, on-wire sizes and per-connection memory are assumptions,
  and all cost totals depend on them.
- Some facts come from third-party code rather than Google docs:
  - the one-watch-per-mailbox error;
  - the assumption that Gmail publishes one notification per request.
- The Hetzner extra-traffic wording, Google ID-token refresh behaviour, Durable
  Object active-duration charges and EmailEngine's design could not be verified.
- Crate metadata (`google-cloud-pubsub` 1.8.0, `worker` 0.9.0, licences) was read
  from crates.io and GitHub and is evidence for evaluation, not an approved
  dependency.

## Sources

Accessed 2026-11-18.

**Gmail API**
- Push notifications guide: https://developers.google.com/workspace/gmail/api/guides/push
- `users.watch` reference: https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch
- Usage limits: https://developers.google.com/workspace/gmail/api/reference/quota
- Tools safety and planned billing: https://developers.google.com/workspace/tools-safety
- Synchronisation guide: https://developers.google.com/workspace/gmail/api/guides/sync

**Pub/Sub**
- Pricing: https://cloud.google.com/pubsub/pricing
- Push subscriptions: https://docs.cloud.google.com/pubsub/docs/push
- Push authentication: https://cloud.google.com/pubsub/docs/authenticate-push-subscriptions
- Creating push subscriptions: https://docs.cloud.google.com/pubsub/docs/create-push-subscription
- Choosing a subscription type: https://docs.cloud.google.com/pubsub/docs/subscriber
- Subscription properties: https://docs.cloud.google.com/pubsub/docs/subscription-properties
- Quotas and limits: https://docs.cloud.google.com/pubsub/quotas

**Google Cloud networking and Cloud Run**
- Network pricing: https://cloud.google.com/vpc/network-pricing
- Cloud Run pricing: https://cloud.google.com/run/pricing
- WebSockets: https://docs.cloud.google.com/run/docs/triggering/websockets
- Concurrency: https://docs.cloud.google.com/run/docs/about-concurrency
- Request timeout: https://docs.cloud.google.com/run/docs/configuring/request-timeout
- CPU limits: https://docs.cloud.google.com/run/docs/configuring/services/cpu

**Google identity**
- Verifying ID tokens: https://developers.google.com/identity/gsi/web/guides/verify-google-id-token
- OpenID Connect: https://developers.google.com/identity/openid-connect/openid-connect
- Token types: https://docs.cloud.google.com/docs/authentication/token-types
- Restricted scope verification: https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification

**Hosting**
- Hetzner Cloud: https://www.hetzner.com/cloud/
- Hetzner Regular Performance plans: https://www.hetzner.com/cloud/regular-performance/
- Fly.io pricing: https://docs.fly.io/about/pricing
- Cloudflare Durable Objects pricing: https://developers.cloudflare.com/durable-objects/platform/pricing/
- Durable Objects WebSockets: https://developers.cloudflare.com/durable-objects/best-practices/websockets/
- Durable Object lifecycle: https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/
- Durable Objects limits: https://developers.cloudflare.com/durable-objects/platform/limits/
- Workers pricing: https://developers.cloudflare.com/workers/platform/pricing/
- `workers-rs` Durable Object source: https://github.com/cloudflare/workers-rs/blob/main/worker/src/durable.rs

**Specifications**
- Server-Sent Events: https://html.spec.whatwg.org/multipage/server-sent-events.html
- WebSocket protocol: https://www.rfc-editor.org/rfc/rfc6455

**Other clients**
- Mimestream Private Push: https://mimestream.com/trust/private-push
- Mimestream push notifications help: https://mimestream.com/help/user-guide/push-notifications
- Mimestream privacy policy: https://mimestream.com/privacy
- Inbox Zero: https://github.com/elie222/inbox-zero
- Thunderbird for Android: https://github.com/thunderbird/thunderbird-android
- Mailspring Sync: https://github.com/Foundry376/Mailspring-Sync

**Crate metadata**
- `google-cloud-pubsub`: https://docs.rs/google-cloud-pubsub/1.8.0/google_cloud_pubsub/
- crates.io API, for `google-cloud-pubsub`, `worker`, `axum`, `jsonwebtoken` and `tokio-tungstenite`
