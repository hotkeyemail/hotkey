# Local storage direction and evaluation

Status: agreed requirements and provisional technology direction, 2026-11-16.
Production adoption requires validation and explicit dependency approval.

Update 2026-11-18: the [email engine design](email-engine-design.md#storage) keeps
SQLite + FTS5 per account, moves mail storage into the engine, stores attachments
as content-addressed files (`sled` rejected) and runs the gate below as automated
tests on the real schema, required before Gmail dogfooding.

## Agreed requirements

- Retain downloaded headers and bodies until explicit removal. Unpinned downloaded
  attachments may be evicted; keep-offline attachments may not.
- Start with word-based local search and sender, recipient, date, mailbox and
  attachment-presence filters. Defer fuzzy/semantic search and attachment-content
  indexing. Addresses and code-like identifiers are required acceptance examples.
- Preserve original downloaded message representations alongside parsed fields so
  parser fixes and export remain possible. Do not assume identical provider formats.
- Backups/restores must preserve drafts, unsent messages and pending actions;
  provider synchronization cannot recover work that never reached the provider.
- Copy draft attachments into application-controlled storage before acknowledging
  a safe attachment. Protect those copies from eviction and include them in recovery
  until discard or resolved send. File import must not block the UI.
- On storage exhaustion or migration failure, preserve existing data, expose the
  error and stop acknowledging saves that did not persist. Disposable search
  indexes may be rebuilt; user-authored state must not be silently reset.
- UI responsiveness takes priority over history import throughput. Slow or pause
  backfill and indexing when necessary; keep progress/search coverage visible.

## Recommendation

Continue with SQLite and FTS5 as the first implementation candidate, one database
and attachment directory per account, plus a small shared settings store. Unified
inbox/search must merge account results. Per-account storage contains recovery and
removal work but does not isolate shared disk/CPU contention.

Use files for attachment payloads provisionally. This is a lifecycle choice, not a
claim that files are always faster than database blobs. Define and test durable
file publication, database references, interrupted imports, orphan cleanup and
consistent backup/restore before acknowledging attachment persistence. Raw MIME
may already contain attachment bytes: measure duplication before choosing its
physical representation.

## Alternatives researched

The following are architectural findings, not comparative Hotkey measurements.
Upstream throughput benchmarks do not establish UI latency for this workload.

| Candidate | Relevant upstream behavior | Assessment for Hotkey |
| --- | --- | --- |
| SQLite + FTS5 | WAL permits concurrent readers and a writer, with one writer per database. SQL and FTS5 cover structured queries and text search. | Preferred first candidate: related metadata, drafts, operations and index changes can use database transactions. Checkpoints and FTS maintenance still require latency tests. |
| redb | Embedded Rust key/value store with copy-on-write B+trees, MVCC and serialized writes. | Does not remove the single-writer constraint. Hotkey would maintain more query indexes and integrate a text search solution. No demonstrated benefit warrants that cost yet. |
| LMDB through heed | Memory-mapped key/value store; heed documents one active write transaction at a time. | Useful alternative for a read-heavy key/value workload, but not an escape from serialized writes. Adds application-managed indexes/search and mapped-file lifecycle constraints. No Hotkey latency evidence favors it. |
| Fjall | Rust LSM key/value engine with single-writer or optimistic serializable transaction modes. | Strongest alternative to investigate if measured write contention defeats SQLite. Multi-writer support is relevant, but conflict retries, compaction, durability and custom indexing must be evaluated as a whole. |
| RocksDB | LSM storage with background flush/compaction; upstream documents database-wide write slowdowns/stalls when maintenance falls behind. | More throughput-oriented machinery does not establish better foreground latency. Tuning and application-managed query/search work are not justified for the current unmeasured workload. |
| Tantivy alongside SQLite | Embedded full-text search library rather than a replacement transactional store. | Revisit if FTS5 fails search semantics or latency. A separate index adds replay, consistency and rebuild work, so first isolate a measured search bottleneck. |

Sources checked on 2026-11-16:

- [SQLite WAL concurrency, checkpoints and WAL growth](https://www.sqlite.org/wal.html).
- [SQLite FTS5, tokenization and merge maintenance](https://www.sqlite.org/fts5.html).
- [SQLite internal/external blob experiments and caveats](https://www.sqlite.org/intern-v-extern-blob.html).
- [redb design](https://github.com/cberner/redb/blob/master/docs/design.md).
- [heed environment and transaction API](https://docs.rs/heed/latest/heed/struct.Env.html).
- [Fjall architecture](https://github.com/fjall-rs/fjall) and
  [transaction modes](https://fjall-rs.github.io/post/fjall-3/).
- [RocksDB write stalls](https://github.com/meta/rocksdb/wiki/Write-Stalls).
- [Tantivy scope](https://github.com/quickwit-oss/tantivy).

These alternatives have not undergone pinned-version dependency/license,
toolchain or security assessment for adoption. No benchmark or license inference
from this shortlist authorizes installing any of them.

## Proposed SQLite execution model

- Keep database calls, MIME parsing, file operations and index maintenance off the
  UI thread. The UI receives bounded result pages and explicit pending/saved states.
- Start with one background writer per account and bounded reader concurrency.
  Prioritize draft/user-action persistence over history backfill; avoid starving
  background work indefinitely. Bound total resources across accounts as well.
- Prepare data outside transactions. Use short reads, indexed pagination and
  bounded write batches; a queued urgent save cannot preempt an active transaction.
- Start with WAL and `synchronous=FULL` for write connections. Measure durable
  commits rather than weakening the save promise for benchmark throughput.
  Verify macOS/platform flush behavior and configuration: FULL alone is not an
  unconditional guarantee against every hardware or power failure.
- Measure default checkpoint behavior first. Adjust checkpoint scheduling only
  with evidence; idle-only maintenance can fall permanently behind during backfill.
  Record busy errors, old readers, WAL growth and checkpoint duration.
- Initially prefer transactional consistency between message data and FTS updates.
  Measure merge costs. If indexing is later decoupled, persist an indexing backlog
  and expose incomplete coverage rather than silently losing updates.

See [SQLite synchronization settings](https://www.sqlite.org/pragma.html#pragma_synchronous)
and [macOS fullfsync option](https://www.sqlite.org/pragma.html#pragma_fullfsync).
Before choosing a Rust wrapper/version, verify its actual linked SQLite engine
includes the [WAL-reset corruption fix](https://www.sqlite.org/wal.html#the_wal_reset_bug)
(3.51.3 or a documented fixed backport). Do not assume the system SQLite or a
wrapper release contains it. Native engine and wrapper need separate assessment.

## Experiment and decision gate

Use synthetic data only, with realistic body-size distributions, long threads,
labels, malformed content and large attachments. Begin with 100,000 indexed
messages; exercise multiple accounts and a larger stress dataset separately.

Measure cold/warm cached launch, inbox paging, opening downloaded messages,
searching and draft saves while importing/indexing history. Include updates,
deletes, FTS merges and enough sustained activity to exercise checkpoints, not
just initial bursts. Add interruption, restart, disk exhaustion, migration and
backup/restore cases. Process termination does not prove power-loss durability.

Record hardware, OS, build mode, actual engine/version, settings, dataset sizes,
batch sizes and concurrency. Capture p50/p95/p99 and worst observed latency,
durable-save queue wait/commit time, import messages/bytes per second, memory,
CPU, disk I/O, WAL/index sizes and maintenance pauses. Measure actual UI feedback
as well as query time; a fast database benchmark alone cannot validate desktop responsiveness.

Compare against existing provisional targets during background activity:
cached inbox usable within two seconds, keyboard feedback within 50 ms and
initial search results within 200 ms. Report distributions and misses explicitly;
no percentile interpretation or durable-save deadline is silently adopted.
Set the save latency budget from measurements before accepting the experiment.

Throttle backfill before compromising foreground latency or durability. Confirm
backfill continues making progress under normal foreground use. If targets still
fail, identify queue contention, queries, index maintenance, flush cost or shared
disk/CPU saturation before changing engines. Evaluate Tantivy for an isolated
search failure or Fjall for an established write-path limitation. A replacement
must pass the same durability and mixed-load checks to justify its extra cost.

## First probe result — 2026-11-17

Scope: the synthetic probe in `apps/desktop/src-tauri/examples/storage_probe`.
It is evaluation-only, opens no application data, and **does not pass the gate
above**. It is a warm, single-account, short run.

Setup: Apple M2, macOS 27.0.1, release build, SQLite 3.51.3 (bundled through
SQLx 0.9.0), WAL, `synchronous=FULL`, `fullfsync=ON`. One write connection, two
read-only connections, 100,000 synthetic messages in batches of 100 (about every
97th has a large body), FTS5 maintained by triggers inside the same transactions,
and 350 MB resulting database. A foreground loop alternated a 50-row inbox page
plus an FTS query with a draft upsert routed through the writer queue (up to
eight queued saves before each import batch). The import took roughly 10 seconds
and yielded 521 foreground samples.

| Measurement (microseconds) | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- |
| Inbox page + FTS query (two reads) | 306 | 785 | 1,761 | 6,339 |
| Draft save queue wait | 2,828 | 15,347 | 37,687 | 109,070 |
| Draft save commit | 2,984 | 6,055 | 6,667 | 14,554 |

Reading these results:

- A draft save can wait behind an in-flight 100-message batch. The maximum
  observed queue wait was about 109 ms. Smaller or time-bounded batches are the
  first thing to try; the save latency budget is still unset.
- An earlier run reported a 19 µs commit p50. That was a probe defect: every save
  wrote identical text and SQLite skipped the rewrite, so no durable write was
  measured. Saves now write distinct content. Treat any result from a probe where
  repeated writes are identical as invalid.
- Not measured: cold start, checkpoint/WAL growth, FTS merge pauses, long
  sustained activity, multiple accounts, updates/deletes, interruption/restart,
  disk exhaustion, migration, backup/restore, attachments, native UI feedback,
  or power-loss behavior. The read results do not establish the 200 ms search or
  50 ms keyboard targets in the real application.
- `measurements.json` is written by the probe into the directory given on the
  command line (which must not exist) and is not committed.

Reproduce from the repository root:

```sh
SQLX_OFFLINE=true cargo build --release -p hotkey-desktop --example storage_probe --locked
target/release/examples/storage_probe <new-empty-directory-path>
```
