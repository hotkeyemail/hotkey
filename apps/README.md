# Applications

`desktop/` contains the initial Tauri production scaffold. See its README for
commands and limits. Its Rust adapter belongs to the root Cargo workspace.

`relay/` is the optional Gmail notification relay. `update-server/` is the update
server; it currently holds the release catalog and offer rules only (see its
[design](../docs/update-server-design.md)).
