# Server-side apps live under infra

Date: 2026-11-29

The user chose a top-level `infra/` folder, listed in the root Bun workspaces, for
server-side applications. Glyphs, the relay and the updater moved there from `apps/`,
which keeps the desktop client. The planned console will live there too. There is still
one lockfile per package manager and one root verification command. Earlier entries name
the old paths. Dokploy's Compose Path for Glyphs is now `./infra/glyphs/compose.yaml`.
