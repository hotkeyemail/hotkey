# Glyphs

A small server that turns a sender's domain into a safe 128×128 PNG logo tile for the
message list and reader. It looks for a BIMI logo first, then the domain's own site icon,
and answers `404` when there is nothing good, so the client keeps its monogram. The design
and its privacy rules are in [the design](../../docs/services/glyphs.md); the decision is in
[the record](../../docs/decisions.md#glyphs-the-sender-icon-server--2026-11-20).

This crate is the **server only**. The desktop client that uses it (a Rust fetcher, the Privacy
toggle and the avatar) is in `apps/desktop`; see
[the decision](../../docs/decisions.md#sender-logos-in-the-desktop-client--2026-11-21).

## Run it locally

```sh
cargo run -p hotkey-glyphs
curl -A "Hotkey Email/1.0" -o github.png http://127.0.0.1:8080/v1/github.com
open http://127.0.0.1:8081/          # the anonymous metrics dashboard
```

No account or credentials are needed. By default both listeners bind to loopback. Requests
must carry a `Hotkey Email/<version>` User-Agent; anything else gets `403`. That is a
courtesy filter, not a security boundary. `GET /healthz` on the public port needs no
User-Agent, is not rate limited and is not counted in the metrics, so an external monitor
can use it.

On Linux, building and running needs the OpenSSL development package, as the Gmail adapter
does. If the system DNS configuration cannot be read (a scoped link-local resolver such as
`fe80::1%en0` breaks the reader), name the resolvers explicitly:
`GLYPHS_DNS_SERVERS=1.1.1.1,8.8.8.8`.

## API

`GET /v1/{domain}` returns the PNG, a square opaque tile with the logo cropped and laid out (`200`, with `Content-Location` naming the domain it was
found for), `404` for no icon, `400` for a name that is not a public DNS name, `403` for a
wrong User-Agent, `429` over the rate limit, and `503` for a transient failure. Only the
`200` and `404` answers are cacheable. Send internationalized names in their ASCII
(punycode) form; percent-encoded names are refused.

Behind a reverse proxy, every request arrives from the proxy's address. Set
`GLYPHS_TRUSTED_PROXY_HEADER` (for example `X-Forwarded-For`, whose last value the proxy
appends) or the rate limit will treat all clients as one. When enabled, the public listener
must accept connections only from the trusted TLS proxy (use loopback or firewall
isolation). Direct clients can spoof this header and bypass per-client limits.

## Configuration

Every setting is an environment variable, or the matching flag (`GLYPHS_OPS_BIND` is
`--ops-bind`; flags win). Put secrets in the environment, because flags are visible to other
users on the host.

| Variable | Default | Meaning |
| --- | --- | --- |
| `GLYPHS_BIND` | `127.0.0.1:8080` | Public listener. Run it behind a TLS proxy. |
| `GLYPHS_OPS_BIND` | `127.0.0.1:8081` | Ops listener: `/healthz`, `/metrics`, dashboard. |
| `GLYPHS_OPS_TOKEN` | none | Bearer token for `/metrics`, at least 16 characters. **Required** for a non-loopback ops address; the server refuses to start without it. |
| `GLYPHS_CLIENT_PRODUCT` | `Hotkey Email/` | Required `User-Agent` prefix. Forks change it. |
| `GLYPHS_CONTACT_URL` | none | Shown in the outbound `User-Agent`. |
| `GLYPHS_TRUSTED_PROXY_HEADER` | none | Header whose last value is the client address. Requires public-listener isolation so only the trusted TLS proxy can connect. |
| `GLYPHS_DNS_SERVERS` | system | Comma-separated resolver addresses. |
| `GLYPHS_CACHE_MAX_ENTRIES`, `GLYPHS_CACHE_MAX_MB` | 50,000, 256 | Bounds of each in-memory cache. |
| `GLYPHS_RATE_PER_MINUTE`, `GLYPHS_RATE_TRACKED_CLIENTS` | 120, 100,000 | Per-client limit. |
| `GLYPHS_MAX_CONCURRENT_LOOKUPS`, `GLYPHS_MAX_CONNECTIONS` | 32, 1,024 | Upstream budget and connections per listener. |
| `GLYPHS_FETCH_CONNECT_SECS`, `GLYPHS_FETCH_TOTAL_SECS`, `GLYPHS_DNS_TIMEOUT_SECS` | 3, 5, 3 | Outbound timeouts. |
| `GLYPHS_OTLP_ENDPOINT` | none | OTLP/HTTP base URL for [metrics export](../../docs/services/glyphs.md#metrics-export). Export is off without it. |
| `GLYPHS_OTLP_TOKEN` | none | The receiver's bearer token for this service, at least 16 characters. **Required** with an endpoint, and different from the ops token. |

## Privacy cost

The operator of a Glyphs server can see which sender domains a client asks about and the
client's network address. This server never logs domains or client addresses, records
neither in metrics, and keeps no account or mailbox. Metrics are a closed set of counters with
no per-domain or per-client series, so they are anonymous by construction. Anyone running
the official instance for Hotkey users must say this plainly in the client's Privacy settings.

## Tests

```sh
cargo test -p hotkey-glyphs
```

All ordinary tests use fake DNS and fetch providers, a manual clock, and loopback sockets;
none touches the internet. The production transport is covered against a local server, and
the HTTP front end over real sockets. A live check against real sites is manual and opt-in:
run the server as above and request a few well-known domains.

GitHub Actions runs formatting, Clippy and these tests, then
[smoke.sh](smoke.sh) against the Compose container, when Glyphs, the workspace manifests
or the toolchain change. The script needs Linux, Docker Compose, `curl`, `openssl` and `sudo`:
it kills the container process to check the restart. It sends no lookup that leaves the
machine, although building the image downloads dependencies. Each run uses its own
Compose project, named `glyphs-smoke-<process id>`, and an ephemeral ops port, then
removes the project. After a killed run, find leftovers with `docker compose ls --all`.

```sh
infra/glyphs/smoke.sh
```

Another job runs [collector.sh](collector.sh): it starts the OpenTelemetry Collector
0.166.0, pinned by digest, on a loopback port, runs a local Glyphs binary against it and
compares what the Collector received with the metrics contract. It needs Linux, Docker,
`curl` and `openssl`, downloads the Collector image, and uses plain HTTP on the same
machine, so it does not test HTTPS delivery.

```sh
infra/glyphs/collector.sh
```

## Which build is running

The server names its release version and source commit in its first log line, in the
`build` field of `/metrics` and with `--version`:

```sh
docker compose -f infra/glyphs/compose.yaml exec glyphs glyphs --version
```

The commit is read from the checkout's `.git` files, which the image build receives
without the object database. Set the `GLYPHS_COMMIT` build variable to a full commit hash
when building from a source copy without `.git`. A missing or malformed value reads
`unknown`. Uncommitted changes are not detected, and a `GLYPHS_COMMIT` left set between
deployments is reported even when it is stale.

## Deploy with Dokploy

The official instance is `https://glyphs.hotkey.email`. [compose.yaml](compose.yaml) runs it
behind Dokploy's Traefik, with DNS pointing straight at the server.

1. Point an `A` record for the domain at the server. Add an `AAAA` record only if Traefik
   receives real IPv6 client addresses; otherwise IPv6 clients can share one rate limit.
2. Create a Docker Compose service from this repository with the Compose Path
   `./infra/glyphs/compose.yaml`. The build context is the repository root, because the crate
   inherits the workspace manifest.
3. Set `GLYPHS_OPS_TOKEN` in the service's environment, for example from
   `openssl rand -hex 32`. Deployment fails without it. `GLYPHS_CONTACT_URL`,
   `GLYPHS_DNS_SERVERS`, `GLYPHS_RATE_PER_MINUTE`, `GLYPHS_MAX_CONCURRENT_LOOKUPS`,
   `GLYPHS_OTLP_ENDPOINT` with `GLYPHS_OTLP_TOKEN`, and `GLYPHS_OPS_HOST_PORT` (default
   8081) are optional. Compose forwards no other setting. A deployed container needs the console's
   [HTTPS ingest](../console/README.md#deploy-with-dokploy) as its OTLP endpoint.
4. [Give Glyphs its own network](#give-glyphs-its-own-network), so other applications cannot
   reach the public listener directly and spoof the client address.
5. Add the domain to the `glyphs` service with container port `8080`, HTTPS and a Let's
   Encrypt certificate, then deploy. Redeploy after any later domain or network change.
6. [Connect Traefik to the network](#give-glyphs-its-own-network) if it is not on it.

Use a Docker Compose service, not an application built with Nixpacks. A Nixpacks build of
this repository stopped with `InheritedUnknownValue`; the Compose service builds with the
[Dockerfile](Dockerfile) instead.

Check the deployment:

```sh
curl -A "Hotkey Email/1.0" -o github.png https://glyphs.hotkey.email/v1/github.com
```

Then confirm the [running commit](#which-build-is-running) is the one you deployed. It
has not yet been confirmed that Dokploy keeps `.git` in its build checkout.

The server trusts the last `X-Forwarded-For` value, which Traefik sets to the connecting
address. Do not publish port 8080 on the host. If a CDN or another proxy is added in front of
Traefik, that value becomes the proxy's address, so revisit the trusted header first.

### Give Glyphs its own network

Dokploy [0.30.0](https://github.com/Dokploy/dokploy/releases/tag/v0.30.0) deprecated
Isolated Deployments in favor of per-service networks. By default a service joins
`dokploy-network`, which other applications on the server share.

Moving a service that has Isolated Deployments enabled? Turn it off in the Compose
service's advanced settings before redeploying. With it on, the 0.30.0 source adds a custom
network to the service without declaring it for the Compose project, so the file is invalid.

1. In Dokploy's **Networks** tab, create a `bridge` network such as `glyphs-edge` on the
   server that runs Glyphs. Leave **Internal** off, because lookups need outbound access.
2. In the Compose service's **Networks** section, attach it to `glyphs` and detach `glyphs`
   from `dokploy-network`. Attach no other application to it. Detaching also removes the
   Compose `default` network, which this single-service project does not need.
3. After deploying, list the containers on the network:

   ```sh
   docker network inspect glyphs-edge --format '{{range .Containers}}{{println .Name}}{{end}}'
   ```

   Expect Traefik and Glyphs only. Also confirm that
   `docker inspect --format '{{range $name, $_ := .NetworkSettings.Networks}}{{println $name}}{{end}}' <glyphs-container>`
   names only this network. The official instance needed Traefik connected by hand: after
   deploying, it was only on `dokploy-network`. Until Traefik shares a network with Glyphs,
   HTTPS requests to the domain answer `504 Gateway Timeout` after about 30 seconds, while
   the Glyphs container still reports healthy. If Traefik is missing, connect it, assuming
   Dokploy's standalone container name `dokploy-traefik`:

   ```sh
   docker network connect glyphs-edge dokploy-traefik
   ```

A connection made by hand is not part of Dokploy's saved network settings. It is lost if the
Traefik container is recreated, so list the containers again after a Dokploy or Traefik
update, and first when the domain stops answering.

These steps come from the release notes and a reading of the 0.30.0 source, which showed no
automatic connection of Traefik to a custom network. On the live server on 2026-12-01,
connecting `dokploy-traefik` by hand fixed the `504` without a restart or redeployment.
HTTPS routing and a logo lookup then worked from outside. The server's Dokploy version was
not recorded. The network's full container list and the loopback ops port have not been
verified there. A Swarm deployment of Traefik is not covered.

### Keep sender domains out of proxy logs

The request path holds the sender's domain, and the proxy sees the client's address.
Glyphs logs neither, but Traefik can. Before public traffic, and after every Dokploy or
Traefik change:

1. Leave Traefik access logging off. Remove any `accessLog` section or `--accesslog`
   option from its static configuration, and leave Dokploy's request logging on the
   **Requests** page off. Access logging is global and affects other applications on the
   server. A per-router `observability.accessLogs=false` is an alternative only if it is
   set on every router that serves Glyphs, including the ones Dokploy generates.
2. Keep Traefik's `log.level` at `ERROR`. Never use `DEBUG` or `TRACE`, even for a short
   investigation, while Glyphs takes public traffic.
3. Do not add request tracing, or a log shipper that captures request paths, in front of
   Glyphs. Check firewall and host logging for client addresses too.
4. Check with a canary. Note the start time. From a known address, request a name that no
   earlier run used, such as `canary-<random>.com`, through `https://glyphs.hotkey.email`.
   Stop the `glyphs` service, request another new name to force a proxy error, then start
   the service again. In Traefik's container log, any access log file and the host's log
   collectors, search the entries written since the start time for both names and your
   address. The check passes only if none appears.
5. If the check fails, restrict access to the logs that hold these values, fix the logging
   and repeat step 4 with a new start time and new names.
   - Before public traffic opens, do not open it until step 4 passes.
   - After it opens, first close the public route: remove the `glyphs.hotkey.email` domain
     from the Compose service in Dokploy and redeploy. Confirm that the `curl` command in
     step 6 no longer gets a response from Glyphs. Clients fall back to monograms. The
     canary needs the route, so restore it only once the logging is fixed, repeat step 4 at
     once and close the route again if the check fails. Real requests can arrive during
     that check.
6. After step 4 passes, confirm that the container is healthy and that
   `curl -sS -D - -o /dev/null -A "Hotkey Email/1.0"
   https://glyphs.hotkey.email/v1/gmail.com` shows status `404` with a `cache-control`
   header that starts `public, max-age=`. Without that header, the `404` did not come from
   Glyphs. Stopping the service interrupts it, so after public traffic opens, announce or
   schedule this check.

These steps have not been verified on the live server, including closing the route in
Dokploy, and Traefik's documentation does not say whether its error messages include
request paths or client addresses. Only the canary check can show that.

The ops listener is published only on the server's loopback interface. Reach the dashboard
through an SSH tunnel, open `http://127.0.0.1:8081/` and enter the token. If
`GLYPHS_OPS_HOST_PORT` is set, replace the second `8081` with its value:

```sh
ssh -L 8081:127.0.0.1:8081 user@server
```
