# Hotkey updater

Read-only Tauri update service. No signing keys, binaries, database or request logs.
See [the contract](../../docs/services/updater.md).

```sh
cargo test --locked -p hotkey-updater
cargo build --locked --release -p hotkey-updater
UPDATER_MANIFEST_URL=https://your-host.example/releases.json cargo run --locked -p hotkey-updater
```

Publish `manifest.example.json` at an HTTPS endpoint under your control for synthetic
checks. Its artifacts and signatures are intentionally fake. The source URL is
required and must be HTTPS without credentials or a fragment. Requests to
`http://127.0.0.1:8090/v1/stable/darwin/aarch64/0.1.0` return 200 after the first
successful poll; `/healthz` is liveness and `/readyz` is freshness/readiness. Use
readiness to alert on an unavailable/stale catalog. Restart discards the catalog.

| Environment variable | Default |
| --- | --- |
| `UPDATER_BIND` | `127.0.0.1:8090` (loopback only) |
| `UPDATER_MANIFEST_URL` | required |
| `UPDATER_POLL_SECONDS` | `60` |
| `UPDATER_FETCH_TIMEOUT_SECONDS` | `10` |
| `UPDATER_MAX_AGE_SECONDS` | `86400` |
| `UPDATER_MAX_MANIFEST_BYTES` | `1048576` |
| `UPDATER_MAX_RELEASES` | `1000` |
| `UPDATER_MAX_PATH_BYTES` | `2048` |
| `UPDATER_MAX_REQUESTS` | `64` |

All numeric limits must be positive. SIGINT/SIGTERM stops polling and accepts a
five-second HTTP drain, then joins any in-flight fetch bounded by its timeout.
Run as a dedicated unprivileged service user with read-only application files and
no signing credentials. Linux native TLS needs the platform OpenSSL development
libraries for builds, runtime libraries and certificate roots; no vendored TLS is
added. Keep the already approved Rust toolchain and locked dependencies.

For Dokploy, set `UPDATER_MANIFEST_URL` to the public HTTPS catalog and configure
the reverse proxy for `update.hotkey.email`:

- Forward to the service on a private network. For a container, set
  `UPDATER_BIND=0.0.0.0:8090` and route to its internal port without publishing it
  on the host. A proxy sharing a host listener can use the loopback default.
- Disable access/request/IP logging (including hosting/CDN logs), and avoid raw
  request details in error logs. The app prints only fixed refresh failure categories.
- Disable caching, preserve `Cache-Control: no-store`, and pass 503 through.
- Configure finite connection/header/idle time limits and a connection cap suitable
  for the host. Handler concurrency does not cap idle connections at the listener.
- Confirm HTTP redirects to HTTPS, readiness failure/restore, polling withdrawal
  delay, request limits, SIGTERM shutdown and privacy behavior before deployment.

Use the [release checklist](../../docs/services/updater.md#operations-and-release-pipeline)
for signing and native verification before enabling public updates.
