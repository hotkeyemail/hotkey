# Glyphs dependency proposal

Status: **approved by the user on 2026-11-21 as proposed, and adopted at exactly
these pins.** The lockfile gained 62 packages across all platforms (the estimate below
was 66). Nothing was upgraded. It serves the
[glyphs design](glyphs-design.md) and the
[decision](decisions.md#glyphs-the-sender-icon-server--2026-11-20). Facts were read on
2026-11-20 from crates.io, the RustSec advisory database (shallow clone dated
2026-11-20) and a throwaway project outside the repository on the pinned Rust 1.100.0.

## Adoption notes (2026-11-21)

Adopted at exactly the pins below. Measured on the real lockfile: **62 packages added**
across all platforms and **169 crates** in the macOS compiled graph, as estimated. Two
facts the proposal could not show: `ureq` must be told to use native TLS explicitly (it
defaults to Rustls, which is not compiled in, so every HTTPS fetch failed until a live
run exposed it), and `hickory-resolver`'s system-configuration reader fails on hosts whose
resolvers use scoped link-local addresses, so the server also takes an explicit
`GLYPHS_DNS_SERVERS` list. Neither changes the dependency set.

## Need

Glyphs turns a sender domain into a safe 128×128 PNG. The workspace already has an
async runtime, an HTTPS client, URL and IDNA handling, JSON, an HTML tokenizer and a
PNG codec. It lacks:

1. DNS `TXT` lookups (DMARC and BIMI records); `std` can only resolve addresses.
2. A Public Suffix List, to find the registrable domain.
3. An SVG rasterizer, to turn a validated BIMI logo into pixels.
4. Decoders for ICO, JPEG and WebP site icons, plus resampling, to normalize them.
5. An XML parser to validate SVG against an allowlist before rasterizing it.
6. A constant-time comparison for the ops bearer token.
7. An HTTP server for two small listeners.

Hand-writing a DNS client, an image codec or an SVG renderer is security work this
repository should not do, so the first five come from libraries. HTTP serving and the
cache, rate limiter, metrics, logging and configuration are small enough to write
against crates the workspace already approves.

## Already approved: scope or feature changes only

These are in `Cargo.lock` and already compiled for the desktop. Glyphs declares them
directly; no new package arrives. Each row is a **scope or feature change** to an
approved dependency, which needs the same approval.

| Package | Pin | Glyphs use | Change |
| --- | --- | --- | --- |
| tokio | 1.54.1 | Runtime, listeners, timers, signals | Features `rt-multi-thread`, `net`, `time`, `sync`, `macros`, `io-util` and **`signal`** (graceful shutdown). Tests add the already approved `test-util`. |
| ureq | 3.5.2, `default-features = false`, `native-tls` | Safe outbound fetcher, run on blocking threads under a concurrency cap | **Scope:** `apps/glyphs`. The same crate and TLS feature the Gmail adapter uses. |
| hyper | 1.12.0, `default-features = false` | Public and ops HTTP servers | **Features** `server`, `http1` (no HTTP/2: TLS and h2 live at the proxy). |
| hyper-util | 0.1.21, `default-features = false` | Tokio I/O adapter for hyper | **Feature** `tokio`. |
| http-body-util | 0.1.5 | Response bodies | Direct declaration. |
| serde / serde_json | 1.0.229 (`derive`) / 1.0.154 | Metrics snapshot | Direct declaration. |
| url / idna | 2.5.8 / 1.1.0 | Icon and redirect URLs; domain normalization to ASCII | Direct declaration. |
| html5ever | 0.40.1 | Tokenize the first 256 KiB of a page for `<link>` and `<base>` | **Scope:** now also `apps/glyphs`. Already locked through `ammonia 4.2.5`. |

## Proposed new direct dependencies

All from crates.io, exact pins, `apps/glyphs` only.

| Package | Pin | Features | Role | License |
| --- | --- | --- | --- | --- |
| hickory-resolver | 0.26.3 | `default-features = false`, `tokio`, `system-config` | `TXT` lookups for DMARC and BIMI through the system's resolvers | MIT OR Apache-2.0 |
| psl | 2.1.259 | default | Registrable domain and known-suffix check from an embedded Public Suffix List | MIT/Apache-2.0 |
| resvg | 0.50.0 | `default-features = false` | Rasterize a validated BIMI SVG; no text, system fonts or raster images | Apache-2.0 OR MIT |
| image | 0.25.10 | `default-features = false`, `png`, `ico`, `jpeg`, `webp` | Decode site icons, resample, encode the output PNG | MIT OR Apache-2.0 |
| roxmltree | 0.21.2 | default | Strict XML parse for the SVG Tiny PS allowlist check | MIT OR Apache-2.0 |
| subtle | 2.6.1 | default | Constant-time ops bearer-token comparison | BSD-3-Clause |

`roxmltree` is already a transitive dependency of `resvg`; declaring it directly adds no
package. `subtle` is tiny and is the standard constant-time primitive.

## Footprint

Measured with the pinned toolchain, normal dependencies only, against the current
`Cargo.lock`:

| Target | Crates in the Glyphs graph | New to `Cargo.lock` |
| --- | --- | --- |
| aarch64-apple-darwin | 169 | **46** |
| x86_64-unknown-linux-gnu | 167 | not separately counted |
| x86_64-pc-windows-msvc | 165 | not separately counted |

The lockfile itself gains 66 entries across all platforms, because hickory's
`system-config` feature adds Windows and JNI crates that no macOS or Linux build
compiles. Some optional crates (for example `ring`, listed under `hickory-proto`) are
locked but not compiled on any measured target. The PR re-measures with the real
lockfile.

The 46 new crates on the macOS host, by what brings them in:

| Brought in by | New crates |
| --- | --- |
| `resvg` (16) | `resvg`, `usvg`, `tiny-skia`, `tiny-skia-path`, `kurbo`, `polycool`, `svgtypes`, `simplecss`, `strict-num`, `float-cmp`, `rgb`, `imagesize`, `data-url`, `pico-args`, `arrayref`, `arrayvec` |
| `hickory-resolver` (14) | `hickory-resolver`, `hickory-net`, `hickory-proto`, `moka`, `crossbeam-epoch`, `tagptr`, `uuid`, `prefix-trie`, `data-encoding`, `resolv-conf`, `system-configuration`, `system-configuration-sys`, `core-foundation 0.9.4`, `critical-section` |
| `image` (8) | `image`, `image-webp`, `zune-jpeg`, `zune-core`, `moxcms`, `pxfm`, `byteorder-lite`, `quick-error` |
| `psl` (2) | `psl`, `psl-types` |
| Shared (5) | `bytes`, `pin-project-lite`, `httpdate`, `smallvec`, `roxmltree` |
| `subtle` (1) | `subtle` |

Licenses, read from each crate's manifest, are MIT, Apache-2.0 or BSD-style: a few are
BSD-2/BSD-3 (`arrayref`, `subtle`, `tiny-skia`, `tiny-skia-path`, `moxcms`, `pxfm`),
`byteorder-lite` is `Unlicense OR MIT`, `zune-*` offer `Zlib` as an option, and `moka`
is `(MIT OR Apache-2.0) AND Apache-2.0`. None is copyleft. `resvg` is built without text,
fonts and raster images, so no `fontdb`, `rustybuzz` or `ttf-parser` is compiled.

Costs: roughly 46 crates of extra compile time, an embedded suffix list that goes
stale until a version bump, hickory's own cache (`moka`) that the crate controls, and
OpenSSL on Linux hosts through `ureq`'s `native-tls` (the same requirement the Gmail
adapter already has there). A probe project with all of the above compiled cleanly on
Rust 1.100.0.

