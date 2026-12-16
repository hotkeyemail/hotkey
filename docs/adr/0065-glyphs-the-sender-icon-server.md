# Glyphs: the sender icon server

Date: 2026-11-20

The user chose to build the sender-logo source as a separate open-source server,
**Glyphs** (`apps/glyphs`), settling the "Revisit with a relay or BIMI" notes in
[Sender icons — 2026-11-18](0039-sender-icons.md) and in
[Structured senders, snippets and the reader](0044-structured-senders-snippets-and-the-reader.md).
The full design is in [services/glyphs.md](../services/glyphs.md); the dependencies it needs are
a proposal in [the Glyphs dependency record](../dependency-records.md#glyphs-sender-icon-server--2026-11-20), approved on 2026-11-21.

- **Source.** BIMI first, then the domain's own site icon, else nothing (the client
  keeps its monogram). The server fetches from sender domains so the desktop never
  does, which is why the removed direct `favicon.ico` fetching stays removed. Google's
  favicon service is not used again.
- **Trust.** BIMI is served when the domain publishes DMARC `quarantine` or `reject` and
  the SVG passes strict SVG Tiny PS validation; there is **no certificate (VMC/CMC)
  check in v1**. The logo is keyed to a domain whose DNS owner chose it, so an unverified
  logo can only misrepresent that domain's own brand. The server never sees a message, so
  the client was to show an icon only for a message that passed authentication
  (dropped on 2026-11-22, see [the client decision](0069-sender-logos-in-the-desktop-client.md)). A
  certificate check is a later upgrade with no API change.
- **Key.** The exact domain, then the registrable domain from the Public Suffix List, as
  BIMI specifies. The site-icon step runs only on the registrable domain, a refinement
  that avoids fetching pages from sender subdomains.
- **Output.** One fixed 128×128 opaque PNG tile (revised 2026-11-22: it was transparent
  padding, never cropped; see [the design](../services/glyphs.md#normalization)); bitmaps under
  64 px are rejected so a crisp monogram wins over a blurry favicon. SVG is never sent to
  the client, and SVG site icons are not used in v1.
- **Mailbox providers.** Consumer mailbox and ISP domains (Gmail, Outlook and similar)
  answer `404` without a lookup, so a person's address never borrows the provider's logo.
- **Privacy.** The server learns a domain and a network address and nothing else: no
  account, mailbox or identity. It never logs domains or client addresses, and its
  metrics are a closed set of types with no per-domain or per-client series. Responses
  are cacheable by domain. **The desktop feature will be opt-out** (on by default) with a
  Privacy toggle and an onboarding disclosure that a sender's domain is sent to a
  Hotkey-operated service. This is a user choice for convenience over the strictest
  default and is the one place this feature departs from the opt-in posture used for
  telemetry. The toggle and disclosure belong to the client work.
- **Client wall.** Requests must carry a `Hotkey Email/<version>` User-Agent or get
  `403`. It is a courtesy filter, not a security boundary; the rate limiter, cache and
  outbound limits provide the actual protection. No identity or token binds a request.
- **State and failure.** In-memory only. Hits are cached for 7 days, misses for 1 day,
  transient failures for about 5 minutes internally, and a stale hit is served for up to
  30 days past expiry when a refresh fails.
- **Operations.** A separate ops listener (loopback by default; it refuses to start on a
  non-loopback address without a bearer token) serves health, a JSON metrics snapshot and
  a self-contained, anonymous dashboard over 5-minute buckets for 7 days.
- **Delivery.** One draft PR carries the design, the dependency proposal, these records
  and then the implementation. The user approved the dependency table on 2026-11-21 and
  the implementation followed. Deployment and hosting are not decided and need their own approval, like the
  relay's.
- **Parked: Gravatar for personal addresses.** The user wants it considered later. It
  keys on a hash of the full address, so it would tell a third party a per-person
  identifier and not only a company domain. It needs its own decision and setting and
  probably a different path from Glyphs.

## Glyphs implementation notes — 2026-11-21

The server is implemented in `apps/glyphs` (see the [app README](../../infra/glyphs/README.md)).
Decisions made while building it:

- **Dashboard access.** The dashboard page is static and holds no data, so it and `/healthz`
  are open on the ops listener; the bearer token protects `/metrics`, and the page asks for
  it (kept in memory only) when the server answers `401`. `/metrics?window=<seconds>`
  limits the history returned, and every history row carries every column so the single
  range control can scope all panels.
- **Pages are cut, not refused.** A page longer than 256 KiB is read up to the cap and
  searched for icon links; images and logos over their caps are still refused.
- **Site results are shared across subdomains** through a second cache keyed by the
  registrable domain, so a sender's many subdomains cost one page fetch.
- **DNS.** The system configuration is the default. `GLYPHS_DNS_SERVERS` names resolvers
  explicitly; there is deliberately no silent fallback to a third-party resolver, which
  would see every sender domain.
- **Live run.** A manual run against real sites on 2026-11-21 produced correct icons for
  github.com, paypal.com and linear.app (two through BIMI, one through a site icon) and
  for stripe.com, cnn.com, slack.com and dropbox.com (one through BIMI, the rest through
  site icons), mapped `mail.stripe.com` to `stripe.com`, and answered `404` for gmail.com
  and a nonexistent domain. The split by source comes from the anonymous metrics, which
  by design do not say which domain used which. It also found three defects the fakes could not
  (native TLS not selected, large pages refused, subdomains refetching), all fixed with
  regression tests. This is a development check, not production acceptance: no deployment,
  load, hostile-site or long-running evidence exists yet.
