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
revision recorded in [the existing assessment](dependency-approvals.md#tauri-frontend-components-and-routing), with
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
the production scaffold. The [production scaffold approval](dependency-approvals.md#production-scaffold-proposal)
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

## Authentication dependency proposal

Approved by the user on 2026-11-17 and adopted; scope, footprint and verification
are recorded in [authentication-dependencies.md](authentication-dependencies.md).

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

2026-11-18. See the [adoption decision](decisions.md#tanstack-query-for-rust-snapshots--2026-11-18).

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
[email engine design](email-engine-design.md).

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

Status: **approved by the user on 2026-11-19: `sha2 =0.11.1`, `flate2 =1.1.11` (pure-Rust backend) and `ammonia =4.2.5`, all in `crates/engine`.** Adoption happens with the work that uses them (storage and attachments, then HTML reading); transitive licenses and advisories are checked with `cargo` before each is committed.

**Adopted 2026-11-19:** `sha2` and `flate2` (attachment store and raw MIME). `Cargo.lock`
gained two lines, the dependency edges of `hotkey-engine`; no package was added, because
`sha2 0.11.1`, `flate2 1.1.11` and the crates they need (`digest`, `block-buffer`,
`crypto-common`, `hybrid-array`, `const-oid`, `cpufeatures`, `crc32fast`, `miniz_oxide`,
`adler2`, `simd-adler32`) were already locked for the desktop. Licenses, read from each
manifest: MIT OR Apache-2.0 for all but `adler2` (0BSD OR MIT OR Apache-2.0),
`miniz_oxide` (MIT OR Zlib OR Apache-2.0) and `simd-adler32` (MIT). flate2 is built with
`default-features = false` and `rust_backend` (`cargo tree -e features` shows only
`miniz_oxide`). **Advisories were not checked:** neither `cargo-audit` nor `cargo-deny`
is installed here and installing one needs its own approval; check the RustSec pages for
the crates above or run `cargo audit` before release. `ammonia =4.2.5` is adopted for derived mail HTML. Registry manifests report MIT/Apache-2.0 for ammonia and MIT/Apache-2.0 for html5ever, markup5ever, web_atoms, string_cache and tendril; MIT for phf and hash helpers; and MPL-2.0 for cssparser and dtoa-short. The latest [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0533) is fixed in 4.2.5. This is a targeted advisory check, not a full dependency audit.
Each can be approved on its own. They serve the
[engine completion plan](engine-completion-plan.md).

- `sha2 =0.11.1` and `flate2 =1.1.11` (pure-Rust backend) in `crates/engine`, both
  scope changes of crates the desktop already compiles:
  [engine-storage-dependencies.md](engine-storage-dependencies.md).
- `ammonia =4.2.5` in `crates/engine`, with about twelve new compiled crates and a
  stated sanitization policy:
  [html-sanitization-dependencies.md](html-sanitization-dependencies.md).

## Phase 2 test feature (tokio `test-util`)

Status: **used 2026-11-19; acknowledged by the user on 2026-11-19.** The dev-dependencies of
`crates/engine` and `crates/gmail` enable `test-util` on the already approved
`tokio =1.54.1`. It adds no package and no entry to `Cargo.lock`; it gives tests the
paused clock used for the request budget and the adapter's retry pauses. It is never
compiled into the application. If you prefer not to enable it, the budget tests would
need an injected clock instead.

## Desktop notifications and launch at login

Status: **proposed, awaiting explicit approval**. Exact Rust-only additions:
`tauri-plugin-notification =2.8.1` and `tauri-plugin-autostart =2.7.0` in desktop
Rust. No dependencies have been installed for these features. Scope, sources,
licenses, maintenance, costs, risks, alternatives and verification are in the
[proposal](desktop-integration-dependencies.md).

## Clipboard guard for copied codes

Status: **approved by the user and implemented 2026-11-24**. The `NSPasteboard` feature on
the already approved `objc2-app-kit =0.3.2`, in a new macOS-only crate with unsafe code
forbidden, plus a direct edge to the locked `objc2-foundation =0.3.2`. No new third-party
crate; the lockfile gained only the workspace member. Alternatives, measured deltas, behavior
and verification are in the [proposal](clipboard-dependencies.md).

## Notification click handling — 2026-11-22

Status: **approved by the user on 2026-11-22 and adopted.** No new crate. Desktop Rust
uses `on_action` of the already approved `tauri-plugin-notification =2.8.1`, which makes
the plugin keep one thread waiting on each shown alert on macOS and Windows so a click
can be reported. Its `notify-rust` and `mac-notification-sys` dependencies were already in
`Cargo.lock`. The earlier code avoided this because those threads can grow without
bound. Alerts are limited to one a minute, and a launch tracks at most 64 on macOS and
Windows because a wait ends only when the alert is handled, dismissed or leaves
Notification Center (see the notification
[decision](decisions.md#notification-content-clicks-and-permission--2026-11-22)). Verification: unit tests for the content, rate limit and click target, plus the
native checks in [development](development.md#desktop-notification-native-checks--2026-11-22).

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

Status: **approved by the user on 2026-11-21 as proposed and adopted.** Exact pins,
scope changes to approved crates, footprint, advisory check and alternatives are in
[glyphs-dependencies.md](glyphs-dependencies.md).

## Sender logo lookups in the desktop crate — 2026-11-21

Status: **approved by the user on 2026-11-21.** `ureq` 3.5.2 with `default-features = false`
and `native-tls`, MIT OR Apache-2.0, is added to `apps/desktop/src-tauri` for the Glyphs
client (see [decisions](decisions.md#sender-logos-in-the-desktop-client--2026-11-21)). It is
the crate, version and TLS feature already approved for the Gmail adapter, authentication,
the updater and Glyphs; only the scope grows. It adds one edge to `Cargo.lock` and no
package. Calls run on the blocking pool with timeouts, a body cap and no redirects.
Alternative: placing the fetcher in `crates/mail`, which already depends on `ureq`, was
declined because a logo lookup does not belong in the mail runtime.

## Dotfiles crate dependencies — 2026-11-20

Status: **approved by the user on 2026-11-20; adopted with `crates/dotfiles`.** The
crate (package `hotkey-dotfiles`) reads and writes the user-editable `config.toml` and
`shortcuts.toml` (see [decisions](decisions.md#user-editable-config-files--2026-11-20)).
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
[UI attribution](../packages/ui/THIRD_PARTY.md). No dependency, tool or service was added;
drag and drop is written in the application rather than taken from a library, and native
menus use Tauri's own menu API.

## shadcn.io Status and Editable — 2026-11-23

The user asked for the shadcn.io `Status` and `Editable` components. They were downloaded from
the shadcn.io registry (it requires a free account token, which was supplied for the download
and is not stored in the repository), vendored in `packages/ui` with only their imports changed,
and their hashes are in [UI attribution](../packages/ui/THIRD_PARTY.md). Their dependencies were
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
recorded in [UI source attribution](../packages/ui/THIRD_PARTY.md).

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

The user approved the four proposals in [imap-dependencies.md](imap-dependencies.md), with
`CONDSTORE` plus flag rescans accepted for the first release.

| Item | Pin | Scope | License |
| --- | --- | --- | --- |
| async-imap | 0.12.0, `runtime-tokio`, no default features | `crates/imap` | MIT OR Apache-2.0 |
| lettre | 0.11.24, `smtp-transport`, `tokio1`, `tokio1-native-tls`, no default features | `crates/smtp` | MIT |
| tokio-native-tls | 0.3.1, no optional features | `crates/imap`, `crates/smtp` | MIT |
| Stalwart | v1.2.0, a test tool only | opt-in local test server | AGPL-3.0 |

Stalwart runs as a separate process, is never linked, vendored or distributed, and is not part
of `bun run verify` or `bun run test`. Upgrades, other features and other crates need separate
approval. Transitive sets are confirmed with `cargo tree` when each crate is first added.

When `crates/imap` was added the user also approved `futures-util =0.3.34` with default
features off, as a direct dependency used only to read `async-imap`'s result streams. It was
already part of `async-imap`'s approved graph. `Cargo.lock` gained `async-imap 0.12.0`,
`imap-proto 0.17.0`, `nom 8.0.0`, `async-channel 1.9.0`, `event-listener 2.5.3`,
`pin-project 1.2.0`, `pin-project-internal 1.2.0`, `pin-utils 0.1.1`, `self_cell 1.3.0` and
`stop-token 0.7.0`, plus `async-compression 0.4.54`, `compression-codecs 0.4.49` and
`compression-core 0.4.34`, which belong to the disabled `compress` feature. No existing version
changed, and `async-std` is not in the crate's tree. `cargo tree` was run on Linux.

## Lyra Kbd component — 2026-11-25

The maintainer asked for toasts to show their keys with the `kbd` component. It is the same
shadcn `base-lyra` source, recorded once in [UI attribution](../packages/ui/THIRD_PARTY.md),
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

## Tiptap composer proposal

2026-11-25. **Approved by the user on 2026-11-26.** For the desktop rich-text
composer, use the following exact pins from the public npm registry, all MIT and sourced
from the [Tiptap v3.35.0 release](https://github.com/ueberdosis/tiptap/releases/tag/v3.35.0).
Scope covers the native prototype and production adoption if the prototype meets
the [composer decision](decisions.md#rich-text-email-composer--2026-11-25).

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
See the [editor comparison](composer-editor-research.md).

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

## Relay foundation and Gmail desktop channel — 2026-11-27

The user explicitly approved tokio-tungstenite 0.30.0 (MIT), futures-util 0.3.34
(MIT OR Apache-2.0) for relay and desktop runtime, jsonwebtoken 12.0.0 (MIT,
RustCrypto backend) for relay Google-token verification, and reuse of the pinned
Tokio, ureq, serde, serde_json and base64 in the relay. Scope and alternatives are
in [the relay design](gmail-relay-design.md#dependency-scope-approved-2026-11-27).
The desktop runtime is `crates/mail`, shared by the desktop and headless host.
Ordinary transitive resolution is included. No host, Google Cloud provisioning,
billing, system-package installation or public deployment is approved here.

Resolved evidence: `Cargo.lock` adds 29 packages. New packages' manifest licenses
are MIT, Apache-2.0/MIT dual variants, or BSD-3-Clause. The extra crypto graph includes
RSA 0.10.0, P-256/P-384 0.14.0 and Ed25519 3.0.0 even though verification accepts
only RS256; jsonwebtoken's backend feature selects that graph. A 2026-11-27 OSV
batch lookup found no published vulnerability matches for those 29 exact versions.
This is a point-in-time advisory lookup, not a full application security audit.
No new native TLS backend or vendored OpenSSL was enabled.
