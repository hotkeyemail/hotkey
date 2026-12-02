# Hotkey status page

The public status page described in the [design](../../docs/services/status.md). This is the
scaffold: a TanStack Start app on Cloudflare Workers with the D1 schema. It has no checker,
data or deployment yet.

```sh
bun install
bun run --cwd infra/status migrate:local   # applies migrations to a local D1
bun run --cwd infra/status dev             # http://127.0.0.1:3100
bun run --cwd infra/status check
bun run --cwd infra/status test
bun run --cwd infra/status build
```

`src/worker.ts` is the Worker entry: it serves the app and runs two crons, a check every minute
and a prune at 03:00 UTC. Monitors are declared in `src/checker/monitors.config.ts`. To run a check
locally, with the dev server up:

```sh
curl "127.0.0.1:3100/cdn-cgi/handler/scheduled?cron=*+*+*+*+*"
```

The page and `/api/status` read one snapshot from D1, cached for 30 seconds with the Cache API.
Reports and maintenance windows are declared in `src/status/declarations.config.ts`.

`wrangler.jsonc` carries a placeholder `database_id`; local runs ignore it. The compatibility
date cannot be newer than the bundled `workerd` supports, so raise it only with `wrangler`.
`@cloudflare/vite-plugin` installs its own `wrangler` and `workerd`, so a second pair sits in
the lockfile beside the pinned `wrangler`.

## Webhook

On a state change the checker POSTs `{monitor, from, to, at, incidentId}` as JSON to the URL in the
`WEBHOOK_URL` secret. Both `WEBHOOK_URL` (https only) and `WEBHOOK_SECRET` must be set, or nothing is
sent. Each request carries:

- `X-Hotkey-Timestamp`: Unix seconds.
- `X-Hotkey-Signature`: `sha256=` and the hex HMAC-SHA256 of `<timestamp>.<body>` keyed with the
  secret. A receiver recomputes it over the raw body and rejects old timestamps.

A failed delivery is tried up to three times in the same run, back to back, with a five-second
limit each. Every attempt is a row in `webhook_deliveries` (status code or a failure kind, never an
error message). A webhook outage never fails the checks.

## Deploying

The Cloudflare account, D1 database and DNS are the maintainer's; nothing here creates them.

1. Create the database and copy its id into `d1_databases[0].database_id` in `wrangler.jsonc`:
   `bun x wrangler d1 create hotkey-status`. The id is not a secret.
2. Create an API token limited to Workers Scripts and D1 edit on that account. Add
   `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` as secrets of the GitHub environments
   `status-preview` and `status-production`. Give `status-production` required reviewers.
3. From `infra/status`, set the Worker secrets: `bun x wrangler secret put WEBHOOK_URL` and `WEBHOOK_SECRET`.
4. Run the **Status** workflow from the Actions tab with `preview`. It uploads a version without
   serving it or migrating. `production` is allowed only from `main`: it applies migrations, then
   deploys.
5. Attach `status.hotkey.email` to the Worker (Workers & Pages, Settings, Domains), and keep the
   zone's DNS record that Cloudflare creates.

Roll back from `infra/status`. Preview uploads are versions too, so never rely on the default
target:

1. `bun x wrangler deployments list` shows the versions that were live. Pick the last known-good
   production version id.
2. `bun x wrangler rollback <version-id>`. Cloudflare refuses a rollback that would restore an older
   secret unless forced.
3. A version keeps the secrets it was uploaded with, and `wrangler secret put` is refused while the
   faulty version is still the latest upload. Set the current values with
   `bun x wrangler versions secret put WEBHOOK_URL` and the same for `WEBHOOK_SECRET`, which build
   a new version from the rolled-back one. Check with `bun x wrangler versions list` that the new
   version is based on the known-good code, then `bun x wrangler versions deploy` it. Never deploy
   the faulty version.

Migrations are forward-only, so ship a new migration to undo a schema change.