## Security and maintenance

- **Advisories:** targeted check, not a full audit (`cargo-audit` is not installed and
  adding it needs its own approval). The RustSec database lists **no advisory affecting
  the pinned versions** of `hickory-resolver`, `hickory-proto`, `hickory-net`, `psl`,
  `resvg`, `usvg`, `tiny-skia`, `image`, `image-webp`, `zune-jpeg`, `moxcms`,
  `roxmltree`, `svgtypes`, `moka`, `subtle`, `ureq`, `hyper`, `hyper-util`, `bytes`,
  `smallvec`, `uuid`, `kurbo`, `data-url`, `imagesize` or `html5ever`; every advisory
  listed for `hickory-*`, `image`, `hyper`, `bytes`, `smallvec` and `tokio` is patched at
  or below the pinned version. Hickory has had many advisories in 2026 (DNS resource
  exhaustion and validation fixes, patched in 0.26.2 and later), so keep it current.
- **Maintenance:** `hickory-resolver` 0.26.3 (2026-09-10), `resvg`/`usvg` 0.50.0
  (2026-11-11), `html5ever` 0.40.1 (2026-09-14), `roxmltree` 0.21.2 (2026-10-24) and
  `psl` 2.1.259 (2026-11-20) are current. `image` 0.25.10 is from 2026-03-10 and
  `subtle` 2.6.1 is from 2024-06-24 (a finished primitive). Maintainer and download
  statistics were not collected for this proposal; inspect them on crates.io before
  accepting.
