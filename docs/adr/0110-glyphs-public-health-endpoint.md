# Glyphs public health endpoint

Date: 2026-12-01

An external status monitor cannot reach the ops listener, which is loopback only. Probing
`/v1/localhost` worked but counted every probe as an invalid or blocked request in the
metrics. The user chose a public `GET /healthz`.

- **Behavior.** It answers `200` with the body `ok\n` before the client wall and rate limit, and records no
  metric. It does no lookup and returns no data, the same body the ops listener already
  serves openly. This supersedes the rule that the public listener answers `400` for
  `/healthz`.
- **Ops listener.** Unchanged, and still loopback only.
- **Monitor.** Which status page or monitor to run is not decided. It should run off the
  Glyphs host so an outage of the host is still seen.
