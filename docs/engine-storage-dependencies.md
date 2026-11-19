# Engine storage dependency proposals

Status: **proposed 2026-11-19, awaiting approval. Nothing in this document has been
added to any manifest.** Each proposal can be approved or declined on its own. They
serve [workstream W4](engine-completion-plan.md#w4-storage-completion): compressed raw
MIME with `raw_partial`, and the content-addressed attachment file store described in
the [email engine design](email-engine-design.md#message-representation).

Registry facts were read on 2026-11-19 from crates.io, docs.rs and RustSec. Where a
page did not say, this document says "not found" instead of guessing.

## Proposal 1: SHA-256 for the attachment store (`sha2`, scope change)

**Need.** The attachment store names each file by the hash of its bytes, so identical
attachments share one file, an interrupted write is recognizable, and orphans can be
found by comparing database references with files. This needs one cryptographic hash
available to `crates/engine`.

**Proposal.** Add `sha2 = "=0.11.1"` to `crates/engine`. This is the version and crate
desktop Rust already pins and compiles (PKCE challenge, approved 2026-11-17 in
[authentication-dependencies.md](authentication-dependencies.md)). It is a **scope
change**, like moving Tokio and SQLx into the engine, not a new crate.

- **License:** MIT OR Apache-2.0 (as recorded for the desktop approval).
- **Transitive risk:** none new expected. The crates `sha2 0.11.1` needs are already in
  the compiled desktop graph. Confirm with `cargo tree -p hotkey-engine` after the
  change: the set of compiled crates must not grow beyond `sha2` itself.
- **Security:** SHA-256 is used for identity and integrity, not secrecy. Collisions
  are not a practical concern for local files.
- **Setup and runtime cost:** no setup. Cost is a hash pass over each attachment as it
  is stored, which is bounded by the download itself. Speed on the maintainer's Mac is
  to be measured; hardware acceleration on Apple Silicon is expected but not verified
  here.
- **Alternatives.** `blake3`: faster, but a new crate and graph for a cost that the
  network download already dominates. Reusing `sha2 0.10.9` already present through
  `sqlx-core`: it is a transitive dependency of SQLx and not a version this project
  controls. Hashing only the size and a prefix: not collision safe, rejected.
- **Verification.** Known-answer tests, large-file streaming without loading the whole
  file, and the attachment store's crash tests (an interrupted write leaves no file
  that hashes wrongly).

## Proposal 2: raw MIME compression (`flate2`, scope change)

**Need.** The design stores raw MIME compressed, for messages under a size threshold
(about 2 MB, to be set from measurement), so that reparsing and export are possible.
Mail text compresses well and a hundred thousand messages is the working size.
The design named `zstd` as an example only.

**Proposal.** Add to `crates/engine`:

```toml
flate2 = { version = "=1.1.11", default-features = false, features = ["rust_backend"] }
```

`flate2 1.1.11` is already in the compiled desktop graph (through `png`, itself pulled
by Tauri's icon handling) with the same pure-Rust `miniz_oxide 0.9.1` backend, so this
is a **scope change**, not a new crate. The exact feature set is confirmed with
`cargo tree -e features` after the change.

- **License:** MIT OR Apache-2.0. Released 2026-11-06; MSRV 1.67.0 (the toolchain is
  newer); repository `rust-lang/flate2-rs`.
- **Pure Rust:** the default backend is `miniz_oxide`, with no C compiler needed. C
  zlib backends exist only behind optional features that this proposal does not enable.
- **Security:** RustSec's package page for `flate2` returned 404 on 2026-11-19, which
  I read as no advisories listed; I did not check `miniz_oxide`'s separately.
  Decompression must be bounded: the engine writes a `raw_size` beside each compressed
  blob and refuses to expand beyond it, so a corrupted or tampered database cannot
  exhaust memory.
- **Cost:** deflate compresses less than zstd. The engine compresses once on store and
  decompresses rarely (reparse, export), so speed matters less than avoiding a native
  dependency. The real ratio on mail is **not measured here**; the verification below
  measures it before the threshold is chosen.
- **Alternatives, from the registry on 2026-11-19:**

| Crate | Facts | Assessment |
| --- | --- | --- |
| `zstd` 0.14.4 (BSD-3-Clause) | Binding to the C libzstd library. Three RustSec advisories dated 2026-10-26, among them uninitialized memory exposed by a decoder on a corrupt frame. Whether the default build bundles C source was not found. | Better ratio, but adds a native build and an FFI boundary that the core crates would have to isolate; recent memory-safety advisories. Keep as the fallback if deflate's measured ratio is not enough. |
| `lz4_flex` 0.14.2 (MIT) | Pure Rust, `safe-encode` and `safe-decode` on by default. RustSec lists a HIGH advisory (2026-03-17) for decompressing invalid data leaking uninitialized memory. | Fast but weaker ratio than deflate for text, and a recent high-severity decode advisory. Not preferred. |
| `ruzstd` 0.9.1 (MIT) | Described as a decoder only, with no encoder in its manifest. A HIGH decompression-bomb advisory dated 2026-10-13. | Cannot compress; rejected. |

- **Verification.**
  - Round-trip tests across plain text, HTML newsletters, multipart with base64
    attachments and malformed input.
  - A synthetic corpus run recording compression ratio and time at deflate levels 1 and
    6 for messages up to the 2 MB threshold; the threshold and level are chosen from it
    and recorded in [storage-design.md](storage-design.md).
  - Corrupt and truncated blobs return a typed error and never panic or expand past
    `raw_size`.
  - The killed-process and full-disk gate tests extended to compressed rows.
  - `cargo tree -p hotkey-engine` before and after: no new compiled crate.

## Decisions requested

1. Approve `sha2 =0.11.1` in `crates/engine` for the attachment store, or name another
   hash.
2. Approve `flate2 =1.1.11` (pure-Rust backend) in `crates/engine` for raw MIME, or
   prefer `zstd` and accept the native dependency and FFI isolation work.
