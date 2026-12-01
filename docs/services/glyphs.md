# Glyphs design

Status: implemented in `infra/glyphs`; production deployment at `glyphs.hotkey.email` is
configured but not yet verified. This design records the decisions in
[the decision record](../decisions.md#glyphs-the-sender-icon-server--2026-11-20). The dependencies it uses are in
[the dependency proposal](../archive/dependency-records.md#glyphs-sender-icon-server--2026-11-20), approved on 2026-11-21.
Hosting is described in [Operations](#deployment).

## Purpose and scope

Glyphs is a small, public, open-source server that turns a sender's domain into a
128×128 PNG logo for the message list and reader, so the desktop can replace the
monogram avatar without contacting any sender and without telling a third party
anything but a domain. It follows the removal of the Google favicon lookup (see
[2026-11-18](../decisions.md#sender-icons--2026-11-18) and the
[2026-11-19 removal](../decisions.md#structured-senders-snippets-and-the-reader--2026-11-19)).

This design covers the **server** only. The desktop client (a Rust fetcher, a cache,
the Privacy toggle, the avatar UI and the CSP or IPC path) are separate work that
needs its own decisions. A server that is useless without a hosted account would
break the [local-ownership principle](../project-spec.md#principles), so Glyphs is
runnable locally with no credentials and the client's base URL is configurable.

## Decisions

| Topic | Decision |
| --- | --- |
| Name and place | `infra/glyphs`, one crate (library and thin binary) like `infra/relay`; no shared crate until something outside it needs the code. Separate from the relay: the relay holds verified mailbox sessions and must not also be an outbound fetcher exposed to arbitrary hosts. |
| Source | BIMI first, then the domain's own site icon, else nothing (the client keeps the monogram). The server fetches from sender domains so the desktop never does. |
| BIMI trust | The domain must publish DMARC `quarantine` or `reject` and the logo must pass strict SVG validation. No certificate (VMC/CMC) check in v1. See [Trust and limits](#trust-and-limits). |
| Site-icon trust | Revised 2026-11-22: the same enforcing DMARC policy is required before the site-icon step, so no logo of any kind is returned for a domain that does not block spoofed mail. |
| Lookup key | Exact domain, then the registrable domain from the Public Suffix List, as BIMI specifies. The response names the domain it resolved. |
| Output | One fixed 128×128 opaque PNG tile, cropped and laid out by the server (see [Normalization](#normalization)). No SVG or script reaches the client. |
| Opt-out | The desktop feature is on by default with a plain-language Privacy toggle. The server needs no identity either way. |
| Client wall | Requests must carry a `Hotkey Email/<version>` User-Agent. A courtesy filter, not security. |
| Mailbox providers | `gmail.com`, `outlook.com` and similar answer `404` without a lookup. |
| State | In-memory only: no database, no disk cache, no persisted metrics. |
| Operations | A separate ops listener serves health, aggregate metrics and an anonymous dashboard. |
| Future | Gravatar for personal addresses is parked with its own privacy decision. |

## Request flow

```text
GET /v1/{domain}
  reject unless the User-Agent names a Hotkey Email client      -> 403
  rate-limit the client (in-memory counters only)               -> 429
  validate and normalize the domain                             -> 400
  consult the answer cache (hit, stale hit or known miss)
  mailbox-provider domain                                       -> 404
  single-flight lookup per domain:
    for each of {exact domain, registrable domain}:
      BIMI: DMARC policy, TXT record, fetch, validate, rasterize
    site icon on the registrable domain, only if the domain enforces DMARC:
      page, icon candidates, decode
    normalize to 128x128 PNG, or record a miss
  200 image/png + Content-Location | 404 | 503
```

## API

### `/v1` compatibility promise

`GET /v1/{domain}` is unauthenticated. A query string is ignored. Clients must send the
[client User-Agent](#client-wall-and-rate-limit). An instance may require a different
product prefix.

| Status | When | `Cache-Control` | Body |
| --- | --- | --- | --- |
| `200` | An icon was found. | `public, max-age=N`, N at most 604800 | PNG |
| `404` | No icon: nothing usable, a mailbox provider or NXDOMAIN. | `public, max-age=N`, N at most 86400 | empty |
| `400` | `GET` for a name that is not a public DNS name, or any other path. | `no-store` | empty |
| `403` | Missing or wrong client User-Agent. | `no-store` | empty |
| `405` | A method other than `GET`, including `HEAD`. Sends `Allow: GET`. | `no-store` | empty |
| `429` | Client rate limit. No `Retry-After`. | `no-store` | empty |
| `503` | A transient upstream failure or overload. No `Retry-After`. | `no-store` | empty |

The checks run in the order User-Agent, rate limit, method and name, so `403` and `429`
can answer any request.

- Every reply above sends `X-Content-Type-Options: nosniff`. None sends a cookie or a
  CORS header.
- `200` also sends `Content-Type: image/png` and `Content-Location: /v1/<domain>`, where
  the lowercase ASCII domain is the one the icon came from: the requested name or its
  registrable domain.
- The image is a 128×128, 8-bit RGBA, non-interlaced PNG with every pixel opaque and
  only `IHDR`, `IDAT` and `IEND` chunks.
- `N` can be much lower than its maximum, for example for a stale icon. Honor it.
- Treat any other status, such as a proxy's `502` or `504` or the HTTP library's reply to
  a malformed request, as temporary. A connection over the limit is closed unanswered.

Within `/v1`, these statuses, headers, cache rules and the image format keep their
meaning. Changing or removing one needs a new path version. New response headers may be
added. Which domains have an icon, the pixels of a logo, lookup rules, rate limits and
timeouts are not part of the promise. [server.rs](../../infra/glyphs/tests/server.rs)
tests the promised statuses, headers and image format. Errors carry no body detail. A
fronting CDN must not cache `403` or `429`; the wall and limiter act on requests that
reach the origin.

### Domain validation

Lowercase and convert to ASCII with IDNA (the approved `idna`), at most 253 bytes,
labels of 1 to 63 bytes, no trailing dot, port, userinfo, path or IP literal. The
name must end in a suffix the Public Suffix List knows (an unknown TLD would
otherwise be treated as a suffix) and must not end in a reserved suffix (`.local`,
`.localhost`, `.internal`, `.test`, `.invalid`, `.example`, `.arpa`).

## Resolution pipeline

### Eligibility

A small embedded, sorted list of consumer mailbox and ISP domains (Gmail and
Googlemail, Outlook, Hotmail and Live, Yahoo, iCloud and `me.com`, Proton, AOL, GMX and
similar) answers `404` immediately. A message from `someone@gmail.com` must not show
Google's logo as though Google sent it. The list also holds forwarding relays whose
address domain is shared by every sender behind them, such as Apple's
`privaterelay.appleid.com`, Firefox Relay, SimpleLogin (including `aleeas.com` and `slmail.me`) and addy.io (whose aliases sit under `addy.io`), so one logo never stands in
for all of them. Only the relay's own subdomain is listed: `appleid.com` still resolves. The list is checked against the exact and the
registrable domain, is documented and is easy to extend.

### Lookup key

Candidates are the exact domain, then the registrable domain when it differs.
BIMI is tried at both, so `mail.stripe.com` can use a record published at
`stripe.com`. **Refinement of the "exact then registrable" decision:** the site-icon
step runs only on the registrable domain. Fetching the home page of every sender
subdomain (`e.newsletter.example.co.uk`, `bounce.mail.example.com`) would multiply
outbound requests for no better icon, because those hosts rarely serve a page at all.
The response's `Content-Location` carries the domain the icon was found for, so the
client can cache by the registrable domain.

### BIMI

1. Read `_dmarc.<domain>` TXT, falling back to `_dmarc.<registrable domain>`. Require
   `p` (or `sp` for a subdomain when present) of `quarantine` or `reject`, with `pct`
   absent or `100`. Otherwise BIMI does not apply.
2. Read `default._bimi.<domain>` TXT, then the registrable domain's. Parse
   `v=BIMI1; l=<https URL>`. Only the `default` selector is used. An empty `l=` is
   the domain declining BIMI, so the pipeline falls through to the site icon. `a=`
   (the certificate location) is ignored in v1.
3. Fetch the `l=` URL, which must be HTTPS, with the same outbound safety as any
   fetch and a 32 KiB body cap.
4. Validate the SVG against the SVG Tiny PS profile BIMI requires (below), then
   rasterize at 256×256.

### SVG validation and rasterization

The file is parsed with a strict XML parser and walked against an allowlist of
Tiny PS elements and attributes; anything outside it rejects the whole file. Always
rejected, whatever the allowlist: a DOCTYPE or entity declaration, `script`,
`foreignObject`, `style`, `image`, `a`, animation elements, event attributes, and any
`href` or `url()` that is not a same-document fragment. Required: `version="1.2"` and
`baseProfile="tiny-ps"`. A node-count cap bounds work. The rasterizer is built
without text, fonts, raster-image or file-system support, so even an allowlist
mistake cannot load a font, a file or a URL; the output size is fixed so rendering
cost is bounded. Rasterization runs on a blocking thread under the global
outbound-work limit.

*Revised 2026-11-29.* Any `stroke-dasharray` other than `none` rejects the file. Each
finely dashed long line costs about 0.3 s to render, hundreds fit under the size cap and
a render cannot be cancelled. The domain falls through to the site icon.

### Site icon

*Revised 2026-11-22.* The step runs only when the requested domain publishes an enforcing
DMARC policy (`quarantine` or `reject`, with `pct` absent or `100`), found the same way as
for BIMI (the exact domain, else the registrable domain with `sp` for a subdomain). A domain
with `p=none`, an invalid policy or no DMARC record is a definitive miss, and its site is not
fetched. This is what lets the desktop skip judging individual messages: a forged message can
only borrow the logo of a domain that blocks spoofing. A DNS failure here is transient.

On the registrable domain:

1. Fetch `https://<domain>/`, falling back to `http://` only if the HTTPS connection
   fails. Read the first 256 KiB (a longer page is cut, not refused) and tokenize it for `<link rel>` values containing
   `icon` (`icon`, `shortcut icon`, `apple-touch-icon`, `apple-touch-icon-precomposed`)
   and a `<base href>`. Resolve each `href` against the final page URL.
2. Skip any link or base longer than 2,048 bytes. Order candidates by declared `sizes` (largest first; `apple-touch-icon` assumed
   180). An SVG ranks below bitmaps of 128 px or more and above smaller ones. Then add
   `/apple-touch-icon.png` and `/favicon.ico` when the page did not.
   Try at most four candidates, one of which is always a bitmap, each through the same safe fetcher with a 1 MiB cap.
3. Markup is treated as SVG and follows [site SVG rules](#site-svg-icons). Anything
   else is decoded with the image codec (PNG, ICO, JPEG, WebP): a short side under 64 px
   is rejected, as is anything over a pixel cap (decompression bombs). The first
   candidate that passes wins.

After normalization, a tile that resembles a known website platform's stock icon is refused
like any other unusable candidate (`stock.rs`). The WordPress "W" logo is the one listed. A site
that never replaced it would otherwise show WordPress as the sender, and the logo says nothing
about who sent the message. The match is a 64-bit difference hash of the tile within 6 bits,
in either polarity, so a recolored copy matches. It also hides `wordpress.org`'s own site
icon, which is the same mark. BIMI logos are not checked, because a domain chose them as its
brand.

A page that is not HTML, has no candidate or only has refused or too small icons is a
definitive miss.

### Site SVG icons

*Added 2026-12-01.* A website's SVG need not follow SVG Tiny PS, so it has its own rules.
It is never edited or forwarded: it is accepted whole or refused, drawn, and only the PNG
is kept. It has no size floor.

- **Input.** At most 128 KiB, 1,000 nodes and 24 levels, with no DOCTYPE, processing
  instruction or text outside `title`, `desc` and `style`.
- **Elements.** The BIMI shapes and gradients plus `clipPath`, `symbol`, `use` and
  `style`. Editor data in other namespaces and `metadata` are ignored, unless it holds a
  stylesheet or a drawable element with an `id`, which the renderer could still use. Anything else,
  including scripts, images, text, filters, masks, patterns and markers, refuses the file.
- **References.** `href` and `url()`, in attributes and stylesheets, stay in the same
  document, and event attributes refuse the file. Reuse is counted with the renderer's
  own namespace and `href` precedence rules. The renderer is also given resolvers that load nothing, because its
  defaults read local files.
- **Cost.** A `use` target may not contain a `use`, and copies share the node budget.
  After CSS is applied, the drawing itself is refused for dashes, filters, masks,
  patterns, more than 32 clips, chained clips or more than 128 composited layers.

An SVG that wraps a bitmap or uses live text is refused. In release-build probes on Linux
x86_64, the slowest accepted shape tried, about 1,000 large gradient fills, took 0.77 s.
Site SVGs share the render slots and, like other renders, cannot be cancelled once started.

### Normalization

*Revised 2026-12-01.* The server makes every icon one square, opaque tile so no client has
to style logos of different shapes. A first design padded with transparency and never
cropped, which left white corners around a dark rounded square and floated a narrow mark in
wide margins. A second filled corners with one average colour and left circles and very
round squares floating on white. Each logo is measured instead (`raster::compose_tile`),
at 256 px at most:

1. Crop the transparent margins (pixels under 24/255 alpha are not part of the logo). An
   image with nothing visible has no tile and is a miss.
2. A **badge** is about as wide as it is tall (within 8%), covers at least 74% of its
   bounds, is solid across its inner ellipse and has a rim with at most two sharp colour
   changes. This covers circles and rounded squares with any corner radius.
3. A badge baked onto a flat frame, such as white corners around a rounded app icon, is
   cut out of it first. This applies only when the four corners share one opaque colour,
   the badge spans at least 88% of each side and its edge differs from that colour. A
   smaller shape on a background keeps the background.
4. A badge, or a logo that is about as wide as it is tall (within 25%), covers at least 80% of
   its bounds and has an edge that is at least half solid, is a **full tile**. A narrower or
   taller shape qualifies only when its whole outline is solid, so a tall mark that nearly fills
   its box, such as an N, stays a mark. Everything outside its outline takes the colour of the
   outline nearest to it towards the centre, so flat colours and gradients reach the
   square's corners. Transparent holes inside it take the edge's average colour.
5. Anything else is a **mark on transparency**, including rings and discs split into
   several colours. It is centred with a 16% margin on a white tile, or on a near-black one
   when the mark's alpha-weighted luminance is at least 200, so a white logo is not lost.
6. Resize with Lanczos on premultiplied pixels, composite onto the tile, and always
   re-encode to PNG. The server never forwards a source's bytes, metadata or format.

The classification is a heuristic with fixed thresholds, not a guarantee; an unusual logo
can land on the wrong side.

### Trust and limits

BIMI normally requires a certificate (VMC or CMC) and the receiving provider's DMARC
check on a specific message. v1 does neither:

- The logo is keyed to the domain, and whoever controls that domain's DNS chose it, so
  an unverified logo can only misrepresent that domain's own brand. Requiring DMARC
  enforcement keeps the policy at least as strict as BIMI's own prerequisite.
- The server never sees a message, so a forged `From:` address can borrow a real brand's
  logo. This design first made the client responsible for showing an icon only for a message
  that passed authentication; the user dropped that on 2026-11-22 because the DMARC
  enforcement requirement above already limits it (see
  [the decision](../decisions.md#sender-logos-in-the-desktop-client--2026-11-21)).
- A VMC/CMC check is a later upgrade and does not change the API.

## Caching and failure

State is in memory, bounded by entry count and bytes, and a restart simply refills it.

- **Site results by registrable domain:** the site-icon step is remembered separately per
  registrable domain, so the many subdomains one sender uses cost a single page fetch.
- **One in-flight lookup per domain:** a burst for one domain makes one upstream
  attempt; later waiters share its result. The lock is released before awaiting.
- **Answer cache:** a bounded LRU of PNGs and known misses. Hits live 7 days and
  misses 1 day, matching the `Cache-Control` the client sees.
- **Transient failures** (timeout, 5xx, connection refused, overload) are held
  internally for about 5 minutes so a flaky site is not hammered, and answer `503`
  with no caching headers.
- **Stale on error:** when a refresh of an expired hit fails, serve the stale PNG for
  up to 30 days past expiry.
- **Definitive misses** are NXDOMAIN, no icon, a decode failure and a bitmap under the
  floor. Provider domains are never looked up.

## Outbound safety

The server fetches from attacker-chosen domains. Every fetch, including BIMI logos,
page loads, icon candidates and each redirect, passes the same policy:

- Only `http` and `https` on ports 80 and 443; hosts must be DNS names, never IP
  literals; no userinfo. Names are queried as fully qualified, so a resolver search
  suffix never applies.
- The server resolves the name itself and rejects every address in a non-global
  range (loopback, private, link-local, CGNAT, multicast, documentation, benchmarking,
  IPv4-mapped and 6to4 forms of these, and the cloud metadata addresses) before
  connecting, then connects to the validated address. Native IPv6 must also be global
  unicast (`2000::/3`). A hostname that resolves to a mix is rejected if any address is
  not global.
- At most three redirects. Each is followed manually and re-validated from scratch,
  with no downgrade to other schemes. The client does not honor proxy environment
  variables.
- About 3 s to connect and 5 s total per fetch, a 256 KiB cap on pages (the prefix is
  kept), 1 MiB on images and 32 KiB on BIMI logos (a larger body is refused), enforced
  while reading rather than after. TLS is OpenSSL or the platform's own through
  `native-tls`, selected explicitly.
- Decoded images are capped by pixel count before allocation; output is always
  re-encoded.
- At most 32 upstream lookups run at once, and at most 8 for one registrable domain.
  Excess lookups are refused with `503`. Image decoding, SVG rendering and HTML parsing
  run off the async threads, two at a time, or one when the lookup budget is one; only
  admitted lookups wait for them.
- No cookies; an identifying User-Agent such as `HotkeyGlyphs/<version> (+<contact URL>)`
  with the operator's configurable contact URL; no `robots.txt` check, which matches
  how favicon and logo fetchers behave and costs a domain at most one lookup a week.

### Hostile input review

Reviewed on 2026-11-29 from the source of this crate, `ureq`, `image` and
`hickory-resolver`, with probes on Linux x86_64 and Rust 1.100.0 in a release build.

**Internal networks.** Every hop passes the same URL and address checks. The name is
resolved once per hop, one non-global answer rejects the hop, and `ureq` connects only to
the validated addresses, with no proxy, redirect following or connection reuse. A name
that answers differently on a later hop is checked again, so rebinding cannot swap in a
private address.

| Serious finding at `9a6c4b7c` | Measured | After the fix |
| --- | --- | --- |
| A color profile in a PNG inside an icon skipped the decode limit | a 612 KB file reached 623 MB | the limit applies |
| A long `<base href>` was copied into every candidate, on an async thread | one 230 KB page: 60 s, 537 MB | 5 ms |
| Dashed strokes in a BIMI logo | 100 paths in 6 KB: 30 s | refused |
| 32 decodes could run at once, about 200 MB each | over the 1 GB limit by calculation | 2 at once: 397 MB with two 16-bit 4000×4000 images |
| No per-domain lookup limit | by review: one slow domain could hold all 32 | at most 8 |

Smaller fixes: IPv6 outside `2000::/3` (such as `5f00::/16`) is refused, DNS names are
fully qualified, and a second proxy header line can no longer be overridden by the
client's first one. Slow headers and bodies end at the total timeout. Oversized, truncated
and corrupted inputs are covered by [hostile.rs](../../infra/glyphs/tests/hostile.rs),
[decode_memory.rs](../../infra/glyphs/tests/decode_memory.rs),
[transport.rs](../../infra/glyphs/tests/transport.rs) and the module tests. Of the other
shapes tried, the slowest SVG took 0.4 s and a page with 39,000 attributes took 0.75 s.

**Limitations.**

- The corrupted inputs are a fixed set, not fuzzing. A fuzzer needs approval.
- A public address is allowed even when it is this server's own or belongs to a host that
  trusts it. Firewall rules must not treat the server's address as trusted.
- A NAT64 gateway with a network-specific prefix would not be recognized.
- Four slow registrable domains can still fill all 32 lookups. Cached answers keep working.
- The public listener has no per-client connection limit; the proxy must provide one.
- Two caches of up to 256 MiB each plus two worst-case renders come close to the 1 GB
  limit. The load and endurance tests must measure this.
- The fully qualified DNS names are tested as a function, not against a real resolver.

## Client wall and rate limit

Clients must send `Hotkey Email/<semver> (...)`. The server matches the configured
product token as a prefix (default `Hotkey Email/`) and answers `403` before any DNS or
outbound work. A fork or self-hosted build changes the expected token through
configuration. A User-Agent is trivially spoofable, so this is a **courtesy wall, not a
security boundary**: it stops browsers, scrapers and misconfigured bots from causing
outbound fetches. Abuse resistance comes from the rate limiter, the cache and the
outbound limits. No identity, account or token binds a request, because that would
contradict the [privacy posture](#privacy).

The rate limiter keeps per-client counters in memory with a bounded table and drops
them under pressure. The client key is the connection's peer address, or the value of a
configured trusted-proxy header when the server runs behind a TLS-terminating proxy.
The server speaks plain HTTP and expects TLS at the proxy.

## Privacy

- The operator can observe which domains a client asks about and the client's IP at the
  network layer. Glyphs **never logs domains or client addresses**, never records them in
  metrics, and holds no account or mailbox. Tests assert that neither appears in log
  output, in serialized metrics or in an exported payload.
- Responses are cacheable by domain, so a CDN or the client's own cache absorbs repeats
  and the server sees each domain rarely.
- The desktop feature is **opt-out**: on by default, with a Privacy toggle and an
  onboarding disclosure that says a sender's domain is sent to a Hotkey-operated service.
  The user chose convenience over the strictest default; remote message images are
  already on by default under the
  [2026-11-19 decision](../decisions.md#next-desktop-features-and-remote-content-defaults--2026-11-19).
  That toggle belongs to the client work.
- The client is asked to send no `Referer`, and requests carry no cookies or identity.

## Operations

A second listener, loopback by default, serves operator endpoints. It never shares the
public listener's address:

| Path | Content |
| --- | --- |
| `/healthz` | `200` when the process serves, with no body detail. |
| `/metrics` | JSON snapshot of the build identity, the aggregates below and their recent history. `?window=<seconds>` limits the history returned (default and maximum 7 days). |
| `/` | A self-contained dashboard page. It is static and holds no data. |

The server refuses to start with a non-loopback ops address unless a bearer token is
configured, compares it in constant time, and sets no cookie or CORS header. The token
protects `/metrics`, the only path that returns data. `/healthz` and the static
dashboard page are open, so a browser can load the page and then ask for the token,
which it keeps only in memory.

### Deployment

Decided on 2026-11-29. The official instance runs from
[compose.yaml](../../infra/glyphs/compose.yaml) on a self-managed VPS with Dokploy. Traefik
terminates TLS for `glyphs.hotkey.email` with no CDN or other proxy in front, and the server
takes the client address from `X-Forwarded-For`. The ops listener is reachable only through
the server's loopback interface. Steps are in the
[app README](../../infra/glyphs/README.md#deploy-with-dokploy).

### Anonymous metrics

The exact names, units and values are the [metrics contract](glyphs-metrics.md).

Metrics are a closed set of types: there are no free-form string labels, so a domain,
address or header value cannot be recorded even by mistake. The only dimensions are:

- request outcome (`hit`, `miss`, `invalid`, `blocked_client`, `rate_limited`,
  `upstream_failure`);
- source kind (`bimi`, `site`, `none`);
- failure category (DNS, timeout, blocked address, decode failure, below the size floor);
- cache result (`hit`, `stale`, `miss`);
- latency in fixed histogram buckets;
- cache entry and byte counts, and in-flight work;
- client major version.

There are no top-N lists, no per-domain or per-client series and no per-request
timestamps. History is a ring of 5-minute aggregate buckets over 7 days in memory,
reset on restart; a scraper may read the same JSON for longer retention.

### Metrics export

Export is off unless `GLYPHS_OTLP_ENDPOINT` is set. It uses the official OpenTelemetry
Rust SDK and sends only what the [metrics contract](glyphs-metrics.md#otlp-export) lists,
over OTLP/HTTP with protobuf, every 60 seconds and once at shutdown.

- **Settings.** `GLYPHS_OTLP_ENDPOINT` is a base URL; Glyphs appends `/v1/metrics`. It
  must be `https`, except `http` to `localhost` or a loopback address, with no
  credentials, query or fragment. `GLYPHS_OTLP_TOKEN` is required with it, is sent as a
  bearer token, has at least 16 printable characters without spaces and must differ from
  the ops token. Invalid settings stop startup. A token without an endpoint does nothing.
- **Certificates.** HTTPS is checked against the Mozilla roots built into the binary, so a
  receiver with a private or self-signed certificate authority does not work.
- **Environment.** Request headers come from Glyphs alone, and the address, interval,
  temporality, retry policy and resource are set in code, so `OTEL_*` and proxy variables
  do not change them. This is tested for the variables in
  [export.rs](../../infra/glyphs/tests/export.rs), not for every one the SDK reads.
- **Failures.** Export runs on the SDK's own thread and never in a request. Each attempt
  is limited to 5 seconds, redirects are not followed and nothing is retried or queued.
  Counters and the histogram are cumulative, so the next export carries what a failed one
  missed. Gauge samples in between are lost, as is everything since the last accepted
  export if the process stops while the receiver is unavailable. The receiver sees one
  summed value per interval.
- **Shutdown.** After the listeners drain (up to 5 seconds), the last export gets up to
  3 seconds, within the Compose 10-second stop window.
- **Logs.** One line when exports start to fail, with the HTTP status if there is one, one
  when the receiver accepts a send but rejects data, adds a warning or sends a reply that
  cannot be read, and one when
  exports recover. A change of status within failures adds no line. Lines never name the
  endpoint or token or repeat receiver text. The rejected count is not logged.

Metrics go to the VictoriaMetrics instance read by the [console](console.md#metrics); alerts
are not chosen. Export is not enabled on the official instance.

### Recovery

Rollback, token rotation, outage and abuse steps are in
[Glyphs operations](glyphs-operations.md).

### Dashboard

The page is a single embedded HTML file that polls `/metrics`, draws inline SVG charts
and loads no script, font or style from outside (its content security policy allows
none). One range control (1 hour, 6 hours, 24 hours, 7 days) scopes every panel: summary
tiles (requests, icons served, cache hit rate, answers within 250 ms, current cache
size), requests over time stacked by outcome, and bars for response time, answer source,
lookup problems and client versions. Each panel has a table view, text is built with
`textContent`, and the palette is validated for light and dark. It adds no dependency.

### Logging

Only startup, shutdown, fatal-error and [metrics export](#metrics-export) status lines are
written, each from a closed set of messages with no request-derived text. The first startup line names the release version
and source commit.

## Configuration

Validated flags or environment variables, with defaults that are safe locally and no
secret in the repository:

| Setting | Default |
| --- | --- |
| Public bind address | `127.0.0.1:8080` |
| Ops bind address and bearer token | `127.0.0.1:8081`, no token |
| Client product token | `Hotkey Email/` |
| Outbound contact URL | none (the User-Agent omits it) |
| DNS servers | the system configuration (`GLYPHS_DNS_SERVERS` names explicit resolvers; there is deliberately no silent fallback to a third-party resolver, which would see every domain) |
| Cache bounds | 50,000 entries and 256 MiB, per cache (answers and site results) |
| Trusted-proxy header | none (peer address) |
| Rate limit | 120 requests per client per minute, 100,000 clients tracked |
| Lookups and connections | 32 concurrent upstream lookups, 1,024 connections per listener |
| Fetch and DNS timeouts | 3 s connect, 5 s total, 3 s DNS |
| Metrics export endpoint and token | none (export is off) |

Every setting is a `GLYPHS_*` environment variable with a matching `--flag`; see the
[app README](../../infra/glyphs/README.md).

## Modules and seams

```text
infra/glyphs/
  Cargo.toml
  src/
    main.rs        # config, signal wiring, exit
    lib.rs         # composition and run lifecycle
    config.rs      # validated configuration and limits
    domain.rs      # validation, registrable domain, eligibility list
    lookup.rs      # the pipeline and single-flight
    dmarc.rs       # DMARC policy parsing
    bimi.rs        # BIMI record parsing
    svg.rs         # Tiny PS and site SVG validation and rasterization
    site.rs        # page tokenizing and icon candidate selection
    stock.rs       # fingerprints of website platforms' stock icons
    raster.rs      # decode, quality floor, fit and PNG encode
    fetch.rs       # fetcher seam, safe production fetcher, address policy
    dns.rs         # TXT resolver seam and production resolver
    cache.rs       # bounded answer and failure cache
    limits.rs      # rate limiter and concurrency limits
    http.rs        # public listener, wall and routing
    serve.rs       # shared HTTP/1.1 server loop, limits and shutdown
    app.rs         # composition of the production providers and both listeners
    testing.rs     # fake DNS and fetch providers
    ops.rs         # ops listener, token check and dashboard
    metrics.rs     # closed metric types and bucket history
    export.rs      # optional OTLP export and its HTTP transport
    clock.rs       # time seam
  assets/dashboard.html
  tests/
```

Three seams carry fake providers: the **TXT resolver** (DMARC and BIMI records), the
**fetcher** (HTTP bodies, redirects and failures) and the **clock** (expiry, stale
windows and buckets). The address policy and every parser are pure and tested directly.
The production fetcher and resolver are thin adapters over the approved dependencies.
All lookup, cache, caching-header and wall behavior is tested through the fakes; live
network checks are opt-in and not run by default.

## Verification

Each risky rule has a regression test using fakes:

- the address policy for every blocked range, mixed answers and IPv4-in-IPv6 forms;
- redirects that hop to a private address, to a non-80/443 port, to another scheme and
  past the redirect limit;
- body caps enforced mid-stream, slow responses, oversized images and decompression
  bombs;
- BIMI and DMARC parsing, the opt-out `l=`, and SVG samples that must be accepted or
  rejected (script, entities, external references, text, raster images);
- the size floor, the tile cases (full tile, mark on light, mark on dark, blank) and the
  PNG-only output;
- cache expiry, single-flight, stale-on-error and bounded eviction;
- the wall, the rate limiter, ops-listener refusal to start unsafe and constant-time
  token comparison;
- that no domain, address or request header appears in logs or serialized metrics;
- that an exported payload holds only the documented names, attributes and values, and
  that an unreachable, hanging, refusing or redirecting receiver neither affects serving
  nor outlasts the stop window.

Root `bun run verify` and `bun run test` cover the crate once it is in the workspace.

## Not decided here

- A CDN in front of the official instance, which would change the trusted client-address
  header.
- ~~The desktop client, its Privacy toggle and onboarding disclosure, and where the
  client fetches from.~~ Decided and built on 2026-11-21; see
  [the decision](../decisions.md#sender-logos-in-the-desktop-client--2026-11-21).
- VMC/CMC verification and a persisted cache, if measurement shows a need.
- Gravatar: it hashes the **full address**, so a third party would learn a per-person
  identifier and not only a company domain. That breaks the domain-only privacy story
  above and needs its own decision, its own setting and probably a different path from
  this server. Parked in the [roadmap](../roadmap.md).