- **`psl` goes stale:** the list is embedded at build time and the crate republishes
  often. Bumping it is a routine dependency approval, and a stale list only affects
  edge cases (new private suffixes). `publicsuffix`, which loads a list at run time, is
  the alternative.

## Alternatives considered

- **`reqwest` with rustls instead of `ureq`:** a fully async client, but it brings the
  rustls stack (`rustls`, `rustls-webpki`, `rustls-platform-verifier`, `aws-lc-rs`,
  `aws-lc-sys`, `tokio-rustls`, `hyper-rustls` and `untrusted`, about eight crates and a C
  build of `aws-lc`) that the workspace does not have. `ureq` is already approved for
  Gmail, has a resolver seam and per-request redirect control, and its blocking calls
  run on a bounded pool, which the concurrency caps require anyway. `ureq` documents its
  resolver trait as **unversioned** API, so the exact pin matters.
- **`axum` instead of hyper:** nicer routing, but two listeners and four fixed routes do
  not need a framework or its extra crates.
- **A hand-written DNS `TXT` client:** rejected as security-sensitive parsing with
  truncation, TCP fallback and compression pointers; use a maintained resolver.
- **`moka` or `lru` as a direct cache, and `governor` for rate limiting:** the answer
  cache (bounded entries and bytes, single-flight, expiry) and the rate limiter are small
  and tied to the privacy rules, so they are written in the crate over `std` and Tokio
  primitives. `moka` still arrives through `hickory-resolver`.
- **`scraper`/`select` for HTML:** the 256 KiB `<link>` scan only needs a tokenizer, and
  `html5ever` is already locked.
- **`clap` and `tracing`:** configuration is a flat set of validated flags and variables,
  and logging is a closed set of startup, shutdown and fatal lines. Neither needs a crate
  that would encourage free-form fields.
- **`publicsuffix`, `addr` instead of `psl`:** see the maintenance note above.
- **VMC/CMC verification (X.509 and PKI crates):** deliberately out of v1; it can be
  proposed separately without changing the API.

## Verification once approved

- Add the manifest and lockfile changes in the same commit as the code that needs them,
  with `cargo tree` before and after recorded in the PR.
- `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and
  `cargo test --workspace --locked`, then root `bun run verify` and `bun run test`.
- Rust code follows the local Rust skill; no `unsafe` (`unsafe_code = "forbid"`), no
  `unwrap` outside tests, typed errors for recoverable failures.
- Re-check RustSec for the final lockfile before the PR is marked ready.
