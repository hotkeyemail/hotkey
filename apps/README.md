# Applications

`desktop/` contains the initial Tauri production scaffold. See its README for
commands and limits. Its Rust adapter belongs to the root Cargo workspace.

`relay/` is the optional Gmail notification relay. `updater/` is the update
service with validated catalogs, HTTPS polling and Tauri responses (see its
[design](../docs/update-server-design.md)).

`glyphs/` is the sender icon server. See its [README](glyphs/README.md) and the
[design](../docs/glyphs-design.md).
