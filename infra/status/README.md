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

`wrangler.jsonc` carries a placeholder `database_id`; local runs ignore it. The compatibility
date cannot be newer than the bundled `workerd` supports, so raise it only with `wrangler`.
`@cloudflare/vite-plugin` installs its own `wrangler` and `workerd`, so a second pair sits in
the lockfile beside the pinned `wrangler`.
