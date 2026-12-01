# Dependency approvals

Historical approvals preserve exact versions, scope and source provenance.
Current manifests and lockfiles describe the installed graph; later approved
changes supersede earlier build plans. This record does not authorize upgrades.

## Production scaffold proposal

2026-11-16. Core scaffold and listed production dependencies approved by the user.
The user approved the exact Vite amendment below.

The user selected Tauri for production, a minimal synthetic app with an initial
Rust engine, Rust ownership of application behavior, generated IPC bindings, and
React / shadcn Base UI Lyra / Tailwind / TanStack Router. They approved the
proposed binding pins below. Outstanding M0 checks remain open; selecting a
framework does not mark them passed. The engine and desktop scaffold are implemented; verification results are recorded in development.md.

### Proposed deliverable

A root Cargo workspace with `crates/engine` and `apps/desktop/src-tauri`, using
the existing Rust 1.100.0 toolchain.
The engine has no Tauri dependency. Keep transport DTOs and Specta derives in
the desktop adapter initially; map from engine results instead of exposing
internal state or provider representations. No separate contracts crate yet.

Frontend responsibility folders: `features/inbox`, `components/ui`, and
`generated`. Use strict TypeScript, typed application error results, a dedicated
binding export command, committed generated output and a regeneration drift
check. Root dev launches the production scaffold.

Start with a bounded synthetic inbox page query and plain-text reader, with
selection, keyboard navigation and Inbox/Settings routes. Validate query bounds
and typed error handling. Fixtures are synthetic and volatile; the UI must say
so. This establishes the engine seam without selecting production persistence,
synchronization, sending, or the broader command registry candidate. No HTML
renderer or composer is included in this first deliverable.

### Approved production dependency scope

Existing code cannot supply React rendering, Tauri hosting, component primitives
or generated IPC. Use the exact approved frontend versions below; upgrades
require separate approval.

| Package | Pin | Scope | Declared license |
| --- | --- | --- | --- |
| tauri | 2.12.6 | Desktop Rust runtime | MIT OR Apache-2.0 |
| tauri-build | 2.7.5 | Rust build tooling | MIT OR Apache-2.0 |
| serde | 1.0.229 | Desktop IPC serialization, derive | MIT OR Apache-2.0 |
| tauri-specta | 2.0.0-rc.29 | Command bindings, typescript feature | MIT |
| specta | 2.0.0-rc.28 | Boundary type metadata, derive/function | MIT |
| specta-typescript | 0.0.15 | Binding export | MIT |
| @tauri-apps/api | 2.12.5 | Frontend IPC | MIT OR Apache-2.0 |
| @tauri-apps/cli | 2.12.5 | Local development/build | MIT OR Apache-2.0 |
| react / react-dom | 19.3.1 | Frontend runtime | MIT |
| @base-ui/react | 1.9.0 | Component primitives | MIT |
| @tanstack/react-router | 1.170.46 | Navigation | MIT |
| class-variance-authority | 0.7.1 | Component variants | Apache-2.0 |
| cn | 0.5.2 | Component class utility | MIT |
| lucide-react | 1.73.0 | Icons | ISC |
| tw-animate-css | 1.4.0 | Component transition styles | MIT |
| typescript | 7.0.2 | Type checking | Apache-2.0 |
| @types/react / @types/react-dom | 19.3.0 | Development types | MIT |
| tailwindcss / @tailwindcss/cli | 4.3.5 | CSS build | MIT |
| shadcn | 4.23.0 | Lyra CSS/local component tooling | MIT |

