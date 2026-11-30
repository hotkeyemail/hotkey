# Infrastructure

Server-side applications that run apart from the desktop. Rust crates here belong to the
root Cargo workspace, and any with a `package.json` joins the root Bun workspace.

`relay/` is the optional Gmail notification relay. `updater/` is the update
service with validated catalogs, HTTPS polling and Tauri responses (see its
[design](../docs/services/updater.md)).

`glyphs/` is the sender icon server. See its [README](glyphs/README.md) and the
[design](../docs/services/glyphs.md).

`console/` is the internal console shell. See its [README](console/README.md) for local setup
and its [design](../docs/services/console.md) for the metrics and updater milestones.
