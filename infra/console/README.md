# Hotkey Console

Run `bun install --frozen-lockfile` from the workspace root. From this directory,
copy `.env.example` to `.env`, set `CONSOLE_SECRET` to a random value of at least
32 characters and initialize the auth database.

```sh
mkdir -m 700 -p data
bun run auth migrate
```

Set `CONSOLE_INITIAL_PASSWORD` in the environment for one command using a
unique temporary credential of at least 16 characters. Bootstrap the first
administrator with `bun run auth bootstrap <email> <name>`. Provision each
viewer with `bun run auth invite <email> <name>`. Share their initial password
through a private channel and clear the variable afterward. Users enroll a TOTP
authenticator, save their one-time recovery codes, and sign in again before
accessing the console. They can replace the initial password from the overview.

Run `bun run dev` and open `http://localhost:3000`. To run the built app, use
`bun run build` and `bun run start`. The Bun listener binds to loopback.
For a team instance, use a private HTTPS reverse proxy and set `CONSOLE_URL` to
its external origin. The proxy must preserve that host and keep the backend
private. Optionally set `CONSOLE_PORT` for the internal listener and
`CONSOLE_PROXY_IP_HEADER` to a client IP header that the proxy overwrites.
Without this header, Better Auth uses a shared rate-limit bucket.

Keep the auth database and secret under separate access controls. Schedule an
SQLite online backup from the console host. Use the absolute path to the live
database in the scheduled job and a fresh destination in an operator-owned
backup directory. Bun loads its own environment file, so set the source
explicitly in the backup job.

```sh
umask 077
console_db=/private/hotkey-console/data/console.sqlite
test -f "$console_db" &&
  backup_dir=$(mktemp -d /private/backups/console.XXXXXXXX) &&
  sqlite3 -readonly "$console_db" ".backup $backup_dir/console.sqlite"
```

Restore with the console stopped and private ingress disabled. Copy the
snapshot into a new directory so SQLite cannot pair it with the original
database's journal or WAL files. The original `CONSOLE_SECRET` decrypts the
saved authenticator secrets.

```sh
umask 077
snapshot=/private/backups/console.REPLACE_ME/console.sqlite
test -f "$snapshot" &&
  restore_dir=$(mktemp -d /private/hotkey-console/data/restore.XXXXXXXX) &&
  cp "$snapshot" "$restore_dir/console.sqlite" &&
  sqlite3 "$restore_dir/console.sqlite" 'BEGIN; DELETE FROM session; DELETE FROM verification; COMMIT;'
```

Set `CONSOLE_DB` in the console configuration to the absolute path of the
restored database and update the backup job to use that path.

Confirm that cleanup succeeded and reconcile account changes, password rotations,
and recovery codes consumed since the snapshot before re-enabling private ingress.
Keep ingress disabled until any uncertain credentials and recovery codes for
affected accounts have been replaced.

Set `CONSOLE_INGEST_TOKEN` to a random value of at least 16 characters (Glyphs refuses a
shorter one; Compose only rejects an empty value) and start the
local metrics stack with `docker compose up -d`. VictoriaMetrics is available on loopback
at `http://127.0.0.1:8428` and stores data in a named volume. Set `CONSOLE_METRICS_URL`
when it runs at a different origin.

Services push OTLP through `vmauth` on `http://127.0.0.1:8427`, which accepts only
`POST /opentelemetry/v1/metrics` with `Authorization: Bearer $CONSOLE_INGEST_TOKEN`. For
Glyphs, set `GLYPHS_OTLP_ENDPOINT=http://127.0.0.1:8427/opentelemetry` and
`GLYPHS_OTLP_TOKEN` to the same token. In production put TLS in front of `vmauth` and keep
VictoriaMetrics itself private: its own write and query port has no authentication, so
anything that can reach it can forge metrics. VictoriaMetrics serves a sample about 30 seconds after
it arrives, and Glyphs exports every 60 seconds.

The Glyphs page reads its history from VictoriaMetrics only, for the last hour, day, week or
30 days, and shows whether Glyphs has reported in the last three minutes. The console needs no
access to the Glyphs ops listener. Relay, Updater and Telemetry display an unavailable state
until their sources are connected.
