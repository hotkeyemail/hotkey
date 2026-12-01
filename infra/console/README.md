# Hotkey Console

## Run with Bun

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
`bun run build` and `bun run start`. The Bun listener binds to loopback unless
`CONSOLE_HOST` says otherwise; only the container sets it. Leave `NODE_ENV` unset: with
`production`, Bun 1.2.20 cannot load React's server renderer and the server exits at
startup.
For a team instance, use a private HTTPS reverse proxy and set `CONSOLE_URL` to
its external origin. The proxy must preserve that host and keep the backend
private. Optionally set `CONSOLE_PORT` for the internal listener and
`CONSOLE_PROXY_IP_HEADER` to a client IP header that the proxy overwrites.
Without this header, Better Auth uses a shared rate-limit bucket.

### Backup and restore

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

## Metrics

Set `CONSOLE_INGEST_TOKEN` to a random value of at least 16 characters (Glyphs refuses a
shorter one; Compose only rejects an empty value) and start the
local metrics stack with `docker compose up -d`. VictoriaMetrics is available on loopback
at `http://127.0.0.1:8428` and stores data in a named volume. Set `CONSOLE_METRICS_URL`
when it runs at a different origin.

Services push OTLP through `vmauth` on `http://127.0.0.1:8427`, which accepts only
`POST /opentelemetry/v1/metrics` with `Authorization: Bearer $CONSOLE_INGEST_TOKEN`. For
Glyphs, set `GLYPHS_OTLP_ENDPOINT=http://127.0.0.1:8427/opentelemetry` and
`GLYPHS_OTLP_TOKEN` to the same token. This works only for a Glyphs process on the same
host; a Glyphs container needs the [HTTPS ingest](#deploy-with-dokploy). Put TLS in front of
`vmauth` and keep
VictoriaMetrics itself private: its own write and query port has no authentication, so
anything that can reach it can forge metrics. VictoriaMetrics serves a sample about 30 seconds after
it arrives, and Glyphs exports every 60 seconds.

The Glyphs page reads its history from VictoriaMetrics only, for the last hour, day, week or
30 days, and shows whether Glyphs has reported in the last three minutes. The console needs no
access to the Glyphs ops listener. Relay, Updater and Telemetry display an unavailable state
until their sources are connected.

## Deploy with Dokploy

[compose.deploy.yaml](compose.deploy.yaml) runs the console, VictoriaMetrics and `vmauth`.
Only the ingest gateway gets a public domain. The console is published on the server's
loopback interface, and VictoriaMetrics publishes no port.

1. Point a DNS record for an ingest domain straight at the server.
2. Create a Docker Compose service from this repository with the Compose Path
   `./infra/console/compose.deploy.yaml`. The build context is the repository root.
3. Set `CONSOLE_SECRET` and `CONSOLE_INGEST_TOKEN` in the service's environment to two
   different values, each from `openssl rand -hex 32`. Deployment fails without them.
4. Leave Isolated Deployments off, which Dokploy 0.30.0 deprecates, and change nothing in
   the service's **Networks** section. Dokploy then adds the shared `dokploy-network` only
   to `ingest`, the service with the domain. `console` and `metrics` stay on the project's
   `default` network, which `ingest` also needs to reach the database. Do not copy the
   [Glyphs network steps](../glyphs/README.md#give-glyphs-its-own-network): detaching
   `ingest` from `dokploy-network` also removes it from `default`.
5. Add the ingest domain to the `ingest` service with container port `8427`, HTTPS and a
   Let's Encrypt certificate, then deploy. Never add a domain to `console` or `metrics`.
6. VictoriaMetrics has no authentication of its own, so check that other applications
   cannot reach it. This command must name only the project's default network:

   ```sh
   docker inspect --format '{{range $name, $_ := .NetworkSettings.Networks}}{{println $name}}{{end}}' <metrics-container>
   ```

   `docker network inspect <network>` must list only this deployment's three containers. If
   either check fails, remove the ingest domain, redeploy and fix the network settings.
7. On the server, create the first administrator. Find the console container with
   `docker ps`. The database is already migrated, because the container migrates it at
   each start.

   ```sh
   read -rs CONSOLE_INITIAL_PASSWORD && export CONSOLE_INITIAL_PASSWORD
   docker exec -e CONSOLE_INITIAL_PASSWORD <console> \
     bun src/auth/manage.ts bootstrap <email> <name>
   unset CONSOLE_INITIAL_PASSWORD
   ```

   Use `invite` in place of `bootstrap` to add a viewer.
8. Open a tunnel and visit `http://localhost:3000`:

   ```sh
   ssh -L 3000:127.0.0.1:3100 user@server
   ```

   The server side uses port 3100 because Dokploy's own dashboard uses 3000.
   `CONSOLE_HOST_PORT` changes it. `CONSOLE_URL` defaults to `http://localhost:3000` and
   must match the address in the browser. For team access without tunnels, put a private
   HTTPS proxy in front and set `CONSOLE_URL` and `CONSOLE_PROXY_IP_HEADER` as
   [above](#run-with-bun).
9. In the Glyphs service, set `GLYPHS_OTLP_ENDPOINT=https://<ingest-domain>/opentelemetry`
   and `GLYPHS_OTLP_TOKEN` to the value of `CONSOLE_INGEST_TOKEN`, then redeploy it. The
   certificate must come from a public authority.
10. Check the gateway. The first command must print `401`. A few minutes after step 9, the
    console's Glyphs page must show that Glyphs is reporting, and the Glyphs log must have
    no `metrics export failing` line.

    ```sh
    curl -s -o /dev/null -w '%{http_code}\n' -X POST \
      https://<ingest-domain>/opentelemetry/v1/metrics
    ```

These steps have not been run on a live server. The network behavior in step 4 comes from
reading the Dokploy 0.30.0 source. CI does not cover Dokploy, its mount of
`vmauth.yml` from the checkout, TLS or delivery from Glyphs over HTTPS.

### Back up and restore the container

The auth database is in the `console-data` volume. Copy a consistent snapshot to an
operator-owned directory:

```sh
umask 077
backup_dir=$(mktemp -d /private/backups/console.XXXXXXXX) &&
  snapshot="/data/backup-${backup_dir##*.}.sqlite" &&
  docker exec <console> bun -e 'const { Database } = require("bun:sqlite"); new Database(process.env.CONSOLE_DB, { readonly: true }).run("VACUUM INTO ?", [process.argv[1]])' "$snapshot" &&
  docker cp "<console>:$snapshot" "$backup_dir/console.sqlite" &&
  result=0 || result=$?
docker exec <console> rm -f "$snapshot" ||
  echo "remove $snapshot from the container by hand" >&2
[ "$result" -eq 0 ] || echo "backup failed" >&2
(exit "$result")
```

To restore, note the console image with `docker inspect --format '{{.Image}}' <console>`,
close tunnels and any private proxy, and run `docker stop <console>`. Use a directory name
under `/data` that does not exist yet:

```sh
docker run --rm --user root --volumes-from <console> -v "$backup_dir:/restore:ro" <image> sh -c '
  test ! -e /data/restore-1 &&
    install -d -m 700 -o bun -g bun /data/restore-1 &&
    install -m 600 -o bun -g bun /restore/console.sqlite /data/restore-1/console.sqlite' &&
  docker run --rm --volumes-from <console> <image> bun -e 'const { Database } = require("bun:sqlite"); const db = new Database("/data/restore-1/console.sqlite", { readwrite: true }); db.transaction(() => { db.run("DELETE FROM session"); db.run("DELETE FROM verification"); })(); console.log("accounts restored:", db.query("SELECT count(*) AS total FROM user").get().total)'
```

Continue only if the last line reports the number of accounts you expect. If either command
fails, keep the current `CONSOLE_DB`: at the next start, the container creates an empty auth
database at a path that has none. Then set `CONSOLE_DB=/data/restore-1/console.sqlite` and
redeploy. Keep the same `CONSOLE_SECRET`, and reconcile credentials as described under
[backup and restore](#backup-and-restore) before reopening access.

## Container checks

GitHub Actions lints, type-checks, tests and builds the console and the UI package, then
runs [smoke.sh](smoke.sh) against the deployment Compose file. The script needs Linux,
Docker Compose, `curl` and `openssl`. It covers sign-in, the ingest token rules, published
ports, container restrictions, and a backup and restore. It uses plain HTTP.

```sh
infra/console/smoke.sh
```
