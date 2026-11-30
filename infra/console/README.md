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
SQLite online backup from the console host, for example with
`sqlite3 "$CONSOLE_DB" ".backup /private/backups/console-YYYY-MM-DD.sqlite"`
using a dated destination in a directory owned by the console operator. Run
the scheduled job with `umask 077`. A restore needs the same
`CONSOLE_SECRET` to decrypt authenticator secrets.

Start the local metrics store with `docker compose up -d`. VictoriaMetrics is
available on loopback at `http://127.0.0.1:8428` and stores data in a named volume.
The console reads only the auth database in M0.
