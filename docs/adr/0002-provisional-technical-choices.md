# Provisional technical choices

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

- Tauri is selected for production under the approved scaffold scope below.
  Remaining M0 acceptance gates are open; dependency additions outside that scope
  still require approval.
- WebKit-backed email viewing, contingent on integration and isolation validation.
- Performance thresholds are targets, not benchmark results.
- SQLite + FTS5 with per-account databases and attachment files is the preferred
  storage evaluation direction after considering redb, LMDB/heed, Fjall, RocksDB
  and a separate Tantivy index. UI responsiveness takes priority over backfill
  throughput. Production adoption remains gated by measurements and dependency approval. See
  [requirements, evidence and experiment gate](../engine/storage.md).
