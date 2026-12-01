# Glyphs operations

Recovery procedures for the official instance. Glyphs keeps no data on disk: a restart or
rollback loses only caches, rate-limit counters and metric history. A client that gets no
answer keeps showing its monogram.

Rehearsal status: [smoke.sh](../../infra/glyphs/smoke.sh) rehearses token rotation and the
automatic restart after a crash on a local Compose container. Nothing here has been
rehearsed on the live Dokploy deployment, and rollback, outage and abuse steps have not
been rehearsed anywhere.

Commands run from the repository root on a machine with the Compose project. Dokploy
chooses its own project name, so find the container with `docker ps` and use
`docker logs`, `docker inspect` and `docker exec` on the server.

## Look first

For an external monitor, expect `200` from `https://glyphs.hotkey.email/healthz`. It needs no
User-Agent and does not appear in the metrics.

```sh
curl -sS -D - -o /dev/null -A "Hotkey Email/1.0" \
  https://glyphs.hotkey.email/v1/gmail.com
ssh -L 8081:127.0.0.1:8081 user@server
curl -sS http://127.0.0.1:8081/healthz
curl -sS -H "Authorization: Bearer $GLYPHS_OPS_TOKEN" http://127.0.0.1:8081/metrics
docker inspect --format '{{.RestartCount}} {{.State.OOMKilled}} {{.State.Health.Status}}' <container>
docker logs --tail 50 <container>
```

If `GLYPHS_OPS_HOST_PORT` is set, replace the second `8081` in the tunnel with its value.
The first command expects status `404` with a `cache-control` header that starts
`public, max-age=`, and needs no outbound lookup. A `404` without that header did not come
from Glyphs; Traefik also answers `404` when no route matches. Run `curl` against port
8081 from a second terminal while the tunnel is open. Read `build.commit` and
`uptime_seconds` in the metrics before changing anything, because a restart erases them.

## Rollback

Use this when a deployment causes the fault.

1. Note the running commit (`docker exec <container> glyphs --version`) and the last
   commit known to work. Builds from before version identification have no `--version`.
2. Make the deployed branch contain the good state, preferably by reverting the bad commit
   through a reviewed pull request, then redeploy the Compose service. If `GLYPHS_COMMIT`
   is set as a build variable, change or clear it.
3. Confirm `--version` names the new commit. A build from before version identification
   has no `--version`, no `version=` startup line and no `build` field in `/metrics`. For
   one of those, confirm all three are gone, check `git rev-parse HEAD` in the checkout
   that was built, and check that `docker inspect --format '{{.Created}} {{.Image}}'
   <container>` shows a container created by this redeployment with a different image
   from the faulty one. Note that image ID before redeploying. This shows which checkout
   was deployed, not that the running binary proves its commit. Then repeat the health check and the `curl`
   above, and one BIMI and one site-icon lookup.

A rollback past the [hostile input fixes](glyphs.md#hostile-input-review) restores inputs
that can exhaust the server. Prefer fixing forward, or stop the service.

## Token rotation

Rotate after a suspected leak, when someone who knew the token leaves, or on your own
schedule. The token only protects `/metrics`.

1. Create a token with `openssl rand -hex 32`. Keep it out of tickets, chat and shell
   history.
2. Replace `GLYPHS_OPS_TOKEN` in the service environment and redeploy, which recreates the
   container. A plain restart keeps the old environment.
3. Check that the old token gets `401` and the new one `200`. Update the dashboard user and
   any scraper.

The caches start empty after the redeployment.

For `GLYPHS_OTLP_TOKEN`, create the new credential at the metrics receiver, replace the
value, redeploy, then revoke the old one. Check the receiver for new data and the Glyphs
log for `metrics export failing`. These steps have not been rehearsed, because no receiver
is chosen.

## Outage

| Symptom | Check | Action |
| --- | --- | --- |
| No HTTPS answer, health works | DNS, certificate, Traefik, firewall | Fix the proxy layer. Keep [proxy logging](../../infra/glyphs/README.md#keep-sender-domains-out-of-proxy-logs) off while debugging. |
| Container restarting | `RestartCount`, `OOMKilled`, the last log lines | A startup message about settings or DNS names the fix. After a recent deployment, roll back. For memory kills, save the metrics and see Abuse. |
| Running but unhealthy | `healthz`, host CPU, memory and disk | `docker restart <container>`. Docker restarts exited containers, not unhealthy ones. |
| Many `503` | `failures`: `dns`, `upstream`, `overload`, `deadline` | `dns`: check the resolvers or set `GLYPHS_DNS_SERVERS`. `overload` or `deadline`: see Abuse. Cached answers keep working. |
| `metrics export failing` in the log | The status in the line: `401` or `403` points to the token. `no response` points to the endpoint, network or certificate. | Fix the receiver or settings. Serving is not affected, and `/metrics` still works. |
| `metrics export incomplete` in the log | The receiver's own logs and limits | It rejected data, sent a warning or sent an unreadable reply. Fix it at the receiver. |
| Many `429` for normal users | Whether `clients_tracked` stays near 1 under real traffic, so all share one address | Check `GLYPHS_TRUSTED_PROXY_HEADER` and that no new proxy or CDN sits in front. Over IPv6, check that Traefik sees real client addresses. |

Never turn on request logging to investigate. Reproduce with your own test domain.

## Abuse

Signs are a jump in requests, `rate_limited`, `overload`, `deadline` or `decode`, a full
`clients_tracked`, memory kills, or a complaint from a site or host.

1. Save a `/metrics` snapshot and the restart state.
2. For request floods, lower `GLYPHS_RATE_PER_MINUTE` and redeploy, or limit connections
   and rates at the firewall or proxy without logging addresses or paths. The server
   itself has no per-client connection limit.
3. For expensive sender domains, `GLYPHS_MAX_CONCURRENT_LOOKUPS` bounds the work, but
   lowering it refuses legitimate lookups sooner. A restart clears running and cached
   work.
4. If the server is attacking another host or keeps exhausting its limits, stop the
   service. Clients fall back to monograms.
5. For a complaint about outbound requests, identify Glyphs by its `HotkeyGlyphs/<version>`
   User-Agent and set `GLYPHS_CONTACT_URL`. For vulnerability reports, keep details
   private until a fix is deployed.

Glyphs cannot block one sender domain, remove one cached logo or identify an abusive
client from its own records. Whether it should, and whether any temporary logging is ever
acceptable during an incident, are undecided. Until then, do not add either.
