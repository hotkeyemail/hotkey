#!/bin/sh
# Regenerates (or with --check, verifies) the committed `.sqlx` query metadata.
#
# SQLx validates static queries against a database, so this builds a disposable one from
# the application migrations, the engine's per-account mail migrations and the storage
# probe's synthetic schema (all are
# compiled, and `.sqlx` is generated from a single database). Never point this at user
# data. Requires sqlx-cli; see docs/development.md for the pinned install command.
set -eu

repository_root=$(cd "$(dirname "$0")/../../../.." && pwd)
manifest_directory="$repository_root/apps/desktop/src-tauri"
scratch_directory="$repository_root/target/sqlx-dev"
database="$scratch_directory/schema.sqlite"

PATH="$repository_root/target/sqlx-tool/bin:$PATH"
export PATH

rm -rf "$scratch_directory"
mkdir -p "$scratch_directory"
DATABASE_URL="sqlite:$database"
export DATABASE_URL

sqlx database create
sqlx migrate run --source "$manifest_directory/migrations"
sqlite3 "$database" < "$manifest_directory/examples/storage_probe/migrations/1_initial.sql"
# Per-account mail databases have their own migrations, owned by the engine; their
# tables share the scratch database only so one `.sqlx` covers every query.
for migration in "$repository_root"/crates/engine/migrations/*.sql; do
    sqlite3 "$database" < "$migration"
done

cd "$repository_root"
if [ "${1:-}" = "--check" ]; then
    cargo sqlx prepare --check --workspace -- --all-targets
else
    cargo sqlx prepare --workspace -- --all-targets
fi