Sources are crates.io and npm registry releases at these exact versions.
Retained shadcn component sources are bounded to the six snapshots and upstream
revision recorded in [the existing assessment](dependency-records.md#tauri-frontend-components-and-routing), with
MIT attribution and explicit review of retained modifications. Adopt only needed
components. Ordinary transitive resolution is included; record the resolved graph.
Use exact direct version requirements and commit Cargo.lock and root bun.lock.

Binding pins were checked against published crates.io metadata: rc.29 requires
Specta exactly rc.28 and accepts specta-typescript 0.0.15. Local compatibility is
verified in the scaffold checks recorded in development.md. Frontend source
provenance remains recorded in the retained UI assessment.
Specta has recent releases but v2 remains prerelease. Other selected projects are
established upstream dependencies; release activity is not a security audit.
Permissive direct licenses appear compatible with the copyleft direction; the
resolved transitive and retained-source review is still required.

Costs include native compilation, additional macro work, registry downloads,
platform CLI/Tailwind binaries, WebView processes, JS runtime/bundle overhead,
and local component maintenance. Inspect installation scripts; retain blocked
hooks unless separately justified. No service, account, bundled Node runtime or
new platform/toolchain installation is proposed. Keep narrowly scoped IPC and
deny external resource loading through the production CSP.
Generated types provide compile-time checking, not runtime trust or permissions.

### Build choice and alternatives

The user selected Vite rather than Bun-only bundling. Bun remains the package
manager and script runner. The exact amendment proposed is `vite@8.3.8`,
`@vitejs/plugin-react@6.3.0`, and `@tanstack/router-plugin@1.169.0`, all MIT,
from npm, development-only. The router plugin declares compatibility with the
approved react-router version; package version numbers need not match.
Use file-based routes and hash history. The alternative is code-defined routes
without the router plugin. Vite brings local HMR, bundling, native Rolldown/CSS
binaries and a development server bound to loopback; no account or hosted service.
Declared Node requirements fit existing Node 24.6.0. Plugin/registry metadata
shows active upstream releases, not a security audit. This adds installation,
transitive supply-chain and local build costs. Verify frozen installation, route
generation, TypeScript, production bundle and Tauri build on the pinned tools;
review resolved licenses/scripts and report compatibility failures without
upgrading tools. The user explicitly approved this exact amendment before installation.
Use existing Turbo for orchestration, with production Cargo checks run once per
workspace. Document direct Cargo and Bun commands. No new test runner is needed.

ts-rs 12.0.1 is the type-only fallback; it would require additional command-wrapper
work. Typeshare serves multi-language clients that this scaffold does not need.
Schemars plus TS generation adds a schema pipeline without a demonstrated need.
rspc's official documentation marks it unmaintained. None is being adopted.

### Acceptance and limits

Run root-workspace Cargo formatting, warnings-as-errors Clippy and locked tests;
frontend type checking, binding drift check and production frontend/macOS bundle
build. Cover meaningful query/error behavior and demonstrate compile-time command
argument/result linkage. Report native interaction checks separately and preserve
unrun M0 gates. No speed, accessibility, clean-machine or HTML safety acceptance
follows from a successful build. No push, publication or release is authorized.

Read the repository Rust skill and relevant detailed rules before implementation.
Update decisions, specification, roadmap and development instructions after final
confirmation, preserving existing user work.

### Provider extensibility clarification

The user explicitly requires multiple providers and extensibility. The engine now
routes application-owned account IDs to heterogeneous account-local sources, with
a minimal capability check. Two synthetic accounts and a distinct test adapter
exercise routing and failure behavior. Provider-specific IDs, authentication and
network synchronization are not part of this initial local-query interface. Its
shape must be revisited with real Gmail/IMAP needs; it is not a stable extension
ABI or a claim that provider independence has been proven.

## Tauri frontend components and routing

2026-11-16. Status: exact dependency/source proposal explicitly approved by the user on 2026-11-16.
This record retains the approved frontend package and source provenance used by
the production scaffold. The [production scaffold approval](dependency-records.md#production-scaffold-proposal)
supersedes the original build plan: production uses Vite, file-based TanStack
routes and hash history. Current manifests and third-party notices record later
approved component/icon changes; this historical approval is not a new dependency
installation instruction.

Use shadcn Base UI Lyra components with source attribution and reviewed local
modifications. App chrome and controls disable text selection; editing fields
and reader content preserve native selection and clipboard behavior. HTML
isolation, keyboard, IME and accessibility remain production acceptance work.

### Exact additions

Versions and declared licenses inspected from npm registry metadata today.
Source for every package is https://registry.npmjs.org/<package>/<version>.

| Package | Version | Scope | License |
| --- | --- | --- | --- |
| react | 19.3.1 | frontend runtime | MIT |
| react-dom | 19.3.1 | frontend renderer | MIT |
| @base-ui/react | 1.9.0 | accessible component primitives | MIT |
| @tanstack/react-router | 1.170.46 | frontend navigation | MIT |
| class-variance-authority | 0.7.1 | shadcn variants | Apache-2.0 |
| cn | 0.5.2 | current shadcn class utility | MIT |
| lucide-react | 1.73.0 | component icons | ISC |
| tw-animate-css | 1.4.0 | component transition styles | MIT |
| @types/react | 19.3.0 | development types | MIT |
| @types/react-dom | 19.3.0 | development types | MIT |
| tailwindcss | 4.3.5 | development CSS compilation | MIT |
| @tailwindcss/cli | 4.3.5 | development CSS CLI | MIT |
| shadcn | 4.23.0 | development CSS exports / pinned local component tooling | MIT |

Approval covers these exact direct additions, ordinary transitives and the bounded
vendored source below. No toolchain upgrade, service or additional direct package
is authorized. Optional Base UI date-fns/timezone peers are unused and not proposed.

Source adoption: MIT shadcn-ui/ui, upstream revision
`e62c9435fff729a175f38983dee73b2cb4f6a069` for Lyra stylesheet and license;
component registry snapshots at
`https://ui.shadcn.com/r/styles/base-lyra/{button,input,textarea,dialog,select,separator}.json`
are pinned by the SHA-256 values recorded below. Registry
output is generated; do not assume it is byte-identical to a raw repository file.
Preserve the upstream MIT notice with the adapted source. Changing a snapshot or
expanding this component list requires a revised proposal if materially different.

### Costs, maintenance and risks

React, Base UI, TanStack Router, Tailwind and shadcn are maintained upstream
projects with active release metadata; release recency is not a security audit.
The proposed permissive licenses appear compatible with the project's direction;
review actual licenses/transitives on resolution. shadcn copies source into this
repo, so maintenance/security fixes require explicit local review rather than an
automatic library update. React/component dependencies expand the privileged UI's
supply chain. Keep email bytes outside that DOM and never render email HTML with
React's dangerous HTML insertion.

Costs: registry downloads, larger JS bundle, React DOM/runtime work, Tailwind's
platform-specific native build tooling/transitives, and extra local build time.
No account/backend/network service or bundled Node runtime is required at runtime.
Existing Node 24.6.0 exceeds Router's declared >=20.19 and shadcn's >=20.18.1;
existing Bun 1.2.20, TypeScript 7.0.2 and Rust remain pinned. Inspect resolved
installation scripts and report unexpected services/licenses. Do not silently
upgrade tools to resolve compatibility failures.

### Verification and interaction requirements

Freeze root bun.lock; run frozen install, TypeScript, focused frontend behavior
tests, existing Rust verification and macOS bundle build. Check navigation/back,
selection identity and stale completions, draft retention on routing, shortcuts,
IME guards, menu/dialog focus entry/return/escape, both sizes and all themes.
Record actual native checks separately; ScreenCaptureKit/VoiceOver/IME and reader
isolation gaps remain open until observed. Record resolved license inventory and
bundle/build changes; no performance winner follows from adopting components.

Disable selection for app chrome, buttons, menus and mailbox rows. Preserve native
text selection, caret, clipboard and editing in input/textarea/contenteditable
and message reader content; keep visible keyboard focus and accessible names.
Implement selection CSS with the approved stack; additional dependencies require approval.

References: https://ui.shadcn.com/docs/installation/manual,
https://ui.shadcn.com/docs/changelog/2025-12-shadcn-create,
https://tanstack.com/router/latest/docs/how-to/install.

### Approved-source candidates (SHA-256 of registry JSON)

```text
button     d4fa1b8055c871576601a95c6993e399db880f62e00e21b7c0c83b9e6190760b
input      23d2a71863af80e17277cdf25f9ebc172e6e286d536a7abd4f01302a13e57cab
textarea   a87a85a89a6dcf7320c6b9d306b1199b8843d5268fd7a53d115d7f7a77b7a9c0
dialog     00d4ee362790ce1340c035f2bfecfb51d754d98e9d28e9f9c4181cd9c110035a
select     79489fdfa0e6918b271cf63197eb055ad0b99a1b4440a05e690083c77cc27028
separator  09f1246300ec76da5a848f25e944b963b67593c65b1ede0b7c0214bc25fe7a19
```

## Account foundation storage — 2026-11-17

Approved by the user on 2026-11-17 and adopted. Exact pins, scope, alternatives
and adoption evidence are in [the account foundation dependency record](../account-foundation.md#storage-foundation).

## Authentication dependency proposal

Approved by the user on 2026-11-17 and adopted; exact scope, footprint and
verification are recorded in [the account foundation dependency record](../account-foundation.md#authentication).

## Refactor dependency proposal

Status: explicitly approved by the user on 2026-11-17; adopted. Scope: complete the approved organization plan
and replace `dev.ts` with Vite-managed CSS, as in the earlier Hotkey repository.

### Tailwind Vite integration

Adopt exact development dependency `@tailwindcss/vite@4.3.5` from
https://github.com/tailwindlabs/tailwindcss (npm registry), replacing desktop
`@tailwindcss/cli@4.3.5`. Existing Tailwind remains at 4.3.5.

Problem: the CLI needs a second watcher plus a custom Bun process supervisor.
Vite's official Tailwind plugin integrates CSS build/HMR into the existing Vite
lifecycle, allowing deletion of `dev.ts` and generated intermediate theme CSS.
The alternative is keeping the CLI with a custom supervisor/plugin, which retains
more maintenance code. Recommend the official plugin.

License: MIT, compatible with current open-source direction. Maintained alongside
Tailwind; exact published metadata confirms Vite 8 compatibility and dependencies
on tailwindcss, @tailwindcss/node and @tailwindcss/oxide 4.3.5, already in the CLI
family. Dependency/build-time execution and platform-specific Oxide/native tooling
remain supply-chain costs; resolved lockfile changes will be inspected. No new
application runtime, account or network service. Network is needed for installation;
ordinary development then runs locally. No build hooks will be enabled implicitly.

Verification: Bun frozen-lockfile install, dependency/lockfile review, Vite production
build, CSS/font/license output, dev HMR request, process lifecycle and native Tauri
build/launch. Preserve current CSP, capability restrictions and approved versions.

Source: https://tailwindcss.com/docs/installation/using-vite and exact npm metadata
https://registry.npmjs.org/@tailwindcss/vite/4.3.5 (read on 2026-11-17).

### Typed shortcut JSON

Declare exact direct Rust dependency `serde_json = "=1.0.154"` in desktop Rust
only, from https://github.com/serde-rs/json / crates.io. This exact version is
already resolved transitively in the current production Cargo.lock.

Problem: Rust currently stores arbitrary strings and delegates schema ownership
to TypeScript. Serde is already approved, but does not parse JSON itself. Typed
Rust settings require JSON parsing/serialization to preserve existing user files.
Alternatives are leaving the contract stringly typed, hand-writing a JSON parser,
or adopting a different storage format with migration costs. Recommend serde_json.

License: MIT OR Apache-2.0, compatible with the current direction. Established,
actively maintained Serde project; published version requires Rust 1.71 (below the
pinned toolchain). It runs in-process with no service/accounts. Declaring the already
resolved package directly should not change its runtime/transitive footprint;
verify rather than assume. Malformed/deep/oversized JSON remains untrusted input:
retain bounded file size, default parser recursion limits, typed validation and
sanitized errors. No new runtime or engine dependency.

Verification: locked Cargo resolution, generated structured Specta payloads,
existing-file compatibility, invalid schema/encoding/size rejection, save/activation
behavior, existing atomic-write/uncertain-commit tests, Cargo fmt/Clippy/tests and
TypeScript contract checks. Preserve existing overrides and storage guarantees.

Source: https://github.com/serde-rs/json and exact crates.io metadata
https://crates.io/api/v1/crates/serde_json/1.0.154 (read on 2026-11-17).

### Resolved adoption

Bun installed one new package, `@tailwindcss/vite@4.3.5`; its Tailwind/node/Oxide
4.3.5 dependencies reuse the approved toolchain family. The desktop CLI dependency
was removed and its unused graph pruned. `bun install --frozen-lockfile` passed;
`bun pm untrusted` reports zero blocked install scripts after the CLI graph removal.
No install hook was enabled. Cargo retains serde_json 1.0.154 and its existing
transitive versions; only the desktop dependency edge is added. No engine dependency,
service or account was introduced.

## macOS window chrome (objc2 / objc2-app-kit)

2026-11-18. Status: approved by the user in the session that asked for a first-launch
window without the macOS traffic-light buttons.

Problem: Tauri 2.12.6 and tao 0.37.2 expose no way to hide the close, minimize and
zoom buttons of an existing window, and changing decorations at runtime drops the
overlay title bar (`set_decorations(true)` rebuilds the style mask without full-size
content). Recreating the window would need a Rust-owned setup state and new commands
for a cosmetic effect.

Adopted: exact direct dependencies `objc2 = "=0.6.5"` and
`objc2-app-kit = "=0.3.2"` (features `std`, `NSWindow`, `NSButton`, `NSControl`,
`NSView`, `NSResponder`), macOS-only, in the new `crates/window-chrome` crate. Both
were already in the lockfile through Tauri/tao/wry at these exact versions, so
resolution added no crate and changed no version; only the new workspace member and
its dependency edges appear in `Cargo.lock`. Licenses match the rest of the graph
(MIT/Apache-2.0/Zlib family); the project is actively maintained
(https://github.com/madsmtm/objc2). No service, account or setup cost.

Safety: the workspace forbids unsafe code, so the one `unsafe` dereference of the
`NSWindow` pointer lives in `crates/window-chrome/src/macos.rs` behind a safe function
that checks the main thread, with a SAFETY note. The crate denies unsafe everywhere
else. Miri does not apply (AppKit FFI); the behavior needs a native check.

Also changed, not a dependency: the existing `tauri` dependency now enables its
`macos-private-api` feature (with `app.macOSPrivateApi` in `tauri.conf.json`). That is
the only way Tauri makes the macOS webview transparent; without it `transparent: true`
is ignored and the window stays opaque. It uses private WebKit API, which can matter
for Mac App Store distribution (see the decision record).

Verification: locked Cargo fmt/Clippy/tests, Specta bindings check, and a manual native
run recorded in the decision record.

## TanStack Query (@tanstack/react-query)

2026-11-18. See the [adoption decision](../decisions.md#tanstack-query-for-rust-snapshots--2026-11-18).

Problem: Rust-backed snapshots (accounts, session preview, inbox pages, stored
shortcuts) were route loader data. Every successful mutation called
`router.invalidate()`, which reloaded unrelated root data and the inbox and
discarded the snapshot the command had already returned. Several screens read
the same snapshots through layout loader data with no shared identity.

Adopted: `@tanstack/react-query` exactly `5.108.0`, desktop runtime only
(`apps/desktop`), from the npm registry. Bun resolved exactly one transitive
package, `@tanstack/query-core@5.108.0`; peers accept React ^18/^19 (React 19.3.1
installed). Both are MIT licensed. No devtools, persistence or Router integration
package, no Rust crate, service, account or native SDK. Costs: frontend bundle and
heap, plus the cache/freshness/invalidation policy documented in `lib/query` and
`lib/mail`. Not measured: the bundle-size delta against the pre-adoption build,
startup time or webview memory.

Verification: root `bun run verify` (Biome, rustfmt, Clippy, Cargo tests, frontend
tests, binding drift, strict TypeScript) and `bun run --cwd apps/desktop frontend`
production build. Native interaction was not re-checked for this change.

## CodeMirror 6 (markdown composer editor)

2026-11-18. Proposed in the markdown composer design review and approved by the
user as option A below.

Problem: the composer was a native `<textarea>`, which cannot style markdown in
place. A textarea with a styled overlay misaligns selection, scrolling and IME
composition, and a document-model editor (ProseMirror, Tiptap, Lexical) would make
its internal tree the source of truth instead of the markdown text.

Adopted: exactly `@codemirror/state` 6.7.6, `@codemirror/view` 6.43.15,
`@codemirror/commands` 6.11.1, `@codemirror/language` 6.13.1,
`@codemirror/lang-markdown` 6.5.2, `@lezer/markdown` 1.8.1 and `@lezer/highlight`
1.2.5, desktop runtime only (`apps/desktop`), from the npm registry. Bun resolved
22 packages in total: these seven plus 15 transitive, all MIT licensed per the
registry metadata (`@codemirror/autocomplete`, `lang-css`, `lang-html`,
`lang-javascript`, `lint`, `streamparser`; `@lezer/common`, `css`, `html`,
`javascript`, `lr`; `@marijn/find-cluster-break`, `crelt`, `style-mod`,
`w3c-keyname`). The lockfile gained exactly that set. No Rust crate, service,
account or native SDK.

Alternatives: option B used `@lezer/markdown` and `@codemirror/language` without
`lang-markdown` (about 13 packages) and would have meant owning list-continuation
and indentation logic. Option A was chosen for the library's tested list handling.
`lang-markdown` depends on `lang-html`, so the HTML, CSS and JavaScript parsers
install and bundle even though the composer never uses them. Option B remains the
fallback if the bundle cost is later judged too high.

Costs and measurements: the production build emits the editor as a separate
493 kB chunk (172 kB gzipped) that loads on first compose; a search of the build
output found `cm-editor` only in that chunk, and `index.html` does not preload it.
Not measured: the bundle-size delta against the pre-adoption build, startup time,
webview memory and the latency of opening the composer for the first time. The
CodeMirror packages' MIT notices are not yet copied into the build the way the
shared UI license is; settle that with the dependency-license check in M0.

Maintenance: the packages share one primary maintainer. The registry call used
returned no release dates, so no maintenance cadence is claimed.

Verification: root `bun run verify` (Biome, rustfmt, Clippy, Cargo tests, frontend
tests, binding drift, strict TypeScript) and `bun run --cwd apps/desktop frontend`
production build. IME, VoiceOver, undo, clipboard and focus behavior in the macOS
webview were not checked; they remain open under the M0 composing gate.

## MIME parsing (mail-parser) and Gmail adapter scope

Approved by the user on 2026-11-18 for build step 3 of the
[email engine design](../engine/README.md).

- **mail-parser =1.0.1 with `full_encoding`**, in `crates/engine`: parses raw
  RFC 5322/MIME from every provider (Gmail `format=RAW`, IMAP bodies). License
  Apache-2.0 OR MIT; released 2026-11-02 by Stalwart Labs; MSRV 1.98 (the pinned
  toolchain is 1.100). It uses SIMD `unsafe` internally; the engine still forbids
  `unsafe` in its own code. Transitive additions, all checked in the registry
  sources: encodify 1.0.2, hashify 0.3.2, simdutf8 0.1.5, multiversion_no_op
  1.0.0 (Apache-2.0 OR MIT), core_detect 1.0.0 (MIT/Apache-2.0) and, through
  `full_encoding`, encoding_rs 0.8.44 ((Apache-2.0 OR MIT) AND BSD-3-Clause) for
  legacy CJK charsets. Alternative considered: mailparse 0.18 (0BSD), slower and
  without threading helpers.
- **Scope only:** the Gmail adapter (`crates/gmail`) reuses the already-approved
  ureq 3.5.2 (native-tls), serde 1.0.229, serde_json 1.0.154 and base64 0.23.1.
  No new crate or version.

Verification: lockfile review, registry license check, and synthetic MIME tests
(plain, encoded headers, multipart, HTML-only, ISO-2022-JP, malformed input).

## Engine storage and HTML sanitization proposals

Status: **approved by the user on 2026-11-19: `sha2 =0.11.1`, `flate2 =1.1.11` (pure-Rust backend) and `ammonia =4.2.5`, all in `crates/engine`.** Both proposals were adopted with the work that uses them; the adoption evidence is below. They serve the [engine completion plan](engine-completion-plan.md).

### Engine storage

Status: **approved and adopted 2026-11-19.** Each proposal was approved on its own
and is recorded here. They serve
[workstream W4](engine-completion-plan.md#w4-storage-completion): compressed
raw MIME with `raw_partial`, and the content-addressed attachment file store described
in the [email engine design](../engine/README.md#message-representation).

Registry facts were read on 2026-11-19 from crates.io, docs.rs and RustSec. Where a
page did not say, this document says "not found" instead of guessing.

#### Proposal 1: SHA-256 for the attachment store (`sha2`, scope change)

**Need.** The attachment store names each file by the hash of its bytes, so identical
attachments share one file, an interrupted write is recognizable, and orphans can be
found by comparing database references with files. This needs one cryptographic hash
available to `crates/engine`.

**Proposal.** Add `sha2 = "=0.11.1"` to `crates/engine`. This is the version and crate
desktop Rust already pins and compiles (PKCE challenge, approved 2026-11-17 in
[the account foundation dependency record](../account-foundation.md#authentication)). It is a **scope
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

#### Proposal 2: raw MIME compression (`flate2`, scope change)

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
    and recorded in [storage.md](../engine/storage.md).
  - Corrupt and truncated blobs return a typed error and never panic or expand past
    `raw_size`.
  - The killed-process and full-disk gate tests extended to compressed rows.
  - `cargo tree -p hotkey-engine` before and after: no new compiled crate.

#### Decisions recorded

1. `sha2 =0.11.1` was approved in `crates/engine` for the attachment store.
2. `flate2 =1.1.11` (pure-Rust backend) was approved in `crates/engine` for raw MIME;
   `zstd` was not chosen.

### HTML sanitization

Status: **approved 2026-11-19 and adopted at exactly 4.2.5.** It serves [workstream W5](engine-completion-plan.md#w5-reading-search-and-organization)
and the [content safety design](../engine/README.md#content-safety): the engine
produces sanitized HTML with remote resources replaced by placeholders, and the
desktop renders it in a sandboxed frame with a strict content security policy as a
second, independent layer.

Registry and advisory facts were read on 2026-11-19 from crates.io, docs.rs, GitHub
and RustSec. Where a page did not say, this document says "not found". Statements
that are inferences are marked.

> Policy update, 2026-11-19: the original policy below is historical. The user
> requested remote images/styles on by default. The renderer now retains CSS and
> HTTPS resource references inside the opaque sandbox, with independent resource
> CSP controls. See the [implementation decision](../decisions.md#desktop-reading-feedback-and-diagnostics-implementation--2026-11-19).
> The sanitizer version and approved dependency graph are unchanged.

#### Need

Mail HTML is hostile input: scripts, event handlers, `javascript:` URLs, tracking
pixels, remote stylesheets, SVG and MathML tricks. Hotkey's rules are to disable email
scripting, block remote images by default and isolate rendering. Writing an HTML
sanitizer is a security project of its own, and the engine has no HTML parser today.

#### Proposal

Add to `crates/engine`:

```toml
ammonia = "=4.2.5"
```

| Fact | Value (read 2026-11-19) |
| --- | --- |
| Version | 4.2.5, released 2026-11-13 |
| License | MIT OR Apache-2.0 |
| MSRV | 1.85 (the toolchain is newer) |
| Repository | `rust-ammonia/ammonia`; owners on docs.rs: Michael Howell and the `rust-ammonia` team |
| Downloads | about 22.4 million total |
| Last commit | 2026-11-13 (the 4.2.5 release merge) |
| Direct dependencies | `html5ever` 0.40, `cssparser` 0.38 (no default features), `maplit` 1.0, `url` 2 |
| Features | none declared |

**Transitive footprint.** `html5ever 0.40.1` and `cssparser 0.38.0` are already in
`Cargo.lock`, but **no crate in the macOS build compiles them today**, so this adds
code to the build. Resolving the locked entries gives about twelve new compiled
crates: `html5ever`, `markup5ever`, `cssparser`, `phf` with `phf_shared`,
`phf_generator`, `phf_codegen` and `phf_macros`, `string_cache` with
`string_cache_codegen`, and `web_atoms`, plus `ammonia` and `maplit`. `url` is already
approved. The list comes from the lockfile and is confirmed with `cargo tree` on
resolution; licenses of the transitive crates were **not** verified here and are
checked from the registry sources as part of approval, as the
[`mail-parser` approval](dependency-records.md#mime-parsing-mail-parser-and-gmail-adapter-scope)
did. The code-generating crates run build scripts, so clean build time grows by an
amount not yet measured.

#### Security record

RustSec lists ten advisories for `ammonia`, six of them in 2026. The four most recent
are all fixed by **4.2.5**, the version proposed:

| Advisory | Date | What it was | Patched in the 4.2 line |
| --- | --- | --- | --- |
| RUSTSEC-2026-0533 | 2026-11-13 | Embedded SVG and MathML: a filter that removes the namespace-switching root can leave a gadget that parses differently and runs script (mutation XSS) | 4.2.5 |
| RUSTSEC-2026-0373 | 2026-10-17 | CSS `url(...)` matched case-sensitively, so `URL(...)` escapes URL filtering; impact stated as tracking pixels | 4.2.4 |
| RUSTSEC-2026-0213 | 2026-07-22 | SVG `animate` and `set`: `to`, `from` and `values` were not sanitized as URLs | 4.1.4 and later |
| RUSTSEC-2026-0193 | 2026-06-30 | MathML `annotation-xml`: namespace-incompatible tags not stripped | 4.1.3 and later |

Each page says applications that do not explicitly allow the affected tags (SVG,
MathML) should not be affected, "since none are allowed by default"; the CSS issues
concern `style` attributes, which ammonia drops by default. **That is the basis of the
policy below.** The pages give no severity and no workaround. The changelog also
records that 4.2.2 "was accidentally released with an incomplete fix": a sign of how
subtle this code is, and of why upgrades must be quick and routine. Security fixes
are supported for the 3.3, 4.1 and 4.2 lines only. Affected versions are not a field
on the advisory pages; reading them as "anything below the patched line" is an
inference.

#### Policy this proposal assumes

1. **Defaults, plus nothing that the advisories involved.** Use ammonia's default tag
   and attribute allowlists. Never allow `svg`, `math` or any animation element. The
   defaults documented on docs.rs do not allow `svg`, `math`, `style`, `script`,
   `form` or `iframe`, and remove the contents of `script` and `style` elements.
2. **No `style` attributes at first.** The default drops them (not on the default
   attribute lists). Mail will render plainer than in Gmail: newsletters that rely
   on inline styling lose layout. Allowing a vetted set of properties through
   `filter_style_properties` is possible later and is a separate decision, because the
   2026 CSS advisories sit exactly there.
3. **Remote images are not blocked by ammonia's defaults.** `img` is allowed with `src`,
   and `http` and `https` are in the default URL schemes. The engine must rewrite
   `img src` through ammonia's `attribute_filter` callback to a placeholder and keep
   the original URL where the explicit load-remote-content action can restore it
   (`srcset`, `background` and `<link>` are not allowed by default). `cid:` and
   `data:` are not in the default schemes, so inline images need engine handling
   before sanitization. The callback's exact signature was not verified; it is
   confirmed against the pinned version.
4. **Never store sanitized HTML.** Derive it on demand from the stored message each
   time it is shown, so upgrading `ammonia` fixes mail that arrived earlier. The raw
   message is preserved (see the [compression proposal](#engine-storage-and-html-sanitization-proposals)).
5. **A second layer that does not depend on the sanitizer.** The desktop renders in a
   sandboxed frame without scripts and with a content security policy that denies
   network access, so a sanitizer bypass still cannot run script or fetch remote
   content. That layer is part of the isolation evidence the roadmap requires.

#### Alternatives

| Option | Assessment |
| --- | --- |
| `lol_html` 3.0.3 (BSD-3-Clause, Cloudflare) | A streaming HTML rewriter with a CSS-selector API; its README describes rewriting, not an allowlist. A sanitizer would be written on top of it, which means owning the policy that ammonia already provides. Not preferred. |
| `html5ever` directly, with a hand-written allowlist serializer | Smallest dependency set, but the 2026 advisories are namespace and serialization mistakes of exactly the kind a new implementation would repeat. Rejected. |
| Sanitizing in the webview (a JavaScript library) | Puts the security boundary in the same process that renders the app, and contradicts the design where the engine owns sanitization. Rejected. |
| Plain-text rendering only | Safe, but not a mail client people will accept for HTML mail. May remain the fallback when a message has a usable `text/plain` part. |

#### Maintenance and update process

`ammonia` has one primary maintainer and a small team, ships often (several releases in
October and November 2026), and fixes security issues quickly. The risk is not
neglect but that a new bypass class appears again. So:

- Pin the exact version and check RustSec's `ammonia` page and the changelog on every
  update and every release.
- Treat an `ammonia` security release as a priority update, ahead of other work.
- Whether to adopt an advisory-checking tool in CI is a separate approval and is not
  proposed here.

#### Verification

- A regression test for each advisory above, built from the advisory's description
  (SVG `foreignObject` and MathML integration points, uppercase `URL(`, `set` and
  `animate` with `javascript:` targets, `annotation-xml`), asserting the output has no
  script-capable or remote-loading content.
- An adversarial corpus of mXSS and filter-evasion payloads and malformed HTML, run
  through the engine's sanitize function.
- Tests that the configuration is the policy above: no `svg`, `math`, `style`,
  `script`, `form`, `iframe`, `style` attributes or `javascript:`, `data:` and `cid:`
  URLs in the output; remote `img` sources replaced by the placeholder and restorable.
- A property that sanitizing twice gives the same result.
- Desktop isolation evidence: the frame cannot run script or reach the network even
  with a deliberately weakened sanitizer. This stays open under M0 until recorded.
- `cargo tree -p hotkey-engine` before and after: only the crates listed above are
  added; record the clean-build time change.

#### Decisions recorded

1. `ammonia =4.2.5` was approved in `crates/engine` with its transitive additions.
2. The policy is the default allowlist, no SVG or MathML, no `style` attributes at
   first (plainer rendering for newsletters), remote images replaced by a restorable
   placeholder, and sanitized output derived on demand and never stored.
3. An `ammonia` security release is a priority update.

## Phase 2 test feature (tokio `test-util`)

Status: **used 2026-11-19; acknowledged by the user on 2026-11-19.** The dev-dependencies of
`crates/engine` and `crates/gmail` enable `test-util` on the already approved
`tokio =1.54.1`. It adds no package and no entry to `Cargo.lock`; it gives tests the
paused clock used for the request budget and the adapter's retry pauses. It is never
compiled into the application. If you prefer not to enable it, the budget tests would
need an injected clock instead.

## Desktop notifications and launch at login

Status: approved by the user and installed 2026-11-19. This is the native integration
scope from the next desktop feature request.

Resolved lockfile delta: 19 packages were added and none upgraded or removed
(auto-launch 0.6.0, cfg_aliases 0.2.2, dirs 6.0.0, mac-notification-sys 0.6.15,
nix 0.31.4, notify-rust 4.19.0, objc2-security 0.3.2, objc2-service-management
0.3.2, os_info 3.15.0, smappservice-rs 0.1.3, tauri-plugin 2.7.3, the two
plugins, tauri-winrt-notification 0.8.1, windows-registry 0.6.1, zbus 6.3.0 with
its macros and utils, zruntime 0.2.3). Every added license is MIT, Apache-2.0,
Zlib or a dual of these.

### Exact additions and ownership

Add only these direct Rust dependencies to `apps/desktop/src-tauri/Cargo.toml`:

| Dependency | Exact version | Source | License |
| --- | --- | --- | --- |
| tauri-plugin-notification | =2.8.1 | [crates.io metadata](https://crates.io/api/v1/crates/tauri-plugin-notification/2.8.1) | MIT OR Apache-2.0 |
| tauri-plugin-autostart | =2.7.0 | [crates.io metadata](https://crates.io/api/v1/crates/tauri-plugin-autostart/2.7.0) | MIT OR Apache-2.0 |

Both are maintained in the official open-source
[Tauri plugins workspace](https://github.com/tauri-apps/plugins-workspace).
Registry metadata checked on 2026-11-19 reports Rust 1.90 minimum for both,
notification released 2026-11-10 and autostart released 2026-10-01. These fit the
pinned Rust 1.100 and Tauri 2.12.6. Release dates are maintenance evidence, not
security audits. No npm plugin, hosted service, Hotkey account or engine dependency
is proposed. Rust owns OS permission/state and persistence; the UI uses generated,
typed IPC rather than granting email content access to plugin commands.

### Concrete behavior

- **Notifications:** opt-in native incoming-mail alerts while Hotkey is running,
  including in the background. Request OS permission only on explicit enable;
  show denied/unavailable states without claiming success. Default previews reveal
  no sender, subject or body. Exclude first-sync/history imports and own outgoing
  messages, and persist deduplication checkpoints across restart. Notification
  delivery is separate from Gmail relay hints and does not require a relay.
  Confirm macOS notification-click callback support before promising navigation
  into a conversation; the official plugin's documented action-event examples
  are platform-specific. Alerts while the app is quit are outside this scope.
- **Launch at login:** off by default. Use the plugin's macOS LaunchAgent mode,
  start the ordinary window at login and read the actual OS registration when
  displaying the setting. A failed enable/disable must not be acknowledged as
  successful. Reconcile moved/missing application paths and test an installed
  `.app`, not just `tauri dev`. No always-running background helper is proposed.

### Costs, risks and alternatives

The notification plugin declares `notify-rust ^4.18` for desktop platforms,
`serde_repr`, `time`, `rand`, `log`, `url`, Serde, Tauri and its build-time plugin
helper; Linux additionally uses `zbus ^5`. Autostart adds `auto-launch ^0.6` with
Serde, Tauri and its plugin build helper. Native notification and startup code
expand the OS/FFI and build-time supply chain. Exact transitive resolution,
licenses, advisories and lockfile delta must be reviewed after approval and before
adoption; metadata alone does not establish compatibility of every transitive.
Do not silently upgrade existing approved dependencies to satisfy resolution.

Costs are additional compiled code, OS permission prompts and a user login entry;
there is no metered runtime cost or required network service. Installation needs
registry access; ordinary operation is local apart from existing mail sync.
Tests must isolate login registration and restore only the entry they created.

Alternatives: write AppKit/UserNotifications and LaunchAgent wrappers locally,
which avoids these plugins but creates ongoing platform, callback, permission and
FFI maintenance; or retain polling without OS alerts and manual application launch.
Prefer the official plugins for this bounded integration. Use the existing
Gmail polling worker as the source of new-mail events; the relay remains optional.

### Verification before completion

Review the resolved graph and licenses; run root `bun run verify`, binding drift,
production frontend and native bundle builds. Fake OS adapters cover permission
rejection, failed registration, deduplication, initial backfill, restart and stale
notifications. Opt-in native checks cover permission grant/denial, notification
privacy, background delivery, actual login registration, moved app recovery and
click navigation if supported. Do not alter the maintainer's login registration
or send test notifications without an explicit test action.

Primary integration references: [notifications](https://v2.tauri.app/plugin/notification/)
and [autostart](https://v2.tauri.app/plugin/autostart/).

## Clipboard guard for copied codes

Status: **approved by the user and implemented 2026-11-24** with a 60-second delay. The
recommendation below was adopted unchanged apart from the points under "As built". Registry
metadata and lockfile deltas were measured on 2026-11-24 in a throwaway change that was
reverted; the real change matches them.

### As built

- New macOS-only workspace crate `crates/clipboard` (`hotkey-clipboard`) with the workspace's
  `forbid(unsafe_code)` inherited. The calls compile as safe functions, as predicted.
- Direct dependencies: `objc2-app-kit =0.3.2` (features `std`, `NSPasteboard`) and
  `objc2-foundation =0.3.2` (features `std`, `NSString`), both already locked at these exact
  versions, plus the pinned `tokio =1.54.1` (`rt`, `time`). The lockfile gained only the new
  workspace member and its edges.
- `ClipboardGuard` takes a `Pasteboard` trait so the ordinary suite uses a fake one with paused
  time. The desktop registers one guard, exposes `copy_sensitive_text`, and releases it on
  `RunEvent::Exit`, which covers every way the app quits.
- Every pasteboard operation runs on the main thread, one at a time, and the compare-and-clear
  is a single main-thread task. That serializes a copy's write against a clear: a copy made
  while a clear is queued changes the count first, so the clear finds it changed and leaves it.
  A `Pasteboard` implementation must make `clear_if_unchanged` atomic with respect to
  `write_text`; the main-thread wrapper provides that. The guard's lock only orders copies and
  their registration, so overlapping copies cannot register in the opposite order and cancel the
  clear of the code actually on the clipboard.
- The delayed clear does not hold that lock while it waits for the main thread, so quitting
  never waits for a clear in flight. A copy that is itself mid-hop at the instant of quitting can
  delay the quit until that hop is cancelled (two seconds if it has not started) or finishes.
- The ownership token is the change count `clearContents` returns when Hotkey takes the
  pasteboard, not a re-read after the write, so another app copying in between cannot hand
  Hotkey its count. Native tests on a private pasteboard (never the real clipboard) confirm
  that writing after `clearContents` leaves the count unchanged, that another owner changes
  it, and that each write gets its own token.
- **Known limit:** AppKit has no atomic compare-and-clear, so a copy made by another app in
  the instant between the change-counter check and the clear is cleared too. Hotkey's own
  copies cannot hit this window; another app's can. The window is two calls apart, and the cost
  is one lost copy.
- **Main thread.** Apple does not document `NSPasteboard`'s thread safety, and reports (a
  WebKit bug, a 2026 write-up quoting Apple) say it is not safe off the main thread. Every
  pasteboard call therefore runs on the main thread: `MainThreadPasteboard` wraps the system
  pasteboard and hops through an injected `MainThread`, which the desktop implements with Tauri's
  `run_on_main_thread`. A call already on the main thread runs inline, so the clear at quit
  cannot wait on itself. A hop that has not started after two seconds is cancelled before it
  runs, so a stuck or late main thread never performs a write the guard already reported as
  failed. A hop that has already started is waited for without a deadline, so a completed write
  keeps its clear registration; if the native call itself hung, the guard's lock would be held
  for as long. Without a main thread a write fails and nothing is cleared.
- The check and the clear are one call, `clear_if_unchanged`, which reports "unavailable"
  separately from "the clipboard changed". The delayed clear retries an unavailable clipboard
  five times, two seconds apart, then gives up and leaves the code, since clearing blindly could
  erase someone else's copy.
- **Native evidence, on private pasteboards only** (never the real clipboard): the system
  pasteboard behind the full guard clears after the delay, leaves another app's later copy alone,
  clears at once on release, and survives 160 copies from 8 threads at once with no crash and
  nothing left behind. These run in the ordinary suite on macOS.
- **Not built:** the concealed-item marker. Declaring a second pasteboard type needs the unsafe
  `declareTypes:owner:`, which is a separate decision. Until then clipboard managers may record
  the code.
- **Verified in the running debug app** (`bun run dev`, on the real clipboard, 2026-11-25): Copy
  code on a real Spanish access-code email put the code on the clipboard; it was still there at
  30 seconds and gone at 66; a text copied by hand during the wait was still there afterwards;
  and quitting right after a copy left the clipboard empty. This exercised the main-thread hop
  inside Tauri's event loop.
- **Not yet verified:** the same run on an installed release `.app`, and which clipboard managers
  would honor a concealed marker, which is not built.

### Need

The [2026-11-24 decision](../decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24)
says a copied verification code is cleared from the clipboard after a short time. The webview
clipboard API can write but cannot clear later, and the repository rules forbid a UI timer. The
clear has to be Rust-owned, lifecycle-bound work that clears only while the clipboard still
holds the code, so a later copy by the person is never erased. Rust has no clipboard access
today.

### Recommendation: AppKit pasteboard through the approved `objc2-app-kit`

No new crate. Enable the `NSPasteboard` feature on the existing exact dependency and use it
from a new macOS-only workspace crate with unsafe code forbidden.

| Dependency | Exact version | Change | License |
| --- | --- | --- | --- |
| objc2-app-kit | =0.3.2 | add feature `NSPasteboard` | Zlib OR Apache-2.0 OR MIT |
| objc2 | =0.6.5 | none | MIT |
| objc2-foundation | 0.3.2 (locked, transitive) | the features `NSPasteboard` implies: NSArray, NSData, NSDictionary, NSError, NSFileWrapper, NSSet, NSString, NSURL | MIT |

- Both crates are already pinned and approved for [window chrome](dependency-records.md#macos-window-chrome-objc2--objc2-app-kit),
  maintained at <https://github.com/madsmtm/objc2> (objc2 0.6.5 released 2026-10-05).
  Registry metadata is maintenance evidence, not a security audit.
- **Lockfile delta: none.** `cargo metadata` resolves with the feature enabled and no package
  added, removed or upgraded.
- The calls needed (`generalPasteboard`, `changeCount`, `clearContents`, `setString:forType:`)
  are safe functions in these bindings, so the new crate can `forbid(unsafe_code)` and needs no
  SAFETY argument or Miri run. The compiler confirms this once it exists.

### Behavior

- A `copy_sensitive_text` command writes the text as plain text and records the pasteboard's
  integer `changeCount` after the write. It never reads the clipboard's contents, so a person's
  other clipboard data is not read.
- One guard task per app: it waits the clear delay, then clears only if `changeCount` is still
  the recorded value. A newer guarded copy replaces and cancels the previous task. Quitting
  clears at once if the count is unchanged, through the existing quit flush. Waiting is
  lifecycle-owned async work in Rust with cancellation and shutdown, not a UI timer.
- The default delay is proposed at 60 seconds, a product choice for you to confirm.
- The item is also marked with the community "concealed" pasteboard type so clipboard
  managers that honor it skip the code. This is best effort: which apps honor it is unverified,
  and the type may need the unsafe `declareTypes:owner:` call, which would make that part a
  separate, audited decision.
- A crash or force quit leaves the code on the clipboard until something replaces it.
- The webview's `navigator.clipboard` write in `copyCode` is replaced by this command.

### Costs and limits

- macOS only, matching the current bundle target. Windows or Linux would need a separate
  implementation and a new proposal (`arboard` is the likely candidate).
- Adds the pasteboard bindings and the Foundation features above to compile time. No runtime
  service, account, permission prompt or setup step.
- Tests use a fake pasteboard behind a small trait, with paused Tokio time, and run in the
  ordinary suite without touching the real clipboard.

### Alternatives measured

| Option | Version | Lockfile delta | Why not |
| --- | --- | --- | --- |
| `arboard`, default features off | 3.7.0, MIT OR Apache-2.0, released 2026-10-15 | +6 packages (arboard, clipboard-win, error-code, gethostname, x11rb, x11rb-protocol); only arboard compiles on macOS | Cross-platform, but no change counter, so clearing "only if unchanged" means reading the clipboard text and comparing, and the same text copied again would be cleared. No macOS concealed marker (history exclusion exists on Windows only) |
| `tauri-plugin-clipboard-manager` | 2.5.0 stable (3.0.0-alpha.3 exists), Apache-2.0 OR MIT, released 2026-10-14 | +30 packages (image, TIFF, Wayland and graph crates through arboard) | Largest delta, and it adds a webview-callable clipboard surface to an email client |
| `clipboard-rs` | 0.3.5, MIT | not measured | No change counter found; smaller adoption than the others |
| Keep the webview API | none | none | Cannot clear later without a UI timer |
| Shell out to `pbcopy` | none | none | Spawns a process with the code in its input; not acceptable |

### Verification after approval

- Locked fmt, Clippy, tests and the bindings check; a lockfile diff that shows no package change.
- A native run on an installed `.app`: the copy lands, a later copy by the person is not
  cleared, quitting clears, and the concealed marker is or is not honored by the clipboard
  managers installed on the test machine. Record which.
- Confirm the pasteboard calls are safe from the thread that runs the guard, or run them on the
  main thread.

## Notification click handling — 2026-11-22

Status: **approved by the user on 2026-11-22 and adopted.** No new crate. Desktop Rust
uses `on_action` of the already approved `tauri-plugin-notification =2.8.1`, which makes
the plugin keep one thread waiting on each shown alert on macOS and Windows so a click
can be reported. Its `notify-rust` and `mac-notification-sys` dependencies were already in
`Cargo.lock`. The earlier code avoided this because those threads can grow without
bound. Alerts are limited to one a minute, and a launch tracks at most 64 on macOS and
Windows because a wait ends only when the alert is handled, dismissed or leaves
Notification Center (see the notification
[decision](../decisions.md#notification-content-clicks-and-permission--2026-11-22)). Verification: unit tests for the content, rate limit and click target, plus the
native checks in [development](../development.md#desktop-notification-native-checks--2026-11-22).

## shadcn tooltip and collapsible — 2026-11-20

Status: **approved by the user on 2026-11-20 and adopted.** The user asked for the
sidebar layouts to use registry components through the shadcn CLI instead of
hand-written primitives. Scope is two Base Lyra registry snapshots from
`https://ui.shadcn.com/r/styles/base-lyra/`, added with the already approved
`shadcn 4.23.0` (`bunx --no-install shadcn add tooltip collapsible`):

```text
tooltip      865ab7806455ec56117ad293470b8fb5ef0c767c0f4abbee11efc2fd1683f193
collapsible  804c4f88bd8babb75cc04aa4c5c394334358fc0765240b13ff2e9544017a9da1
```

Neither declares a package beyond the approved `@base-ui/react 1.9.0` and `cn 0.5.2`, so
no dependency or lockfile entry is added. Both are MIT, copied into `packages/ui` and
adapted to its folder layout and relative `cn` import. `packages/ui/components.json`
records the CLI configuration; `shadcn init` cannot detect a framework in the source-only
package, so the file was written by hand. Verification: `bun run verify`.

## Updater service — 2026-11-21

Status: **explicitly approved by the user in the update-server grilling and final
shared-understanding confirmation; adopted in `apps/updater` only.** No desktop
updater plugin is installed by this scope.

| Crate | Exact version | Features | License |
| --- | --- | --- | --- |
| axum | 0.8.9 | defaults off; `http1`, `tokio` | MIT |
| semver | 1.0.28 | defaults | MIT OR Apache-2.0 |
| serde | 1.0.229 | `derive` | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | defaults | MIT OR Apache-2.0 |
| tokio | 1.54.1 | defaults off; `rt-multi-thread`, `macros`, `net`, `signal`, `sync`, `time` | MIT |
| ureq | 3.5.2 | defaults off; `native-tls` | MIT OR Apache-2.0 |
| base64 | 0.23.1 | defaults | MIT OR Apache-2.0 |
| url | 2.5.8 | defaults | MIT OR Apache-2.0 |

Sources: exact crates.io releases and their cached registry manifests. Axum's
upstream [changelog](https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md)
and ureq's [3.5.2 documentation](https://docs.rs/ureq/3.5.2/ureq/)
were inspected; release activity/documentation is not a security audit.

Need: HTTP serving, async scheduling/shutdown, bounded JSON decoding/serialization,
semver nightly ordering, HTTPS manifest polling, signature shape decoding and
structured URL validation. Alternatives considered: tiny_http for synchronous
serving, push/local manifest delivery without a client (contradicts agreed polling),
and custom protocol/version/JSON code (more maintenance and parsing risk). Axum
fits the existing Tokio runtime. Explicit serde_json serialization avoids enabling
Axum's JSON feature. No new service, account, tool, database or vendored code.

Resolution added exactly axum 0.8.9, axum-core 0.5.6 (MIT), matchit 0.8.4
(MIT AND BSD-3-Clause), and httpdate 1.0.3 (MIT OR Apache-2.0), checked in cached
registry manifests. Existing versions are unchanged; Cargo.lock records new
service dependency edges, Hyper's httpdate edge and Tokio's signal-hook-registry
edge. Other direct crates already existed in the workspace. Matchit is exactly
pinned by Axum. Ordinary transitive resolution is included in the approved scope.

Costs: compile time, Tokio tasks/HTTP connection memory and a broader server
attack surface; ureq is blocking and runs as one sequential worker off request
threads. Linux native TLS needs system OpenSSL development/runtime packages and
certificate roots; macOS uses its native TLS implementation. The server explicitly
selects `TlsProvider::NativeTls`; compiling the feature alone is insufficient.
ureq's enabled root configuration does not establish an OS-root-store guarantee.
No gzip/ureq-JSON features, rustls default backend or install hook is enabled here.

Targeted advisory review on 2026-11-21: RustSec repository crate directories had
no entries for axum, matchit, httpdate, ureq or semver. axum-core's
[RUSTSEC-2022-0055](https://rustsec.org/advisories/RUSTSEC-2022-0055.html)
is fixed by the selected 0.5.6. Linux's existing locked openssl 0.10.82 exceeds
the patched versions for RUSTSEC-2026-0463 and RUSTSEC-2026-0473 through 0479
(highest patch floor 0.10.80). This is a targeted check, **not a full dependency
or system OpenSSL audit**; cargo-audit/cargo-deny are not installed and no tool was
installed. Repeat a full resolved-graph/system-library audit before production.

Verification: locked Cargo tests/Clippy, root `bun run verify`, synthetic manifest
and request-policy tests, loopback HTTP, poll recovery/cancellation and diff review.
Actual results and native/live skips belong in development.md. No public deployment
or Apple signing/notarization acceptance follows from these checks.

## Glyphs sender icon server — 2026-11-20

Status: **approved by the user on 2026-11-21 as proposed, and adopted at exactly
these pins.** The lockfile gained 62 packages across all platforms (the estimate below
was 66). Nothing was upgraded. It serves the
[glyphs design](../services/glyphs.md) and the
[decision](../decisions.md#glyphs-the-sender-icon-server--2026-11-20). Facts were read on
2026-11-20 from crates.io, the RustSec advisory database (shallow clone dated
2026-11-20) and a throwaway project outside the repository on the pinned Rust 1.100.0.

### Adoption notes (2026-11-21)

Adopted at exactly the pins below. Measured on the real lockfile: **62 packages added**
across all platforms and **169 crates** in the macOS compiled graph, as estimated. Two
facts the proposal could not show: `ureq` must be told to use native TLS explicitly (it
defaults to Rustls, which is not compiled in, so every HTTPS fetch failed until a live
run exposed it), and `hickory-resolver`'s system-configuration reader fails on hosts whose
resolvers use scoped link-local addresses, so the server also takes an explicit
`GLYPHS_DNS_SERVERS` list. Neither changes the dependency set.

### Need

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

### Already approved: scope or feature changes only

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

### Proposed new direct dependencies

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

### Footprint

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

### Security and maintenance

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

### Alternatives considered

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

### Verification once approved

- Add the manifest and lockfile changes in the same commit as the code that needs them,
  with `cargo tree` before and after recorded in the PR.
- `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and
  `cargo test --workspace --locked`, then root `bun run verify` and `bun run test`.
- Rust code follows the local Rust skill; no `unsafe` (`unsafe_code = "forbid"`), no
  `unwrap` outside tests, typed errors for recoverable failures.
- Re-check RustSec for the final lockfile before the PR is marked ready.

## Sender logo lookups in the desktop crate — 2026-11-21

Status: **approved by the user on 2026-11-21.** `ureq` 3.5.2 with `default-features = false`
and `native-tls`, MIT OR Apache-2.0, is added to `apps/desktop/src-tauri` for the Glyphs
client (see [decisions](../decisions.md#sender-logos-in-the-desktop-client--2026-11-21)). It is
the crate, version and TLS feature already approved for the Gmail adapter, authentication,
the updater and Glyphs; only the scope grows. It adds one edge to `Cargo.lock` and no
package. Calls run on the blocking pool with timeouts, a body cap and no redirects.
Alternative: placing the fetcher in `crates/mail`, which already depends on `ureq`, was
declined because a logo lookup does not belong in the mail runtime.

## Dotfiles crate dependencies — 2026-11-20

Status: **approved by the user on 2026-11-20; adopted with `crates/dotfiles`.** The
crate (package `hotkey-dotfiles`) reads and writes the user-editable `config.toml` and
`shortcuts.toml` (see [decisions](../decisions.md#user-editable-config-files--2026-11-20)).
It has no Tauri and no Tokio dependency. Scope:

| Dependency | Version, source | License | Use |
| --- | --- | --- | --- |
| `toml_edit` | `=0.25.19`, crates.io, features `parse`, `display`, `serde` | MIT OR Apache-2.0 | Parse the files, patch changed values in place so comments survive, find unknown keys |
| `serde` | `=1.0.229` | MIT OR Apache-2.0 | The schemas; the version desktop Rust already uses |
| `serde_json` | `=1.0.154` | MIT OR Apache-2.0 | `state.json`; the version desktop Rust already uses |
| `specta` | `=2.0.0-rc.28`, optional feature `specta`, off by default | MIT | Derives the schema types' generated TypeScript; the desktop app enables it |

`toml_edit 0.25.19` is already in `Cargo.lock` through Tauri's build tooling, so it adds
no new source to fetch. Adopting it added no package to `Cargo.lock`: `toml_edit`
gained three edges to packages already locked (`serde_core`, `serde_spanned 1.1.3` and
`toml_writer`), and the lockfile gained the `hotkey-dotfiles` entry. The serde and
specta entries are the versions already approved for desktop Rust, so they add no
lockfile entry. Alternatives: `toml` alone (its serializer drops comments, which defeats keeping
a person's file), a hand-written TOML editor (more risk than a maintained crate), and
mirrored transport types in the desktop adapter (about seventeen preference fields plus
the nested shortcut maps, with a drift risk). Verification: `cargo tree -p
hotkey-dotfiles` shows no Tauri or Tokio, the lockfile diff is reviewed, and the
workspace checks pass.

## Desktop updater — 2026-11-22

Status: **explicitly approved by the user in this desktop updater thread** after
reviewing the exact proposal. Rust-only `tauri-plugin-updater =2.14.1` from
crates.io, defaults disabled, `native-tls` enabled. MIT OR Apache-2.0, maintained
in Tauri's plugins workspace. No JS guest package, process plugin, paid service,
account, signing secret or tool installation. Published requirements accept
Tauri 2.12.6 and Rust 1.100; compilation is checked against these pins.

Resolution adds nine packages and upgrades none: filetime 0.2.30, hyper-tls 0.6.0,
minisign-verify 0.3.0, objc2-osa-kit 0.3.2, osakit 0.3.1, tar 0.4.46,
tauri-plugin-updater 2.14.1, tokio-native-tls 0.3.1 and xattr 1.7.0. Cached
manifests report MIT/Apache-2.0 alternatives, except minisign-verify and
tokio-native-tls (MIT) and objc2-osa-kit (Zlib OR Apache-2.0 OR MIT).
Existing reqwest gains native TLS edges. Archive extraction, signature parsing,
networking and macOS replacement increase the privileged attack surface and
compile/runtime costs; downloads are bounded and retained only in session memory.
No plugin guest permissions are granted. The alternative was owning cryptographic
verification and platform replacement ourselves, with substantially more security
maintenance, or deferring functional updates.

Upstream [changelog](https://tauri.app/release/updater/all-versions/) was inspected:
this version includes canonical signature validation and macOS failed-install
recovery changes. This is **not a full advisory audit**. No audit tool was
installed. Verify the full resolved graph and native update behavior before
production distribution. See development.md for actual checks and skips.


## Account and folder icons — 2026-11-23

Twenty-eight further SVGs from the already approved Remix Icon v4.6.0 source were vendored as
`packages/ui` components (folder, folder-open, folder-add, user-add, user-unfollow, grip and
twenty account icons). Their upstream paths and SHA-256 hashes are in
[UI attribution](../../packages/ui/THIRD_PARTY.md). No dependency, tool or service was added;
drag and drop is written in the application rather than taken from a library, and native
menus use Tauri's own menu API.

## shadcn.io Status and Editable — 2026-11-23

The user asked for the shadcn.io `Status` and `Editable` components. They were downloaded from
the shadcn.io registry (it requires a free account token, which was supplied for the download
and is not stored in the repository), vendored in `packages/ui` with only their imports changed,
and their hashes are in [UI attribution](../../packages/ui/THIRD_PARTY.md). Their dependencies were
added with exact versions:

| Package | Version | Used by | License |
| --- | --- | --- | --- |
| @ark-ui/react | 5.40.1 | Editable (inline name editing) | MIT |
| tailwind-variants | 4.0.2 | Status (the state dot) | MIT |

`@ark-ui/react` brings its state-machine packages (about 80 transitive packages in total); a full
advisory audit of that graph has not been run. Alternatives considered: a local inline editor
and a local dot, which would have added no dependency. Verification: `bun install --frozen-lockfile`
and `bun run verify`. The shadcn `popover` and `dropdown-menu` came from the already approved
base-lyra registry through the pinned shadcn 4.23.0 CLI.

On 2026-11-23 the maintainer approved refreshing Button, Input and Label from their current
base-lyra registry snapshots and adding the base-lyra Checkbox. All four use only the already
approved Base UI, class-variance-authority and `cn` stack; no package was added. Snapshot hashes are
recorded in [UI source attribution](../../packages/ui/THIRD_PARTY.md).

## Notification sound — 2026-11-24

The user supplied `freesoundeffects-notification-291236.mp3` for macOS alerts. macOS only plays
`.aiff`, `.wav` or `.caf` notification sounds, so it was converted with the system tool and
vendored as `apps/desktop/src-tauri/sounds/new-mail.caf` (1.1 s, 193 KB, SHA-256
`45be16e375f5dc581bf804bd47d2b8a2f6cc63177867030588ffc786c76dd31a`):

```text
afconvert -f caff -d LEI16 freesoundeffects-notification-291236.mp3 new-mail.caf
```

No dependency or tool was added. The user states the file is licensed under the Pixabay
Content License: free commercial use and no attribution, but the sound may not be sold or
distributed on its own, free or paid, so it ships only inside the app bundle.
The source page was not recorded; keep its URL with the release notes.

## IMAP/SMTP adapter — 2026-11-24

Status: **approved by the user on 2026-11-24 (Proposals 1 to 4), with `CONDSTORE`
plus flag rescans accepted for the first release.** `crates/imap` was added with
`async-imap`, `tokio-native-tls` and the user-approved `futures-util =0.3.34`
(default features off, already part of `async-imap`'s graph). The SMTP crate and the
Stalwart harness follow their slices. They serve the
[IMAP/SMTP adapter plan](../engine/imap-provider.md).

Registry facts were read on 2026-11-24 from crates.io, GitHub and the projects' own
documents. Where a source did not say, this document says "not verified". The
proposal as reviewed follows.

### Proposal 1: IMAP client (`async-imap`)

**Need.** `crates/imap` must speak IMAP over a TLS stream we open: `LIST` with
special-use, `SELECT` with `CONDSTORE`, `UID FETCH` of headers and raw bodies,
`UID MOVE`/`COPY`/`STORE`/`UID EXPUNGE`, `APPEND`, `IDLE` and `STATUS`.

**Proposal.** `async-imap = "=0.12.0"` with `default-features = false` and
`features = ["runtime-tokio"]`, in `crates/imap` only.

- **License:** MIT OR Apache-2.0. Released 2026-09-30; MSRV 1.88; edition 2024.
- **Maintenance:** repository `async-email/async-imap`, last push 2026-04-24, 31 open
  issues, not archived, declares `actively-developed`. About 2.4 million downloads.
- **Covers:** `select_condstore`, `uid_fetch`, `uid_mv`, `uid_expunge`, `idle`, and
  the `compress`, `quota` and `id` extensions.
- **Does not cover:** `QRESYNC`/`ENABLE` and `NOTIFY` were not found in the client.
  Sync would use `CONDSTORE` (`CHANGEDSINCE` and `MODSEQ`) with flag rescans where it is
  missing, which the plan already allows. `QRESYNC` and `NOTIFY` would need either an
  upstream contribution or raw commands through the client. **Decided:** `CONDSTORE`
  plus rescans is enough for the release. `QRESYNC` and `NOTIFY` can follow by an
  upstream contribution or raw commands.
- **Transitive crates (from its manifest):** `imap-proto 0.17`, `nom 8`, `base64`,
  `bytes`, `chrono`, `futures-util`, `async-channel`, `stop-token`, `self_cell`,
  `pin-project`, `thiserror 1`, `log`, `tokio`. The exact new set is confirmed with
  `cargo tree -p hotkey-imap` after the change; `async-std` must not appear.
- **TLS:** the crate takes a stream, so TLS stays ours (Proposal 3).
- **Alternative A: `imap-next 0.3.4`** (MIT OR Apache-2.0, MSRV 1.85, released
  2026-02-18) over `imap-codec`. A sans-IO design with a `ext_condstore_qresync`
  feature, so it fits `QRESYNC` better and is easy to cancel, but we would write the
  session layer, and the codec's current line (`2.0.0-alpha.10`, 2026-11-02) is an
  alpha. Choose it if `QRESYNC` is required.
- **Alternative B: a hand-written parser.** Rejected: protocol parsing is a security
  surface we should not own.
- **Verification.** Fake-server transcript tests, the Stalwart harness (Proposal 4),
  cancellation tests that drop in-flight commands, `cargo tree` and `cargo deny` if the
  repository runs it.

### Proposal 2: SMTP client (`lettre`)

**Need.** Submit a message over SMTP with `STARTTLS` or implicit TLS and `PLAIN`/`LOGIN`
authentication, reporting ambiguous outcomes separately from rejection.

**Proposal.** `lettre = "=0.11.24"` with `default-features = false` and the
`smtp-transport`, `tokio1` and `tokio1-native-tls` features, in `crates/smtp` only. We
supply the finished RFC 5322 bytes and the envelope. The `builder` feature stays off,
so the engine keeps building messages.

- **License:** MIT. Released 2026-11-17; MSRV 1.85; about 25 million downloads.
- **Alternative: `mail-send 0.7.0`** (Stalwart Labs, 2026-11-01). Smaller, async-first,
  but far less used. Before the SMTP slice, read how each reports a timeout after
  `DATA`, which is the case the send contract cares about; approval covers `lettre`.
- **Not verified:** the exact transitive set, and whether `tokio1-native-tls` pulls
  `tokio-native-tls`, already in the graph. Confirm with `cargo tree -e features`.
- **Verification.** Outcome-mapping tests (rejected, temporary, timeout after `DATA`)
  against a fake server and against Stalwart.

### Proposal 3: TLS (`tokio-native-tls`, scope change)

**Need.** TLS for both clients, with certificate validation always on and a typed
failure for each cause.

**Proposal.** `tokio-native-tls = "=0.3.1"` from crates.io, with no optional features
(`vendored` and `alpn` stay off), in `crates/imap` and `crates/smtp`. It is the version the
lockfile already holds, compiled for the current HTTP stack (`reqwest` through
`native-tls 0.2.18`, so macOS Security framework and the system trust store). Adding it
to those crates is a **scope change**, not a new crate. Confirm the unchanged feature set
with `cargo tree -e features` after the change.

- **Why not `rustls`:** it is not in the lockfile, so it would add a TLS stack and a
  second trust-store path (`rustls-platform-verifier` or `webpki-roots`) for no gain on
  macOS. Revisit if Linux or Windows builds need it.
- **Trade-off, decided 2026-11-25:** `native-tls` gives no typed certificate cause, so
  expired, wrong-host and untrusted-root failures share one untrusted-connection error.
  All of them still refuse the connection. The maintainer chose to keep `native-tls` for
  now instead of switching to `rustls`; revisit when the account-setup error messages are
  designed. This replaces the typed-cause requirement in **Need**.
- **Verification.** Tests against Stalwart with a wrong host name and an untrusted private
  root, plus the `STARTTLS`-stripping downgrade test. An expired certificate is not tested
  yet.

### Proposal 4: Stalwart as a local test server (tool, not a dependency)

**Need.** The spec requires a Gmail test account for live checks "until a local IMAP
server is supported". A local server lets the adapter's integration tests run without any
account and exercise `UIDVALIDITY` changes, `CONDSTORE`, `MOVE` and `STARTTLS`.

**Proposal.** Stalwart `v1.2.0` (published 2026-11-23, pinned by release tag or image
digest), started by an opt-in script into a temporary directory, never part of
`bun run verify` or `bun run test`.

- **License:** AGPL-3.0 for the open-source edition. We run it as a separate process for
  tests only. It is not linked, vendored, distributed or modified, so the application's
  license is unaffected. The AGPL's obligations would apply only if we modified it and
  offered it as a network service. License review before public source distribution
  should still list it.
- **Written in Rust**; documents IMAP4rev1/rev2, SMTP and many extensions. **Verified
  2026-11-24 against the v1.2.0 Linux build:** after login it advertises `IDLE`,
  `UIDPLUS`, `MOVE`, `CONDSTORE`, `QRESYNC`, `SPECIAL-USE`, `LIST-STATUS`, `ESEARCH`,
  `UIDONLY` and `METADATA`, and not `NOTIFY`. Cases it cannot cover (`NOTIFY`, servers
  without `MOVE` or `UIDPLUS`) use recorded transcripts.
- **Setup cost:** a binary or container download; no accounts. The harness
  provisions it through its JMAP management API with a recovery administrator, a test
  domain and account, a generated test certificate and extra `STARTTLS` listeners,
  then restarts it so the listeners take effect.
- **Alternative: Dovecot** (more extension coverage, C, MIT/LGPL mix). Kept as the
  second server if Stalwart lacks a needed extension.
- **Verification.** The shared behavior suite and the IMAP-specific cases pass against
  Stalwart; CI runs them only when the server is available.

### What approval covers

Approving a proposal authorizes the exact crate, version and features as written.
Upgrades, other features and other crates need separate approval. On approval, record
the outcome in this record.

## Lyra Kbd component — 2026-11-25

The maintainer asked for toasts to show their keys with the `kbd` component. It is the same
shadcn `base-lyra` source, recorded once in [UI attribution](../../packages/ui/THIRD_PARTY.md),
and adds no package.

## Release preview CI — 2026-11-26

The user approved GitHub Actions on the hosted Ubuntu 24.04 runner for the
read-only PR changelog check and release preview. The job uses these MIT-licensed
upstream actions:

- [actions/checkout v6.0.2](https://github.com/actions/checkout/tree/de0fac2e4500dabe0009e67214ff5f5447ce83dd)
  at `de0fac2e4500dabe0009e67214ff5f5447ce83dd`.
- [oven-sh/setup-bun v2.1.2](https://github.com/oven-sh/setup-bun/tree/3d267786b128fe76c2f16a390aa2448b815359f3)
  at `3d267786b128fe76c2f16a390aa2448b815359f3`, installing Bun 1.2.20.

The hosted job consumes runner minutes and executes the pinned actions and Bun
distribution. It checks out the PR commit without persisting the read-only
checkout token. The same checks and preview run locally with Bun and Git.
Signing, building and publishing are outside this approval.

## Convention checks CI — 2026-11-26

The user requested CI that enforces commit and PR conventions. The read-only
Conventions workflow reuses the actions, pins, runner and Bun version listed under
[Release preview CI](#release-preview-ci--2026-11-26) and adds no package or
action. It costs one short hosted job per PR push or title and description edit,
and checks out without persisting the token. The same checks run locally with Bun
and Git.

## On-device extraction — proposal

Status: **proposal, awaiting approval.** Nothing here is built or added. It follows the
[2026-11-24 decision](../decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24),
and it follows the user's request that extraction use Apple's native APIs so it works in many
languages. Apple API facts below come from memory and must be checked against Apple's
documentation before approval.

### Need

The plain-code extractors read English, Spanish, Catalan, Italian, French and German. Dates in
other languages, relative phrases ("el próximo martes") and meaning ("this is an invitation")
need language support the app cannot hand-write.

### Two layers, approved separately

**1. `NSDataDetector` (Foundation).** Finds dates, links, phone numbers and addresses in text
for the user's locales. No model, no download, no setting, available on every supported macOS.
It adds no crate beyond `objc2-foundation`, already approved for the
[clipboard guard](#clipboard-guard-for-copied-codes), with further feature flags. Their exact names are
not yet known: `objc2-foundation` 0.3.2 has no `NSDataDetector` feature, so they are read from
the crate's manifest when the dependency is proposed for approval. Calls are safe in `objc2`, so the
crate keeps `forbid(unsafe_code)`. It gives dates: it does not give meaning, so "Remind me" is
offered for a found date and nothing more.

**2. Apple's on-device model (Foundation Models).** Reads a message and names an intent and a
phrase (invitation, deadline, receipt) in the languages the model supports. Apple documents an
unsupported-language error, so a message in another language gets no suggestion. Its API is Swift-only, so it needs a
small Swift package behind a C interface, built by `build.rs` only when the SDK has the
framework and replaced by a stub otherwise. Unsafe code stays in that one crate with each
invariant documented and checked by a platform test. It needs macOS 26 or later and Apple
Intelligence enabled, so it is never the only path for a feature.

### Scope and cost

| Item | Version/source | Scope | License |
| --- | --- | --- | --- |
| `objc2-foundation` extra features | `=0.3.2`, already locked | new macOS-only crate `crates/detect` | MIT |
| Swift package and C shim | written in this repository | `crates/model`, built only with a macOS 26 SDK | repository license |

No third-party crate or vendored code is added. Build cost: the Swift step needs Xcode's
toolchain with the macOS 26 SDK on the machines that build it; other builds use the stub.
Runtime cost is local: the system model runs on device, one request at a time, cancelled when
the selection moves, with a two-second budget. Message text never leaves the device and never
reaches logs.

### Alternatives

- A Rust date parser crate: English-centric, grows with every language, a new dependency.
- A bundled open model: large download, a new inference stack, not Apple's system model.
- A cloud model: rejected by the decision, message text would leave the device.

### Verification

Layer 1 is tested with synthetic messages in each supported language and a fixed clock. Layer 2
is tested through the stub in ordinary runs and, where the OS provides it, with an opt-in
platform check, with the working indicator and the setting that turns it off.

### Decision needed

Approve layer 1 now (it unlocks "Remind me at <date>" in every language) and decide whether to
start layer 2 after reminders ship.

## Tiptap composer proposal

2026-11-25. **Approved by the user on 2026-11-26.** For the desktop rich-text
composer, use the following exact pins from the public npm registry, all MIT and sourced
from the [Tiptap v3.35.0 release](https://github.com/ueberdosis/tiptap/releases/tag/v3.35.0).
Scope covers the native prototype and production adoption if the prototype meets
the [composer decision](../decisions.md#rich-text-email-composer--2026-11-25).

| Desktop dependency | Pin | Purpose |
| --- | --- | --- |
| `@tiptap/core` | `3.35.0` | Editor API and extension commands |
| `@tiptap/react` | `3.35.0` | Bind the editor to the React composer |
| `@tiptap/pm` | `3.35.0` | Matching ProseMirror peer and editing primitives |
| `@tiptap/starter-kit` | `3.35.0` | Configure the agreed blocks, marks, input rules and history |
| `@tiptap/suggestion` | `3.35.0` | Slash trigger and active suggestion lifecycle |
| `@tiptap/extension-bubble-menu` | `3.35.0` | Anchor selection formatting controls |

Tiptap is maintained upstream and uses ProseMirror for editing. Lexical would
also need Hotkey-owned menus and shortcut integration. Direct ProseMirror
would give more control over defaults and require assembling more editor
behavior. CodeMirror remains suitable for the existing Markdown source editor.
See the [editor comparison](../composer-editor-research.md).

The packages run locally in the desktop webview through the existing Bun and
Vite pipeline. The proposal covers open-source editor packages. Hosted services,
paid extensions and the beta Markdown extension are outside this scope. Expect
a larger editor dependency graph, conversion code for Hotkey's draft format and
native regression checks when upgrading. Measure production chunk size and
first-open, typing and paste latency against the existing editor.

Registry metadata shows matching Tiptap peers, the ProseMirror module set, Floating
UI for suggestions and menu positioning, and React helpers including
`use-sync-external-store` and `fast-equals`. StarterKit pulls in some extensions
even when disabled, so inspect the resolved lockfile and shipped bundle separately.
Before adoption review the resolved licenses, advisories and lifecycle scripts,
retain required upstream notices and verify clean setup. Allowlist the enabled
document schema and URL schemes, and exercise pasted HTML and message excerpts
with remote resources in synthetic native fixtures. Run workspace verification
and the native keyboard, IME, clipboard and accessibility checks before shipping.

## Composer tables, images and color

2026-11-26. **Approved by the user on 2026-11-26** for the desktop composer, from the
public npm registry, MIT, from the
[Tiptap v3.35.0 release](https://github.com/ueberdosis/tiptap/releases/tag/v3.35.0).

| Desktop dependency | Pin | Purpose |
| --- | --- | --- |
| `@tiptap/extension-text-style` | `3.35.0` | Text and background color |
| `@tiptap/extension-table` | `3.35.0` | Table schema and editing commands |
| `@tiptap/extension-image` | `3.35.0` | Image node |
| `@tiptap/extension-text-align` | `3.35.0` | Paragraph and heading alignment |

Each depends only on Tiptap peers already present, adds no service or setup, and no
lockfile entry beyond itself. `bun audit` reports no advisory for them. With them and
the new controls the lazily loaded editor chunk grew from 453 kB to 515 kB (142 kB to
160 kB gzipped), which crosses Vite's 500 kB size warning.

## Console proposal — 2026-11-30

**Approved by the user on 2026-11-30.** For `infra/console`, the internal console described in the
[console design](../services/console.md). Scope is the console package and a local
metrics store. Pins are the current registry versions on this date.

| Dependency | Pin | Source and license | Purpose |
| --- | --- | --- | --- |
| `@tanstack/react-start` | `1.170.0` | npm, MIT | Server-rendered app and server functions, beside the TanStack Router the desktop already uses |
| `better-auth` | `1.7.29` | npm, MIT | Accounts, sessions and two-factor authentication |
| `drizzle-orm` | `0.45.4` | npm, Apache-2.0 | Typed queries on `bun:sqlite` |
| `drizzle-kit` | `0.31.11` | npm, MIT | Migrations; development only |
| VictoriaMetrics | `v1.157.0` | GitHub release binary, Apache-2.0 | Metrics store with OTLP ingest |

`better-auth` 1.7.29 peers `drizzle-orm` `^0.45.2` and `drizzle-kit` `>=0.31.4`, which these
pins satisfy. `bun:sqlite` ships with Bun and adds no package.

- **Setup and runtime.** Bun runs the console. VictoriaMetrics is one binary, started from a
  local Compose file for development; it needs no other service.
- **Risks.** TanStack Start, Better Auth and Drizzle move quickly and have large transitive
  graphs; inspect the resolved lockfile, licenses and lifecycle scripts at M0, and review
  advisories before approval. Running Start under Bun with `bun:sqlite` is unproven and is
  the first M0 task. VictoriaMetrics does not check bearer tokens, so the ingest edge needs
  `vmauth` (same project and license, a second binary) or the proxy.
- **Alternatives.** Prometheus scraping, ClickHouse and SQLite-held metrics were weighed and
  rejected in the [console decision](../decisions.md#hotkey-console--2026-11-30). Lucia,
  Auth.js and hand-written auth would each take more work than Better Auth for two-factor
  and invites.
- **Not proposed here.** The charting library and the relay and updater OTLP exporters (the
  OpenTelemetry crates approved for Glyphs, extended to them). Each gets its own proposal
  with its milestone.
- **`vmauth` v1.157.0.** Approved by the user on 2026-12-01 for the console's OTLP ingest
  edge. It is the Apache-2.0 reverse proxy from the same release as VictoriaMetrics, run as
  a second container from the official image beside it. It accepts one bearer token from
  the environment and forwards only `POST /opentelemetry/v1/metrics`; every other path is
  refused. Per-service tokens would be further users in its configuration. A local
  check with the pinned images rejected requests without the token and every other path.
- **Verification at adoption.** Clean install under the pinned Bun, `bun audit`, a
  license check of the resolved graph, and the Start-on-Bun spike.


## Console container image — 2026-12-01

**Approved by the user on 2026-12-01.** `oven/bun:1.2.20-slim` from Docker Hub, digest
`sha256:7973404796c472ffeb7c4d7a7790db116eaa8cafa0160473dbb03820e7a95b8c`, for building and
running `infra/console` only.

- **Source and license.** Published by Bun's maintainers for amd64 and arm64. Bun is MIT and
  bundles components under other open-source licenses; the Debian packages keep their own.
- **Maintenance and security.** It matches the repository's Bun pin. The tag was last
  published in August 2025, so the pinned digest gets no OS fixes until it is updated. The
  dependency scan does not cover images.
- **Cost.** About 68 MB compressed, built on the deployment host. No hosted service.
- **Alternatives.** The Alpine variant uses musl, installing Bun on Debian adds an install
  step to maintain, and running on the host needs no image.
- **Verification.** The console CI builds the image and runs the
  [smoke test](../../infra/console/smoke.sh).

## Console charts — 2026-11-30

Approved for the shadcn Base Lyra chart in `@hotkey/ui`. Recharts 3.11.3
and its React-matched react-is 19.3.1 peer are pinned from npm under MIT.
The console loads the chart chunk on service pages. Rendering is local and
uses the shared chart color tokens. The dependency graph includes Redux
Toolkit and D3 modules through victory-vendor, so upgrades require lockfile
and bundle review. The previous CSS bars avoided this runtime cost. Verify
with a frozen install, type checks, and the console production build.

## Status page proposal — 2026-12-01

**Approved by the user on 2026-12-01.** For `infra/status`, the public status page described in the
[status design](../services/status.md). Scope is that package and its Cloudflare deployment.
Pins are the registry versions on this date.

| Dependency | Pin | Source and license | Purpose |
| --- | --- | --- | --- |
| `@tanstack/react-start` | `1.170.0` | npm, MIT | Already approved for the console; this extends its scope to `infra/status` |
| `wrangler` | `4.169.1` | npm, MIT OR Apache-2.0 | Local Workers and D1 emulation, migrations and `wrangler deploy` |
| `@cloudflare/vite-plugin` | `1.70.2` | npm, MIT | Builds the TanStack Start app for Workers; peers `vite` `^8` and `wrangler` `^4.168.0`, which these pins satisfy |
| `@cloudflare/workers-types` | `5.20261129.1` | npm, MIT OR Apache-2.0 | Types for Workers, D1 and the Cache API; peer of `wrangler` |

Vite 8.3.8 and Tailwind 4 are already pinned by the console. `wrangler` and the plugin bring
`workerd` (a native binary) and Miniflare as transitive dependencies. `wrangler` 4.170.0 was
published today; 4.169.1 is two days old and meets the plugin's peer range.

- **Services.** Cloudflare Workers with a cron trigger, D1, and the Workers Cache API. These
  are hosted and closed source; the [decision](../decisions.md#public-status-page--2026-12-01)
  records the exception. The free plan's limits on cron invocations, D1 rows and Worker CPU
  time are not yet checked against a one-minute cadence and must be before the first deploy.
- **Setup and runtime.** `wrangler dev` runs the Worker and a local D1 with no account. A
  deployment needs a Cloudflare account, a D1 database and an API token held as a CI secret.
- **Risks.** Cloudflare tooling releases almost daily, and `workerd` is a native download
  whose lifecycle scripts and licenses must be inspected in the resolved lockfile at scaffold
  time. TanStack Start on Workers is unproven in this repository and is the first scaffold task.
  Vendor lock-in is limited to the storage adapter and the entry point.
- **Alternatives.** A VPS-hosted page would go down with the host it watches. UptimeFlare as a
  fork brings KV-only storage and its own frontend. Vitest with `@cloudflare/vitest-pool-workers`
  adds a runner and a second test setup beside `bun test`. A hosted status service gives up
  control and `@hotkey/ui`.
- **Not proposed.** Any OpenStatus registry code, Radix, `lucide-react` or `date-fns`.
- **Verification.** A frozen install, type checks, the production build and a local
  `wrangler dev` run at scaffold time, plus review of the lockfile, licenses, lifecycle scripts
  and advisories.
