# Local storage direction and evaluation

Status: agreed requirements and provisional technology direction, 2026-11-16.
Production adoption requires validation and explicit dependency approval.

Update 2026-11-18: the [email engine design](README.md#storage) keeps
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

Scope: a synthetic probe (`apps/desktop/src-tauri/examples/storage_probe`, removed on
2026-11-19 once the real-schema gate below superseded it; see git history).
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

The probe was removed, so these numbers can no longer be reproduced from the
repository; check out an earlier revision to rerun it.

## Storage gate results — 2026-11-18

Scope: `crates/engine/tests/storage_gate.rs` and the store's unit tests, on the
**real per-account schema** (migrations 0001–0007), driven through the engine
(sync worker, commands, search). Synthetic data only. This supersedes the first
probe above as the gate evidence; the probe remains evaluation-only.

**Verdict: the gate passes for the engine at 100,000 messages, with the limits
below.** It does not validate the desktop UI or power-loss durability. Attachments and raw
MIME were added 2026-11-19 and are covered in
[their own section](#raw-mime-and-attachment-files--2026-11-19).

### What is tested, and passes

| Case | How | Result |
| --- | --- | --- |
| Crash and restart, writes | A child process organizes messages and prints each acknowledged one; the parent `SIGKILL`s it after 60, reopens, and checks every acknowledged change and `PRAGMA integrity_check` | No acknowledged change lost; database sound |
| Crash and restart, sync | A child syncs 3,000 messages pass after pass and is `SIGKILL`ed after four passes; the parent resumes | Completes with exactly 3,000 messages, none lost or duplicated |
| Disk exhaustion | `PRAGMA max_page_count` fixed at the current size, then a 2 MB message | Refused whole: no row, search entry, thread or membership half-saved; stored mail intact; the same write succeeds once space returns; FTS integrity check passes |
| Migration | Real migrators: backup contents, failed migration, retry, backup pruning | A failed migration leaves the database at its old version with its backup; the next open retries |
| Multiple accounts | Three accounts sync concurrently, one with a permanently failing provider, then one is removed mid-sync | Each stores only its own mail; the failure is reported for its account only; removal leaves the others syncing |
| Search maintenance | FTS entries follow insert, delete and text updates; rebuild restores an emptied index | Index never lags stored mail; operators and quotes in input cannot fail a query |

### Mixed-load measurement

`measure_mixed_load` imports a full history through the real sync worker (200 recent
messages, then 10 pages of 100 per pass) while a foreground loop runs every ~20 ms:
a 50-message Inbox page, a search for a common word, and a durable organize command
on the newest message. 50 messages arrive mid-import. This is a deliberately
adversarial load: a person reads in bursts, and the loop never pauses.

Setup: Apple M2, macOS 27.0.1, **release build**, SQLite 3.51.3 (bundled through SQLx
0.9.0), WAL, `synchronous=FULL`, `fullfsync=ON`, one writer and two readers per
account. Bodies are 1–5 KB, every 97th is 64 KB, from a 24-word vocabulary; every
50th contains an address and `account_id`. 100,050 messages, 523.5 MiB
(5,486 bytes per message including the index).

| Measurement (final run, 100,050 messages) | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- |
| Inbox page (50 messages), during import | 1.3 ms | 2.3 ms | 3.2 ms | 14.5 ms |
| Search "report" (25 results, common word), during import | 23 ms | 73 ms | 138 ms | 607 ms |
| Durable organize write (queue wait plus commit), during import | 3.5 ms | 10.8 ms | 15.4 ms | 49 ms |

- Import: 347 s, 288 messages/s. This is bounded by one fsynced transaction per
  message, not by parsing; a real Gmail account will be bounded by the network.
- Write-ahead log: peak 11.5 MiB, 0 bytes after `shutdown`.
- Memory: peak 33 MiB resident for the whole process.
- Cold start (new engine over the stored 100,050 messages): open 2.7 ms, first Inbox
  page 2.0 ms, first search 61 ms (repeat 59 ms).
- Against the provisional targets (cached inbox under 2 s, keyboard feedback under
  50 ms, search under 200 ms): all met at p95 and for cold start. Search's worst
  single query was 607 ms. **No latency budget is adopted from this**; the data
  would support a 50 ms keyboard-feedback target for durable writes with about 3×
  margin at p99 on this hardware.

A 20,000-message run met every target as well (Inbox p95 15 ms, write p95 11.5 ms,
peak log 5.1 MiB).

### What the gate found, and what fixed it

The first 100,000-message run did **not** meet the targets. Each cause was found by
measurement and fixed, and the same harness re-run:

| Run (100,050 messages) | Inbox p50 / p95 / max | Search p95 / max | First search after restart | Peak log |
| --- | --- | --- | --- | --- |
| Before any fix | 22 ms / 97 ms / **5.0 s** | 74 ms / 2.3 s | 96 ms, then **2.6 s** on repeat | 103 MiB |
| + checkpoint between sync passes | 25 ms / 122 ms / 1.6 s | 92 ms / 885 ms | 85 ms, repeat 62 ms | 53 MiB |
| + Inbox query walks arrival order | 1.3 ms / 2.4 ms / 11.6 ms | 83 ms / 658 ms | 329 ms | 20 MiB |
| + search selects IDs before bodies | 1.3 ms / 2.3 ms / 14.5 ms | 73 ms / 607 ms | 61 ms | 11.5 MiB |

1. **Write-ahead log never restarted.** SQLite can only restart the log while no
   reader holds an older snapshot. With a reader always active during a long import,
   the log grew to 103 MiB and reads stalled for seconds. The worker now requests a
   `wal_checkpoint(TRUNCATE)` at the end of each pass, waiting only 100 ms for
   readers because the writer is held meanwhile. Best effort: if readers never
   pause, the log still grows until they do.
2. **Every Inbox page was O(mailbox).** The planner drove from the mailbox's
   membership rows, looked up each message and sorted all of them: 20 ms at 100,000
   messages and growing linearly. The original message list walked `messages_by_arrival` and checked
   membership per row: 0.06 ms in isolation. A rarely used mailbox (3 of 100,000
   messages) still scans, about 32 ms, which is acceptable while only the Inbox is
   paged. `COUNT(*)` for the total remains O(mailbox), about 2 ms at 100,000.
3. **Search sorted whole rows.** Every match's body went through the sorter before
   the limit applied. It now picks the newest matching IDs first and reads full
   messages for those only.

### Not measured, and known limits

- Native desktop feedback: nothing here measures the webview, IPC or rendering.
  The 50 ms keyboard target is for the interface, not the database.
- CPU use, disk I/O and idle CPU; only resident memory was sampled.
- Power loss: `SIGKILL` tests prove process termination, not that the hardware
  honored `fullfsync`.
- Datasets above 100,000 messages and per-mailbox stress beyond the Inbox; multiple
  accounts are tested for correctness under concurrency, not timed.
- Backup/restore (the pre-migration backup is tested; restoring from it is a manual
  operation). Attachments and raw MIME came later; see the section at the end.
- Bodies are synthetic with a small vocabulary. Real mail has a heavier-tailed word
  distribution, which changes FTS size and the number of matches per word.
- Search without a limit on matches is O(matches) before the limit, so a word in
  half of all mail is slower than a rare one ("report" above is the common case).
- The Gmail adapter is not in the loop: provider latency, rate limits and sender
  variety are untested here.

Reproduce from the repository root (about 6 minutes at 100,000, release build):

```sh
HOTKEY_GATE_MESSAGES=100000 cargo test --release -p hotkey-engine \
  --test storage_gate measure_mixed_load -- --ignored --nocapture
```

The ordinary suite (`cargo test --workspace`) runs the crash, resume, isolation and
disk-full cases without the large dataset.


## Phase 1 conversation query measurement — 2026-11-19

The Phase 1 run imported all 100,050 synthetic BulkProvider messages (33,351
threads), then exposed a slow conversation query plan. SQLite chose to scan all
mailbox members inside the per-candidate newer-message test. Rewriting that join
as a thread lookup with a nested membership `EXISTS` uses the existing
`messages_by_thread` index. The unread sibling test uses the same shape. No new
index or dependency was added; SQLx metadata was regenerated and the conversation
behavior tests pass.

The slow sampling run was stopped after preserving its completed synthetic
database under `target/phase1-gate`. The final query measurement reuses that
unchanged dataset, with no sync worker and no verification builds running beside
it. The original mixed-load run therefore supplies no completed new import-rate
receipt; the earlier mixed-load results above remain historical evidence.

Setup: Apple M2, macOS 27.0.1, release build, bundled SQLite 3.51.3, same generated
bodies and schema as the gate. Fresh test process and engine, **warm OS page cache**.
100 sequential samples per operation, interleaved conversation pages, unread pages,
unread counts and common-word search. This measures the engine, not native UI.

| Measurement | p50 | p95 | p99 / max |
| --- | --- | --- | --- |
| Conversation page (50) | 69.3 ms | 86.1 ms | 172.5 ms |
| Unread conversation page (50) | 66.1 ms | 90.5 ms | 353.5 ms |
| Unread conversation counts | 64.5 ms | 110.1 ms | 360.0 ms |
| Search `report` (25) | 114.2 ms | 173.1 ms | 233.1 ms |

Engine open: 3.7 ms; first conversation page: 75.9 ms. Exact message/thread totals,
coverage, database integrity and FTS integrity passed. Search meets the provisional
200 ms target at p95, with a 233 ms worst sample. No latency budget is adopted from
this run. Sparse labels, unread-heavy/very large threads, concurrent native
interaction, truly cold OS cache and real-provider timing still need measurement.

To repeat against the retained synthetic dataset (absolute root required):

```sh
HOTKEY_GATE_ROOT="$PWD/target/phase1-gate" cargo test --release -p hotkey-engine \
  --test storage_gate measure_completed_gate_queries --locked -- --ignored --nocapture
```

The ordinary full gate can regenerate a synthetic database, but deletes its
throwaway directory after completion; preserve a consistent SQLite backup before
cleanup when investigating queries independently. Do not use personal mail.


Closure recheck after the user accepted the missing pre-change live comparison:
`measure_completed_gate_queries` passed again on the same retained 100,050-message /
33,351-thread fixture, with database and FTS integrity intact. First page 73.6 ms;
p95 conversation page 114.6 ms, unread page 83.0 ms, unread counts 102.5 ms, search
221.5 ms. The search sample exceeds the provisional 200 ms target, so the earlier
173.1 ms p95 does not establish that target reliably. The code was unchanged;
these are distinct measurement receipts, not evidence of a code regression. No
latency budget or native performance acceptance is adopted. Final receipt:
`target/phase1-final-query.log`.

## Conversation search measurement — 2026-12-21

Search now lists conversations with whole-conversation counts
([#222](https://github.com/hotkeyemail/hotkey/issues/222)), and the gate measures that
read: 25 conversations of one account. Setup: Intel i5-4440 (4 cores), Linux, release
build, SQLite 3.51.3, 100,050 synthetic messages, other work running on the machine.
For comparison, a temporary uncommitted change timed the previous message search
beside it.

| Search `report` (25) | New p95 | Previous p95 |
| --- | --- | --- |
| During import (2,680 samples each) | 163.3 ms | 160.8 ms |
| Completed database (100 samples each) | 268.7 ms | 271.9 ms |

The two reads cost the same. The 200 ms target was met during import in this run and
missed at 230.3 ms p95 in an earlier, more heavily loaded one. It is missed on the
completed database by both reads, so this machine does not establish the target there.

## 100,000-message scaling measurement — 2026-12-25

Scope: `measure_mixed_load` after reader pragma tuning
([#273](https://github.com/hotkeyemail/hotkey/issues/273)), per-mailbox conversation
projection ([#274](https://github.com/hotkeyemail/hotkey/issues/274)), search covering
indexes ([#275](https://github.com/hotkeyemail/hotkey/issues/275)), and passive
backfill WAL checkpoints with thresholded bounded truncation
([#276](https://github.com/hotkeyemail/hotkey/issues/276)).

Setup: Intel(R) Core(TM) i5-4440 CPU @ 3.10GHz, Ubuntu 26.04.1 LTS
(Linux 7.0.0-48-generic x86_64), release build, bundled SQLite 3.51.3, WAL,
`synchronous=FULL`, `fullfsync=ON`, `foreign_keys=ON`, one writer and two account
readers (`cache_size = -16384`, `temp_store = MEMORY`, `mmap_size = 0`). 100,050
synthetic messages (50 arrived mid-import), 2,291 foreground iterations, plus
completed-database common-word search and seeded sparse-label (8 messages) and
large-thread (120 messages) stress shapes after reopen.

| Measurement | Samples | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- | --- |
| Inbox page (50), during import | 2,291 | 3.4 ms | 5.9 ms | 6.4 ms | 9.4 ms |
| Conversation page (50), warm after reopen | 100 | 2.8 ms | 3.7 ms | 4.1 ms | 4.1 ms |
| Unread conversation counts, warm after reopen | 100 | 2.8 ms | 3.9 ms | 4.5 ms | 4.5 ms |
| Sparse label page (50), 8 messages | 100 | 0.5 ms | 0.8 ms | 2.6 ms | 2.6 ms |
| Inbox page with large thread (50) | 100 | 2.4 ms | 3.7 ms | 6.4 ms | 6.4 ms |
| Large thread read (120 messages) | 100 | 1.6 ms | 2.3 ms | 4.1 ms | 4.1 ms |
| Search `report` (25), during import | 2,291 | 15.4 ms | 45.1 ms | 58.9 ms | 65.0 ms |
| Search `report` (25), warm after reopen (completed DB) | 100 | 23.8 ms | 29.3 ms | 30.9 ms | 30.9 ms |
| Durable organize write, during import | 2,289 | 0.8 ms | 1.9 ms | 3.5 ms | 11.3 ms |

- Import: 99.9 s, 1,001 messages/s (on tmpfs-backed `/tmp`).
- Storage: database 551.8 MiB (5,783 bytes/message), peak WAL 10.7 MiB, WAL before
  close 10.7 MiB, WAL after close 0 bytes.
- Memory: peak 43 MiB resident for the process.
- Cold start (new engine over the stored 100,050 messages): open 3.0 ms, first Inbox
  page 5.5 ms, first search (`account_id`, 25 found) 5.0 ms, repeat search 3.5 ms.
- Provisional targets (cold inbox < 2,000 ms, inbox/write p95 < 50 ms, search p95
  < 200 ms during import and on the completed database): all met with margin,
  including worst-case durable write (11.3 ms) and common-word search (65.0 ms during
  import, 30.9 ms completed). This still measures the engine on synthetic data rather
  than native UI rendering or power-loss durability.

## Conversation paging during import — 2026-12-26

The release gate imported 100,000 synthetic messages plus 50 arrivals on macOS.
The foreground loop read 50 Inbox conversations, searched and organized mail.
For comparison, the same loop on `7ea9375e` read conversations and checked the
stored message count for completion. Earlier runs measured individual messages.

| Conversation page | Base p50 / p95 | One-way paging p50 / p95 |
| --- | --- | --- |
| Newest during import | 1.48 / 2.05 ms | 1.61 / 2.08 ms |
| Newest after reopen | 1.04 / 1.57 ms | 0.98 / 1.59 ms |
| Older after reopen | Unmeasured | 0.91 / 1.29 ms |

All targets passed, including the 50 ms p95 budget for paging. The two runs
imported 214 and 174 messages/s respectively. These are single runs on one
machine. Filter-only search still uses `messages_by_arrival`.

## Raw MIME and attachment files — 2026-11-19

Scope: `crates/engine` migrations 0015 and 0016, `raw_mime.rs`, `file_store.rs`,
`store/files.rs` and `store/raw.rs`, with the tests named below. Synthetic data only.
This closes the "attachments and raw MIME" gap the gate above listed, for correctness
and failure behavior; it measures nothing about attachment speed on a real account.

### Raw MIME

A downloaded message keeps its raw bytes, zlib-compressed, in `message_raw` beside the
parsed fields; `messages.raw_partial` is 1 when no complete copy is stored (over 2 MiB,
headers only, or stored before the migration). Compression is `flate2 =1.1.11` with the
pure-Rust backend at level 6, on the same bounded blocking pool as parsing.

Measured with `cargo test --release -p hotkey-engine --lib measure_compression --
--ignored --nocapture` on an Apple M2, release build. The corpus is deterministic
pseudo-random data cut at the 2 MiB threshold: prose from a 3,000-word vocabulary with
skewed word choice (random letters, so it compresses worse than real language), HTML
rows with varied attributes and links, and base64 of random bytes (an attachment).

| Content (size at 2 MiB cap) | Level | Stored | Compress | Expand |
| --- | --- | --- | --- | --- |
| Prose, 2,097,152 B | 1 | 59.9% | 14.4 ms | 8.6 ms |
| Prose, 2,097,152 B | 6 | 38.9% | 26.1 ms | 6.9 ms |
| HTML, 1,327,747 B | 1 | 22.9% | 2.9 ms | 2.1 ms |
| HTML, 1,327,747 B | 6 | 20.0% | 19.4 ms | 2.1 ms |
| Base64 attachment, 1,539,472 B | 1 | 76.0% | 5.1 ms | 3.9 ms |
| Base64 attachment, 1,539,472 B | 6 | 76.0% | 33.5 ms | 4.2 ms |

Level 6 is kept: it stores 10 to 20 points less on text for a few extra milliseconds
that run off the UI thread, and level 1 saves nothing on attachments. Base64 of
incompressible data keeps 76% (the base64 overhead is recovered, nothing more), which is
why a message with a large attachment is the one that goes `raw_partial`. The 2 MiB
threshold is unchanged from the design. Real mail will compress differently; re-measure
on a real mailbox before treating these ratios as a storage forecast.

Checks (all in the ordinary suite): round trips of plain text, HTML, binary and empty
input; corrupt, truncated and wrongly sized copies return an error and never panic; a
4 MiB copy of zeros cannot expand past a recorded 1 KiB; a message stored through sync
reads back byte for byte and reparses to its stored fields; a 3 MiB message is
`raw_partial` with its parsed fields intact; a headers-only message gets its copy when
the body arrives.

### Attachment files

Files live in `<account>/attachments/objects/<2 hex>/<sha256>`. Publication is temp
file, `fsync`, rename, directory `fsync`, then the row; the file and its first reference
are recorded in one transaction under a per-account gate that eviction and the startup
sweep also take. Memory per attachment is bounded: at most two downloads at once, each
at most 64 MiB, files copied and hashed in 64 KiB chunks.

| Case | How | Result |
| --- | --- | --- |
| Crash and restart, attachments | A child attaches distinct 150 KB files to drafts (a new draft every ten) and prints each acknowledged one; the parent `SIGKILL`s it after 30 | Every acknowledged file listed with its name and size; every visible file hashes to its own name; `tmp/` empty after reopening; no orphan file and no row without a file; every draft queues for sending, which reads every file; `PRAGMA integrity_check` ok |
| Interrupted write | A source that fails halfway; a leftover in `tmp/` | No visible file; the leftover is removed when the account opens |
| Orphan and missing files | A file with no row; a stored file deleted from disk | The orphan is swept; the download is forgotten and fetched again, from the raw copy when there is one |
| Full disk, file store | A read-only `tmp/` stands in for a disk with no room (skipped when the user is not bound by permissions) | The attachment is refused with `AttachmentStorageUnavailable`; no row, no file, draft untouched; the same attachment is accepted once there is room |
| Full disk, database | `PRAGMA max_page_count` at the current size, then a download with a 600 KB incompressible raw copy and an attachment row | Refused whole: no message, raw copy or attachment row; the same write succeeds once space returns |
| Eviction | Three downloads, one kept offline | The least recently used goes first, the kept file stays at any budget; a draft's file and an unsent message's file are never removed; a discarded draft's file goes at once |
| Undo | A draft with a file is queued with a long undo window, then undone | The file is protected meanwhile and comes back on the restored draft |

The disk-full cases use a simulated limit. They show the engine's behavior when a write
fails, not that a real full disk fails the same way.

### Search index rebuild

The rebuild runs as one transaction in 2,000-message chunks and reports progress after
each. Readers keep the old index until commit, and nothing writes while it is half
built (an update would otherwise delete index entries that are not there yet). Tested at
4,500 messages: several progress steps, monotonic, final event, searches correct
afterwards. Not tested: a rebuild that fails midway (the database-full technique above
frees pages the rebuild reuses, so it does not make it fail reliably).

### Not measured

- The 100,000-message gate with raw copies and attachments: database size, import rate
  and read latency with `message_raw` in the file.
- Attachment download or hashing speed on real files, and the memory peak of a 64 MiB
  attachment through the Gmail adapter (base64 text plus decoded bytes).
- Power loss; directory `fsync` behavior across platforms.
- Gmail's handling of large attachments through the JSON endpoints (see
  [decisions](../adr/0013-storage-attachments-and-search.md)).
