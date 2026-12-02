# Applications

`desktop/` contains the initial Tauri production scaffold. See its README for
commands and limits. Its Rust adapter belongs to the root Cargo workspace.

Server-side services live in [infra](../infra/README.md).

`www/` is the marketing website: a TanStack Start app built on `@hotkey/ui`, with the home page,
the `/oauth/authenticated` page shown after desktop sign-in, and the legal pages. Run it with
`bun run --cwd apps/www dev` (http://127.0.0.1:3200). Hosting is not chosen yet.
