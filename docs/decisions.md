# Decision record

## Official desktop updates — 2026-11-22

The user's settled release design supersedes the 2026-11-21 update policy where
it differs: plain MAJOR.MINOR.PATCH from 0.1.0, one stable/nightly sequence,
72-hour nightly eligibility checked daily, stable promotion of the exact tested
signed nightly artifact, and a self-signed macOS identity subject to a real
signing/Keychain/update spike. Versioning and pipeline work belong to other
threads. No distribution acceptance or Apple notarization is claimed here.

The desktop embeds `https://update.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}`,
a public updater key in official builds. The update channel is installation-owned
state.json data, defaults to stable and persists across artifact promotion.
Debug, unsupported-platform and source builds without public build inputs never
contact that endpoint. Runtime preferences cannot change the trust root or endpoint. Channel changes
are serialized with update operations, persist before acknowledgment, and discard
the previous offer and downloaded bytes.
`hotkey-dotfiles` owns `automaticUpdateDownloads`, default true, in config.toml.
Desktop Rust maps that setting to one update worker. Launch checks wait ten
seconds; daily checks use wall time and a minute wake probe. With downloads off,
only launch and explicit checks run and download requires an explicit action.
Failures back off to at most one hour; the worker has one pending action and
cancellable networking. React only caches/presents Rust's shared snapshot.

Downloads require HTTPS, a newer plain version, and a signature binding that
version. Verified bytes survive rechecks of an identical offer during the session;
relaunch downloads again. Installation requires explicit Restart to update,
a fresh identical offer, acknowledged draft persistence and no unresolved sends
or unavailable storage. New send submissions are held out during preparation.
A thirty-second preparation timeout blocks restart, preserving the app and showing
recovery. Ordinary quit never installs an update. Release notes render as text.

The user resolved the promotion/channel conflict in favor of exact-artifact
promotion: the installation retains its selected channel independently of the
installed artifact. This supersedes the earlier fixed compiled channel requirement.

**Server contract mismatch remains:** current server docs use
`updates.hotkey.email`, separate channel keys and prerelease
nightlies. The server thread owns reconciliation with the latest design and
private artifact access. This thread does not change server implementation.
Native signing/Keychain/update continuity and the first manual official nightly
remain distribution gates; do not publish based on synthetic checks.

## App update policy and updater service — 2026-11-21

The user confirmed the complete update policy and server implementation scope in
[Plan update server for the app](t3-thread://v2/17fc0439-fda8-4071-82cf-d0e652ef69c0/189e06c9-f2b4-420d-aac0-91df115d81e3).
The earlier 21 decisions were agreed in grilling in
[Planning Robust App Update Strategy](t3-thread://v2/17fc0439-fda8-4071-82cf-d0e652ef69c0/fe834fc5-f6ca-4a22-91de-f3cea3b87ce2)
and are now confirmed here. This supersedes the initial server scaffold's open
questions and its plain-version/beta assumptions.

1. Direct macOS distribution, Developer ID signing and notarization; no initial App Store.
2. Automatic background checks/downloads, explicit “Restart and update”, no forced restart.
3. Preserve accounts, drafts, attachments and queued operations across failed updates.
4. Official Tauri updater coordinated by desktop Rust; React presents status/actions.
5. Stable default and explicitly selected nightly channel.
6. Use a small self-hostable Rust service rather than a static feed alone.
7. Server selects releases and withdraws offers; artifacts and private keys stay separate.
8. One app and shared local data; nightly is not an isolated second installation.
9. At most one nightly daily, only changed source with passing release checks.
10. Put channel selection outside debug-only Labs, available in release builds.
11. Returning to stable waits for a newer compatible release; never downgrade.
12. No percentage rollouts initially; explicit stable promotion and withdrawal.
13. No client identifier, account/mail information or retained raw request/IP logs.
14. Settings → General → Updates owns version, channel, checking, status and actions.
15. Developer access follows an installed nightly/debug build, not a saved channel preference.
16. Fresh exact-offer eligibility check before installation; network failure postpones it.
17. Verified recovery snapshot before migration; failure blocks migration; no automatic replay of restored sends.
18. Separate stable/nightly signing keys, protected backups and a rotation/recovery procedure.
19. Stable is its own signed/notarized build from an explicitly tested commit, with developer tools off.
20. Asynchronous launch checks and six-hour checks with jitter; manual checks immediate; bounded failure backoff.
21. Keep two verified local migration snapshots; prune only after replacement is verified.

The implementation lives in `apps/updater` (`hotkey-updater`). GitHub Releases
hosts artifacts; a separate process beside the relay polls the fixed manifest URL
behind `updates.hotkey.email`. Initial binaries target Apple silicon/macOS 14.
Semver nightlies sort below the next stable; `requires` routes through intermediate
releases. Keep 14 ordinary nightlies listed and ordinary artifacts for 30 days;
retain stable and required intermediate artifacts while needed. No OS header yet.

Manifest refresh is every 60 seconds with a 10-second fetch timeout, whole-catalog
validation and last-good fallback. After 24 hours without a valid refresh, return
503; cold startup is unavailable until a valid fetch. Defaults bound manifests to
1 MiB/1,000 releases, paths to 2 KiB and active handlers to 64. Proxy access logs
are disabled, caching is forbidden and deployment must bound idle connections.
Withdrawal takes effect after successful refresh and the client eligibility check.

CI keeps separate protected signing secrets and maintainer-controlled encrypted
offline backups. Planned rotation uses an old-key-signed transition trusting both
keys, retained as an intermediate. Compromise recovery may require an independently
verified manual installer. The server never supplies trusted keys. Clients must
bind announced versions to signed artifacts (`requireSignedVersion`).

Desktop updater/UI, migrations/snapshots and release pipeline implementation stay
outside this service task. Paid Apple membership is not yet available; test the
service with synthetic manifests and defer live signing/notarization/update tests.
Prerelease macOS bundle launch/notarization is a required gate; any numeric bundle
short-version fallback must be verified separately. See the
[design and release checklist](services/updater.md).

## CodeRabbit review gate — 2026-11-21

The user installed CodeRabbit for security reviews and requested that agents own
review follow-through after opening or updating a PR. The authoritative review
loop and completion criteria are in [AGENTS.md](../AGENTS.md#coderabbit-review-loop).

## Isolated threads and PR review — 2026-11-20

The user chose an isolated, PR-based workflow so multiple threads can work in
parallel and changes can be reviewed and refined incrementally. The authoritative
workflow is in [AGENTS.md](../AGENTS.md), under “Start a thread” and “Commits and
pull requests”; it replaces the previous commit-only-on-request convention.

## Account foundation design — 2026-11-17

The user confirmed the [account foundation design](account-foundation.md)
and requested implementation. First prove connect/restart/recover for one Gmail
development account, with multiple-account identity modeled from the start.
Rust coordinates durable account metadata, OS credentials and safe typed status
observation. Connection, authentication and synchronization are separate status
dimensions, delivered through generated IPC snapshots and pushed updates.
Disconnect preserves local work; removal is separately destructive. Authentication
attempts are bounded/cancellable and late callbacks cannot reconnect an account.
SQLx with checked queries and committed offline metadata is the preferred wrapper
candidate. Exact dependencies require separate approval; the existing synthetic
storage validation gate still precedes production database adoption.

## Account foundation implementation — 2026-11-17

The user reviewed the first synthetic storage probe and chose to proceed to real
code without extending it to the full measurement gate. Consequences:

- SQLx 0.9.0, Tokio 1.54.1 and the bundled SQLite 3.51.3 are production
  dependencies of desktop Rust (still absent from the engine). The measurement gate
  in [engine/storage.md](engine/storage.md) is **not** satisfied: sustained mixed
  load, crash/interruption recovery, multiple accounts, checkpoint/FTS maintenance
  and native UI latency remain unmeasured and must be recorded before the mail
  schema is built on this choice.
- The shared `app.sqlite` holds only account metadata. Per-account mail databases
  and attachment files remain future work.
- Account rules (identity, state, recovery decisions) live in the engine; desktop
  Rust coordinates SQLite, credentials and provider through two seams. The OS
  credential store and the Gmail adapter are **not implemented**: their crates need
  separate approval, so the app ships inert placeholders that report themselves
  unavailable. No account can be connected yet.
- Status has connection and authentication dimensions only. Synchronization is
  omitted until fetching exists, so status cannot imply it.
- Unacknowledged setup is hidden, never reported as connected. Recovery repairs
  database/credential disagreements; an unreadable credential store never changes
  stored state and is distinguished from rejected credentials.
- Disconnect records owed revocation before deleting local credentials; a failed or
  interrupted revocation stays visible. Removal is refused if credentials cannot
  be deleted, so none are orphaned.

## Authentication adapters — 2026-11-17

The user approved the [authentication dependency set](account-foundation.md#authentication)
as proposed and chose identity-only scopes (`openid email`) for the first milestone.

- The OS credential store (macOS Keychain through `keyring`) and the Google OAuth
  adapter are implemented behind the lifecycle's two seams. The placeholder
  credential store was removed; the placeholder provider remains for builds without
  an OAuth client in the environment.
- The adapter uses the system browser, a loopback listener on `127.0.0.1`, PKCE
  (S256), `state` and a nonce. The listener is bound, size- and time-limited,
  checks `Host` and `state`, and closes when the attempt ends.
- Identity is the ID token's `iss`/`sub`, validated for issuer, audience, expiry
  and nonce but **not** signature, because it comes directly from Google's token
  endpoint over validated TLS (OpenID Connect Core 3.1.3.7). The token is never
  accepted from any other source.
- The refresh token is the stored credential and lives only in the OS store. Real
  endpoints are HTTPS-only. Gmail scopes arrive with synchronization via
  incremental authorization, so the first live consent shows identity only.
- Google's 7-day refresh-token expiry for apps in "Testing" applies to apps that
  request more than basic identity scopes; whether it applies here has not been
  observed. Verify during the live check.
- The live Google flow passed on a development client per the user's report on
  2026-11-18. An OAuth client for distribution and non-macOS builds are unverified.

Agreed during project planning on 2026-11-16.

## Accepted

- Audience: technical people and developers; keyboard speed and navigation inspired by Superhuman.
- Promise: modern technology, extensibility, and subtle AI assistance.
- Offline-first local ownership; direct provider connections and no mandatory application account.
- macOS first; future desktop platforms remain an architectural goal.
- Rust engine independent of UI and provider implementations.
- Provider sequence: Gmail, generic IMAP/SMTP, then Outlook. JMAP remains a future extension.
- Recent mail first with immediate synchronization feedback and background history backfill.
- Durable drafts and pending actions, explicit errors, and cautious uncertain-send recovery.
- Optional local AI suggestions, with explicit acceptance and no core dependency on AI.
- Small permission-based extension API before a marketplace.
- Solo-maintained community project with milestone-based delivery.
- Open-source application and dependencies; no mandatory proprietary infrastructure services. Platform components and email providers are accepted exceptions.
- Copyleft preference; exact application license deferred to dependency review.
- Security defaults and provisional performance targets as recorded in the specification.

## Provisional

- Tauri is selected for production under the approved scaffold scope below.
  Remaining M0 acceptance gates are open; dependency additions outside that scope
  still require approval.
- WebKit-backed email viewing, contingent on integration and isolation validation.
- Performance thresholds are targets, not benchmark results.
- SQLite + FTS5 with per-account databases and attachment files is the preferred
  storage evaluation direction after considering redb, LMDB/heed, Fjall, RocksDB
  and a separate Tantivy index. UI responsiveness takes priority over backfill
  throughput. Production adoption remains gated by measurements and dependency approval. See
  [requirements, evidence and experiment gate](engine/storage.md).

## Repository working rules

Agreed after the initial product plan; enforced as agent instructions in `../AGENTS.md`.

- Use `apps/`, `crates/`, `packages/`, and `docs/` as needed. Do not scaffold empty production crates.
- Require the repository-local Rust skill for Rust writing, review, and refactoring; project safety rules also apply to experiments.
- Pin a tested Rust toolchain and commit workspace/application lockfiles. Use Cargo, rustfmt, and Clippy as the authoritative baseline.
- Prefer Turborepo for monorepo orchestration through Bun scripts and documented direct commands. No mandatory hosted caching account.
- New external dependencies, tooling installations, and dependency upgrades require a concrete assessment and explicit user approval before adoption. Routine implementation remains autonomous.
- Require relevant verification, protect unrelated work and private data, and report limitations honestly.

The bare scaffold uses Node 24.6.0, Bun 1.2.20, Rust 1.100.0, and Turbo 2.11.11. See `development.md` for the initial dependency assessment, commands, and caching policy. The engine contains no external Rust dependencies. The user authorized initial structure and tooling installation; future dependencies retain the explicit approval requirement.

## Deferred decisions and their trigger

- HTML integration: production isolation and interaction validation.
- Persistence/search adoption and concurrency implementation: validate the
  [provisional storage direction](engine/storage.md) and approve concrete
  dependencies before implementation. Gmail uses the REST API and IMAP shapes the adapter contract; see the [email engine design](engine/README.md).
- Gmail authentication and distribution constraints: current official documentation research in M2.
- Exact license: dependency review before public distribution.
- Memory/CPU budgets: production measurements.
- Minimum macOS version and supported hardware: production requirements, finalized before release.
- Signing, packaging, updates, rollback, and diagnostics policy: before public binary distribution.
  The [updater service design](services/updater.md) records the agreed policy and remaining native release gates.
- Outlook account types: before the Outlook adapter.
- Extension runtime, sandboxing, and permission enforcement: before public extension support.
- Local model/runtime selection and distribution licenses: before AI implementation.
- Next desktop platform and JMAP implementation: demand and capacity review after the core release.
- Timeline: maintainer capacity and milestone evidence; no date currently promised.

## Command-driven engine candidate

*Adopted on 2026-11-18 by the [email engine design](#email-engine-design--2026-11-18); the evaluation text below is kept for history.*

The user requested recording a command-driven engine as an interesting option
for Hotkey. The supplied Photocraft summary motivates evaluating shared command
dispatch across interaction surfaces; its implementation has not been inspected
or validated for Hotkey.

In M1, evaluate typed application commands shared by keyboard shortcuts, menus
and UI controls, with behavior owned by the Rust engine independently of the UI
framework and provider adapters. Start with concrete workflows such as archive,
move and save draft. Read-only queries and background synchronization need not
be forced through the same abstraction.

Before adoption, establish argument/result/error types, account and target
identity, provider capability checks, asynchronous completion and cancellation,
durable acknowledgment semantics, and operation-specific undo. In particular,
command acceptance must not imply successful persistence or provider completion;
uncertain sends must retain the existing recovery guarantees. Test the same
behavior without a UI and ensure email HTML cannot invoke application commands.

Prefer the smallest interface justified by those workflows. A string-ID registry,
serialization format, event sourcing, CLI, JSON control channel and MCP server
are not selected or added to release scope by this evaluation. Future automation
or extensions would require separate permission and exposure design. No new
dependency, crate layout or production implementation is authorized or required
by recording this candidate.

## Production Tauri adoption and initial engine scaffold

The user explicitly selected Tauri for production and confirmed the initial
scaffold proposal, React / shadcn Base UI Lyra / Tailwind / TanStack Router,
Rust-owned application behavior and generated Rust-to-TypeScript IPC bindings.
This supersedes earlier statements that framework adoption remains unresolved;
remaining M0 acceptance checks are still open and are not waived.

Production dependency scope and exact approved Specta pins are in
[the scaffold proposal](archive/dependency-records.md#production-scaffold-proposal). The user prefers Vite;
the user subsequently approved Vite 8.3.8, plugin-react 6.3.0 and router-plugin 1.169.0 for file-based routes. Production IPC permissions and CSP remain narrowly scoped.

A root production Cargo workspace now contains dependency-free `hotkey-engine`.
Its first read-only local-query seam routes account-scoped IDs to heterogeneous
mailbox sources and checks the currently exercised read capability. Synthetic
accounts and a distinct failing test adapter validate routing/failure handling;
no provider integration or durable storage is implemented. The user explicitly
requires multiple providers and extensibility. Revisit this seam with actual
Gmail and second-provider needs; no plugin ABI, sync runtime, command registry
or broad capability model is adopted here.


The production desktop scaffold now hosts the engine through generated Tauri
Specta bindings, typed error values and a narrow accounts/inbox permission set.
Vite/React HMR and file-based hash routes provide the frontend development path;
Bun remains the package manager and script runner. Root dev launches this app.
Reviewed shared components retain their source attribution and license notices. No HTML renderer
or remote-loading policy was promoted. Provider integration remains future work.

## Desktop presentation refinement and preview scope

The user authorized a complete UI refinement and settings mockups. Retain the
square Menlo/neutral direction with Lucide icons and restrained CSS motion.
General, account, appearance, shortcut, privacy and about screens now distinguish
working session preferences from unavailable provider/system features. The local
composer is explicitly a temporary preview with sending disabled; it does not
acknowledge durable draft saves. Stars are temporary presentation/demo state,
account-scoped, and page-filtered. These do not adopt production mutations,
persistence, a public plugin system or provider synchronization semantics.

Native inspection now works, with the tested workflows and remaining gates in
[the UI evidence](ui-evidence/README.md). No new dependencies were introduced.


## Shared UI package extraction

At the user's request, reusable desktop UI is extracted to private `@hotkey/ui`
under `packages/ui`. Its interface exposes Button/buttonVariants, controlled
Dialog and Toggle, and a shared Tailwind CSS entry. Desktop owns feature layouts,
routing, app state, settings content, command/composer content and Rust IPC.
The package must not import desktop, Tauri or provider concerns. It is source-only,
consumed by Vite/Tailwind, with React/React DOM peers and existing approved pins.
This adds no external dependency/version, distribution build tool, publication
or product scope.

## Legacy UI styling reuse

The user supplied the older Hotkey UI package as the styling/component reference.
Reuse its compatible components, filled icons and neutral OKLCH tokens while
retaining the approved Base UI stack, native modal behavior, square controls and
Rust-owned application behavior. Radix/cmdk/resizable dependencies are not adopted.
The user separately approved the source package's four regular CommitMono 1.143
weights; retain their OFL notice and bundle fonts locally. Source hashes, retained
MIT notice, adaptations and checks are documented in
[the port record](development.md#ui-and-native-verification) and packages/ui/THIRD_PARTY.md.

## Modular shortcut system

The user approved the [shortcut design](shortcut-system.md) and implementation:
provider-independent Superhuman/default, Gmail and Outlook-web presets; shared UI
command catalog; context-aware resolution; per-preset durable overrides;
validated recording/reassignment; native input protection; sequence hints and
cancellation; repeat policy and accessible single-character disablement. This
catalog does not adopt a Rust engine registry or public scripting/plugin API.
The implementation uses existing dependencies and keeps unavailable mail actions
and session-only previews explicit.

## Compact macOS window chrome

The user approved hiding the visible native title strip and replacing sidebar
branding with real macOS traffic lights. Use Tauri Overlay/hiddenTitle while
retaining native decorations and an underlying Hotkey window title. Reserve a
40px sidebar header, move search/navigation upward, and use explicitly scoped
Tauri drag regions. Window behavior stays in desktop, not @hotkey/ui. Only drag
and the built-in double-click zoom capability are added to trusted-main. See
[implementation and native checks](development.md#ui-and-native-verification). No dependency was added.

## Shortcut settings feedback and desktop Outlook preset

The user replaced the original Outlook-web preset with Outlook for Mac desktop
bindings, matching Hotkey's current target OS. Existing explicit overrides remain
intact. The user also requested unsaved shortcut feedback: expose a persistent
Save/Discard bar and confirm route/settings-section departures with Save and
leave, Discard and leave, or Keep editing. Escape exits settings through that
same guard and retains recording/select/dialog cancellation priority. Superhuman
G then G goes to the top of the current list without changing its mailbox/page.
Recording errors use red semantic styling. See [details](shortcut-system.md).


## Shortcut settings refinement

At the user's request, shortcut settings explicitly require Save, show persistent
unsaved controls, and confirm route/section departures with Save, Discard or
Keep editing. Settings Escape respects this guard and nested interaction surfaces.
Superhuman gains G then G for the current list. Outlook's preset now follows
Microsoft's Mac desktop reference, superseding the earlier web preset choice;
existing per-preset overrides remain intact. Recorder errors use semantic red.
See [updated behavior and source mappings](shortcut-system.md).

## Biome linting and formatting — 2026-11-17

The user approved exact root development dependency `@biomejs/biome@2.6.8`.
Biome owns supported JS/TS/JSX/TSX, JSON/JSONC and CSS formatting and linting
across the project through root `biome.json`. Recommended rules
are augmented with explicit errors for `any`, non-null assertions, loose equality,
console calls, unused imports/variables, type imports and unsafe HTML injection.
Warnings fail the root lint command; import organization is required.
Generated outputs/build directories and content fixtures retain their owning tools.
Rust continues to use rustfmt/Clippy and TypeScript retains compiler checks.

Assessment: existing tools did not provide frontend linting/formatting. Biome
2.6.8 is actively maintained upstream (https://github.com/biomejs/biome), dual
MIT OR Apache-2.0, compatible with the project's open-source direction; final
application redistribution review remains separate. It runs locally without an
account or service and adds no application runtime dependency. Installation
resolves version-matched optional platform binaries; the installed graph adds
Biome and the host binary. The binary is executable development tooling and
must be updated through the dependency approval policy. ESLint plus Prettier
would require more dependencies/configuration; retaining only tsc leaves the
requested lint/format gap. Adoption verification includes a zero-warning Biome
check, existing workspace checks and deterministic frontend tests.

## shadcn sidebar and command palette — 2026-11-17

The user approved cmdk 1.1.1 and adapted shadcn Base Lyra sidebar/command source.
Shared UI owns reusable primitives; desktop retains mailbox/account state and
command dispatch. The desktop sidebar remains fixed width, with scrollable content
and a separate footer. Native Tauri sidebar material plus a translucent CSS tint
provides macOS window blur; inbox and settings remain opaque. Reduced transparency
uses a solid sidebar. Native window configuration requires app restart.
Source hashes and adaptation boundaries are in `packages/ui/THIRD_PARTY.md`.

## Retired experiment cleanup — 2026-11-17

The user approved removing all disposable experiment workspaces, their build
artifacts, dedicated scripts and historical experiment documentation/evidence.
Only production app and shared-package workspaces remain. Existing production
dependency approvals and retained-source notices remain in force. Removing the
experiments does not close security, accessibility, IME, performance, storage
or clean-machine acceptance requirements. SQLite/FTS5 remains provisional.

## Route-owned desktop screens

Account discovery and inbox pages use TanStack Router loaders rather than React
fetch effects. Validated search parameters own account selection, starred view,
page offset and settings section; inbox loader dependencies include account and
offset. Reload invalidates router data. Inbox and settings screens live in their
route files. Shared shortcut machinery and focused supporting components remain
outside routes. Temporary command/composer dialogs remain local UI state; theme
DOM synchronization and keyboard subscriptions retain effects. No dependency or
production persistence scope changed.

## Responsibility-based organization and Rust authority — 2026-11-17

The user requires desktop routes for routing/loading, components for presentation,
focused `lib` modules for reusable logic, generated Specta IPC under `lib/tauri`,
and shared exhaustive error presentation under `lib/error`. A broad frontend
application context must not become the authoritative owner of mail behavior.
Rust owns application data/rules; Router owns navigation; React owns presentation
and editing buffers. The independent engine and desktop adapter retain distinct
responsibilities. These standing principles are recorded in `AGENTS.md`.

The [concrete migration plan](archive/code-organization-plan.md), including the proposed
Rust-owned temporary star/composer state and typed shortcut settings migration,
was subsequently approved and implemented as recorded below. Session previews remain temporary;
this record does not adopt durable storage, dependencies or additional product
scope. The earlier local repository was inspected as an organizational reference,
including shortcomings to avoid; it is not adopted wholesale.

## Organization plan implementation and Vite lifecycle — 2026-11-17

The user approved the [organization plan](archive/code-organization-plan.md), including
Rust-owned temporary star/composer state. `features/` and the mixed application
context are removed. Routes own loading/navigation, focused components own
presentation, and library modules own keyboard/error/transport logic. Generated
Specta commands/types live under `lib/tauri/generated`, with deterministic export
and drift checks retained. Rust desktop owns structured shortcut configuration
and bounded/validated JSON storage; the browser owns key interpretation and
context resolution. Unknown IPC failures use sanitized presentation messages.

The user also explicitly approved `@tailwindcss/vite@4.3.5` replacing the desktop
CLI and direct desktop `serde_json@1.0.154`; see the [assessment and resolved
adoption](archive/dependency-records.md#refactor-dependency-proposal). Tauri starts Vite directly, which owns
Tailwind CSS/HMR, eliminating `dev.ts` and intermediate generated theme CSS. Root
verification now includes frontend tests. Biome's non-null assertion rule again
matches the accepted strict policy. No production storage/provider integration
or durable draft acknowledgement is adopted.

## Workspace and attribution cleanup — 2026-11-17

The user approved consolidating historical UI reports, dependency approvals and
source provenance; removing unused icons, static HTML samples, mobile platform
icons, placeholder scripts, the redundant UI entry point and optional Just
wrappers. Windows/macOS icons and local build artifacts remain. New consumers
required retaining Spinner, ErrorIcon and FolderIcon. Product requirements and
acceptance gaps remain unchanged. Full UI license texts remain byte-identical;
THIRD_PARTY.md is the attribution index and Vite still bundles LICENSE.

## Shared router recovery states — 2026-11-17

At the user's request, use the earlier Hotkey desktop's router-wide fallback
approach with the current visual system. Shared error/loading/not-found modules
live under `components/`; `lib/router/index.ts` owns their default configuration and
pending timing. Routes inherit the defaults. Retain safe generated-error messaging,
loader invalidation plus render-error reset, and a real return-to-inbox action.
Do not copy raw diagnostic rendering, unsupported contact links or app-close IPC
from the reference. These states add no provider or persistence capability.

## Library module folders — 2026-11-17

The user requires every desktop `lib` module to live in its own named folder,
with its implementation, tests and internal helpers together. Error and router
entry points now use `lib/error/index.ts` and `lib/router/index.ts`; their tests
are colocated. Callers import the folder. Keep the `lib` root free of loose
modules/tests and do not leave compatibility forwarding files. This is a standing
agent instruction; the move changes no runtime behavior or dependencies.

## Contextual command palette — 2026-11-17

The user approved a Superhuman-inspired, search-first command palette: no visible
header, at least 44px result rows, larger icons and right-aligned shortcut hints.
Keep an accessible dialog name and native focus containment/return. Search matches
names and aliases with stable relevance ranking; empty search puts contextual
commands before global ones. No usage tracking or recent-command persistence.

The desktop action catalog extends the shortcut catalog without duplicating its
command definitions. Actions may have no keyboard binding or persisted shortcut
ID. Palette discovery and execution share the keyboard context eligibility rule;
opening the palette retains the underlying route and last mail-surface focus.
Irrelevant commands are hidden; relevant unavailable actions show a reason and
cannot execute. Exit Settings is Settings-only and preserves account/starred state.

Open developer tools is global, with native Rust reporting debug-build eligibility
and retaining enforcement on execution. Check for updates is globally discoverable
but explicitly disabled until updater integration is implemented. This adopts no
updater dependency, engine registry, provider behavior or public automation API.

## First-run onboarding mockup — 2026-11-17

The user requested a first-run flow: a translucent welcome ("The Email Client For
What's Next") with an animated ASCII gradient, an account screen offering Gmail,
IMAP / SMTP and Outlook with a mocked sign-in, then theme and shortcut-layout steps.
It is a presentation mockup. The root route only provides UI preferences. A
pathless `_app` layout route owns the mail shell, its account/session/shortcut
loader and the `account`/`starred` search, and redirects to `/onboarding` until
setup finishes, so `/` and `/settings` live under it (`/_app/`, `/_app/settings`).
The `onboarding` route owns the steps and loads nothing mail-related; its shortcuts
step loads the stored configuration itself and saves through the typed command
rather than through the mail shell's shortcut provider, which is not mounted during
setup. Setup is keyboard-complete: Enter continues, Esc goes back (or cancels the
current sign-in phase), arrow keys move through lists and radio groups, and number
keys pick a provider. Key policy is the pure `stepKeyIntent` in `lib/onboarding`.
The window is nearly transparent (light tint over the native effect, with a soft
scrim behind the content), steps have no panels or progress bar, and the ASCII
backdrop ignores the pointer and fades out toward the window borders. The welcome
screen shows the application icon (`src-tauri/icons/icon.png`, imported directly so
there is one source). The mail shell fades in and its sidebar slides in whenever it
mounts. Finishing setup plays a handoff: the panel steps back, the backdrop flares,
and a view transition blooms the app outward from the window center through a
feathered mask while the setup view pushes forward and dissolves (`data-handoff` on
the document root selects the styles; WebKit view transitions and `@property` are
required, otherwise navigation is a plain cut). Opening setup uses the same
feathered bloom on the whole window, and the logo eases in. All of it is gated by
`lib/motion` (system reduced motion and the in-app animation toggle). The mocked sign-in is a pure state machine in `lib/onboarding` and is
labeled as a preview in the UI; no provider is contacted and nothing typed is sent
or stored. Theme and density use the existing session-only preferences. The chosen
shortcut preset and single-key switch stay an unacknowledged React buffer until the
existing typed `save_shortcuts` command succeeds. The ASCII backdrop is a 2D canvas
with a pre-rendered glyph atlas and no new dependency; it stops under reduced motion
or the in-app animation toggle.

Open decision: completion is session-only, so setup reappears after every restart.
A durable first-run flag belongs in desktop Rust preference storage and needs a
typed command and its own review before this ships. Real account creation also
depends on the M2 authentication work. Translucency relies on the existing native
window effect; reduced transparency uses solid surfaces. Text legibility over a
bright or busy wallpaper with the light tint has not been checked in the native
window.

## First-launch window and handoff — 2026-11-18

The user asked for setup to open on an invisible or translucent window with no
traffic-light buttons, to grow open, and for a more dramatic handoff into the app.

Findings that shaped it: Tauri ignores `transparent: true` on macOS unless the
`macos-private-api` feature is enabled, so the window was never truly transparent;
and Tauri cannot hide the window buttons (see the
[approval](archive/dependency-records.md#macos-window-chrome-objc2--objc2-app-kit)).

Decisions. (1) Enable `macos-private-api` and `app.macOSPrivateApi`. Tradeoff: it
uses private WebKit API, which App Store review may reject; direct, notarized
distribution is unaffected. Revisit before any Mac App Store plan. (2) Rust owns the
native chrome: `set_window_chrome(setup | app)` clears or applies the sidebar window
effect and hides or shows the buttons; the window is created hidden, styled for setup
in the startup hook, then shown. The app window removes the config `windowEffects`
and the frontend asks for the `app` chrome when the mail layout mounts, so a missed
call cannot leave the app without buttons for long. Failures there are cosmetic and
never block the app. (3) During setup the webview draws the visible window: a
translucent, rounded, bordered panel that grows from a small rounded rectangle at
the center by animating `clip-path` and a frame together, so content is revealed
rather than squashed. The native window is a fixed 1200x720 rectangle; it does not
resize. (4) Finishing setup restores the app chrome, preloads the mail route during a
short leaving beat, then navigates through a view transition: the app blooms outward
from the center through a feathered mask while the setup view dissolves, and the
sidebar slides in.

Verification: a native macOS run (`tauri dev`) driven by synthetic key events showed
the transparent borderless setup window with its growth and logo, keyboard-only
navigation through every step, buttons returning at handoff, and the iris reveal into
the inbox, captured by screenshots. Not verified: sampled frame pacing of the
animations, behavior on other macOS versions, other platforms, VoiceOver, light/dark
wallpaper legibility (the panel is translucent without a blur, so busy wallpapers show
through faintly), or a release build. Not verified beyond the screenshots above: legibility on every wallpaper.

Follow-up, same day: the transparent panel was hard to read, so setup now adds a
native glass material (`Popover`, corner radius 14 to match the panel, always active)
once the panel has finished growing. The material covers the whole window, so
applying it earlier would show a blurred rectangle around the still-small panel;
`set_window_chrome` therefore has three modes: `setup` (transparent), `glass`, `app`.
The frontend requests `glass` after the grow animation (immediately when motion is
off) and skips it under reduced transparency, where the panel is solid. While glass
is active the CSS tint is lighter. Hiding and re-showing the traffic lights also lost
their configured position: tao only applies `trafficLightPosition` while its own view
redraws, and AppKit resets it on other chrome changes. `window-chrome` now re-applies
the configured inset (same placement as tao) whenever the buttons are shown, and the
configured y moved from 22 to 26 so the buttons centre on the sidebar toggle (both at
about 23.5 pt from the window top, measured on screen).

Second follow-up: (1) The glass is applied from the panel's own `animationend`, not a
timer. The opening animation starts at first paint, which can trail mounting while the
page loads, so a timer could blur the whole window while the panel was still small
(the panel then looked like it grew inside a frosted rectangle); without the animation
(reduced or disabled motion) it applies immediately. The blur still appears at once
rather than fading, because the native material cannot be faded. (2) The mail shell no
longer has its own fade-in. Its animation was switched off while `data-handoff` was set
and the marker is removed after the reveal, which re-enabled the animation and restarted
it from transparent, flashing the whole shell about a second after the reveal. The
sidebar slide remains and nothing there depends on the marker. (3) The app chrome is
requested once: the handoff and the mail layout both ask for it, and applying the
window material twice rebuilds it. Diagnosis of (2) and (3) is from reading the code;
the flash itself was not captured before the fix. After the fix, native captures every
~0.3 s for five seconds after the reveal showed a steady inbox with no dimming.

Third follow-up: the glass appearing suddenly on an invisible window looked wrong and
the CSS opening was slow, so the opening moved from the webview to the native window.
Setup has glass from the first frame (`WindowChrome` is `setup` = glass and button-free,
and `app`; the `glass` mode and the `animationend` trigger are gone) and the CSS
clip-path "window grow" is replaced by a short fade of the tint. A first version opened
the window small and grew it when the user pressed Continue; that was reverted, and the
window opens at its full configured size (1200x720) on the first page.

Opening animation (`window_motion.rs`): the window stays hidden until the frontend's
root layout reports it has rendered (`window_ready`), so it never opens as an empty
frosted pane; Rust shows it anyway after 3 s if that never arrives. It then starts
invisible at 90% of its size, centered, and fades in while growing to full size using
exponential smoothing: each 16 ms step closes a share of the remaining distance that
depends on elapsed time, so it leaves fast and settles gently (about 95% in a third of
a second). The staggered welcome content (logo, title, tagline, button) fades in with
it. Readiness is signalled on mount rather than after a paint because a hidden window
does not run animation frames, so waiting for one only ever fired the 3 s fallback.
Resizing and fading go through `window-chrome` (`resize_around_center`, one
`setFrame:display:` per step, and `set_opacity`): Tauri's size and position calls are
separate and tear when called every frame. The animation does not know the system's
reduced-motion setting (Rust cannot read it from here); it is a short, small scale.
Verified natively by screen recording: with the window hidden-then-shown it fades in
at full size with the content arriving together, and unit tests cover the easing. Not
verified: the smoothness of the per-frame resize and fade (the recording samples every
0.1 s), other macOS versions, other platforms, a release build, and how long the page
takes to render in a release build (3.5 s to first window in the debug build was the
fallback timeout, not rendering).

Fourth follow-up: choosing Dark on a light system left a light frosted panel behind
dark onboarding content, because the native material is drawn in the system
appearance, not the app theme. `UiPreferencesProvider` now calls `syncWindowTheme`,
which sets the native window theme to the chosen one (or back to the system's for
"system"), using Tauri's window API and the `core:window:allow-set-theme` permission.
Checked: typecheck, frontend tests and a debug Rust build. Not checked visually.

## TanStack Query for Rust snapshots — 2026-11-18

The user approved adopting TanStack Query (see
[dependency approval](archive/dependency-records.md#tanstack-query-tanstackreact-query))
ahead of the research note's M1 recommendation. Router keeps navigation, validated
search state, route composition and loading/error/not-found recovery. Query holds
replaceable snapshots of Rust data; Rust stays authoritative for mail rules,
persistence and retries. Query caches are never persisted or used as an outbox.

- One `QueryClient` per app (`lib/query`) is passed through Router context and
  `QueryClientProvider`. Policy: `networkMode: "always"` (local IPC must work while
  the browser reports offline), no query or mutation retries, no refetch on focus,
  reconnect or failed remount. Resources set their own freshness.
- `lib/mail` owns keys, query options and session commands for accounts, the
  global session preview and inbox pages (`["mail", accountId, "inbox", {offset,
  limit}]`). `lib/shortcuts/storage.ts` owns the stored shortcut configuration;
  `lib/developer-tools` owns build eligibility. Components use these; they do not
  call generated read commands or write cache keys themselves.
- Loaders prefetch/ensure the same query options components subscribe to. The
  `_app` layout prefetches without throwing, so one failed snapshot keeps the shell
  usable; route retry refetches only failed snapshots. The inbox loader returns
  the resolved `{ accountId, offset }` so the screen subscribes to exactly that page.
- Session commands (star, reply preparation, draft update) share one mutation
  scope so Rust's snapshots apply in order, cancel older in-flight session reads,
  and replace the cached snapshot with the command's response instead of
  reloading. A transport failure (`DesktopTransportError`, a new typed subclass of
  the sanitized request error) may follow a committed command, so it triggers a
  session re-read rather than a retry. The shortcut save replaces the cached
  configuration only after Rust acknowledges it.
- Freshness: accounts, session and shortcuts are cached indefinitely because only
  their own commands change them. Inbox pages are fresh for 30 s and dropped 60 s
  after leaving the screen, bounding message bodies held in webview memory. Replace
  time-based inbox freshness with scoped Rust change events once Rust emits them.
- Not adopted: optimistic mail updates, Query devtools, cache persistence, infinite
  queries, or a Router–Query integration package. Opening developer tools and the
  bridge measurement remain direct commands because they change no cached data.

## Durable message state ahead of the storage gate — 2026-11-18

The user chose to build per-account SQLite mail storage before the
[measurement gate](engine/storage.md#experiment-and-decision-gate) is satisfied,
limited to the smallest schema the organizing commands need. Consequences:

- Each account's `mail.sqlite` holds only message state (folder, unread) and
  pending changes. Message headers, bodies, raw MIME, attachments and FTS are not
  stored; the gate still applies to them, to backfill and to search.
- Fixture accounts use these databases under `fixture-mail/<id>/`, apart from real
  accounts' data. Their content stays synthetic; their state survives restarts.
- The engine's `Mailbox` seam is asynchronous (boxed std futures, no runtime in
  the engine), because the approved SQLite wrapper is async. A recorded change and
  its pending row commit in one transaction under the shared durability settings.
- Pending changes store the value they set, never a toggle, so a later
  synchronizer can replay them safely. Nothing reads or synchronizes them yet.
- The command interface is still under evaluation, not adopted, and is not yet
  exposed over IPC.

## Organizing commands in the desktop — 2026-11-18

The user asked to wire the organizing commands into the desktop.

- `organize_message` is the single IPC command for archive, trash and read state.
  Keyboard shortcuts, the command menu and the reader toolbar all send it; the
  frontend re-reads the account's pages from Rust afterwards (also after a
  transport failure) and never predicts the change.
- Undo sends the engine's returned undo command. Only the latest recorded change
  is undoable, in the open inbox only; undoing is not itself undoable.
- New shortcut commands `toggleRead`, `markRead`, `markUnread` and `undo` extend
  the stored schema without a version change. Preset bindings follow the official
  references recorded in [shortcut-system.md](shortcut-system.md); Outlook's
  Command+T and Command+Z are narrow exceptions to reserved-key validation.
- Not done: manual keyboard, VoiceOver and native checks of the new controls.

## Email engine design — 2026-11-18

The user confirmed the [email engine design](engine/README.md) after a
structured review. Decisions:

- **Boundary:** the engine owns per-account mail storage, synchronization, the
  outbox, scheduling and commands. Tokio and SQLx move from desktop-only to the
  engine (scope change of approved dependencies). Provider adapters are separate
  crates created when implemented. Desktop Rust keeps Tauri, IPC, Keychain,
  `app.sqlite` and preferences. This supersedes the earlier rule that the engine
  carries no runtime and that mail persistence lives in desktop Rust.
- **Local-first:** commands apply locally and record a durable outbox operation in
  one transaction; operations are queued, synced, failed, uncertain or obsolete.
- **Model:** logical messages belong to a set of mailboxes with fixed roles, have
  one or more remote locations, internal IDs and provider or engine threading.
- **Commands adopted:** the command-driven candidate is adopted with
  `LocallyApplied` receipts and typed rejections; undo cancels unpushed work or
  queues a compensating operation; undo-send defaults to 10 s.
- **Gmail uses the REST API.** The adapter contract uses opaque cursors per sync
  scope (account for Gmail, folder for IMAP), with IMAP shaping it from the start.
- **Notifications:** hints only, adaptive channel selection with fallback to
  polling and a constant safety poll. Gmail push uses an open-source relay
  (`apps/relay`), because `users.watch` needs a topic in the OAuth client's own
  Cloud project and end-user tokens cannot consume Pub/Sub. Official builds
  enable `relay.hotkey.email` by default as a free optional service; self-hosted
  builds disable the relay and poll. The relay never holds Gmail tokens.
- **Drafts sync to the provider**; conflicts keep both versions. All sends use the
  engine path with a pre-generated `Message-ID` and are never resent automatically
  after an ambiguous outcome.
- **Storage:** SQLite + FTS5 per account remains the store. Attachments use
  content-addressed files with SQLite metadata. `sled` was evaluated and rejected:
  stable 0.34.7 with only alpha 1.0 releases (last published 2024-10-11), a README
  stating "if reliability is your primary constraint, use SQLite. sled is beta",
  a planned on-disk format change, space amplification and 500 ms default
  flushing, which conflicts with durable acknowledgment.
- **Storage gate:** carried out as automated tests on the real schema with
  fake-provider backfill; it must pass before Gmail dogfooding.
- **Views:** unified and per-account layouts share the same queries (account scope
  × role or mailbox); unified is the default for multiple accounts. Keyset
  pagination replaces offset pagination.
- **Content:** the engine sanitizes HTML; the desktop isolates rendering.
- **Search** stays local; provider search is deferred.

New crates listed in the design are candidates only and require separate
proposals. No code, manifest or dependency changed with this decision.

## Accounts drive the engine; providers first — 2026-11-18

The user decided how the [email engine](engine/README.md) joins the
existing account foundation:

- **Ownership:** the account lifecycle (desktop Rust, `app.sqlite`, Keychain,
  Google sign-in) decides whether an account exists and is authenticated; the
  engine owns everything about its mail. Lifecycle events drive the engine:
  recovery opens stores, a confirmed connect starts the worker, rejected
  credentials found during sync call `credentials_rejected`, disconnect pauses
  the worker before credentials are deleted, and removal discloses unsent work,
  is recorded as pending, deletes `accounts/<id>/` and then the row, with a
  startup sweep for interrupted removals.
- **Tokens:** the engine defines an access-token interface; desktop Rust
  implements it from the Keychain refresh token and the existing Google token
  client. Access tokens stay in memory and never cross IPC. The sign-in flow
  stays in desktop Rust; `crates/gmail` only consumes access tokens.
- **Status:** the synchronization dimension is added, fed by the engine, with
  online/offline derived from real engine requests.
- **Gmail consent at sign-in, full access:** sign-in requests
  `https://mail.google.com/` together with `openid email`, superseding the
  identity-only first milestone. Accounts connected with identity only must
  reconnect once. Full access is a restricted scope; official distribution needs
  Google's restricted-scope verification and security assessment, which must be
  researched before public release. Narrowing to `gmail.modify` can be revisited.
- **Demo accounts removed:** the synthetic demo accounts and `fixture-mail/`
  databases are removed so development starts directly with real providers.
  Ordinary tests stay account-free through the Gmail-like and IMAP-like fake
  providers. **Principle change, accepted by the user:** running the app for
  development now requires a Gmail development account; the earlier rule that
  local fixture-based development needs no provider account no longer holds for
  running the app. The IMAP adapter (M4) can restore account-free development
  with a local open-source IMAP server.
- **Order:** the Gmail adapter's read path is built right after the store moves
  into the engine, alongside the synchronization core, rather than after a
  fixture-only milestone.

## Engine-owned account storage implemented — 2026-11-18

Build step 1 of the [email engine design](engine/README.md#build-order):

- The engine owns per-account mail storage (`accounts/<id>/mail.sqlite`) and the
  database opener with the shared durability settings, which the desktop's
  `app.sqlite` now also uses. SQLx 0.9.0 and Tokio 1.54.1 are engine dependencies
  with the approved versions; no new crate was added.
- The account lifecycle opens every kept account's mail at startup and on
  connect (also when disconnected, so local mail stays readable), and deletes the
  mail after deleting the record. Removal needs no pending flag: the record is the
  authority, and a startup sweep deletes mail without a record. An account whose
  database cannot open stays listed with its mail reported unavailable.
- The demo accounts, the `Mailbox` seam and the `fixture-mail/` databases are
  removed; startup deletes the retired directory. Connected accounts start empty
  until synchronization exists.
- Sign-in requests `openid email https://mail.google.com/`. A sign-in where the
  user does not grant Gmail access is declined and its token revoked, so no
  half-usable account is stored.
- The onboarding account step runs the real sign-in for Gmail; IMAP and Outlook
  are listed as not available yet. Outcomes are numbered per attempt so a
  cancelled attempt's late result cannot affect a newer one.
- SQLx's `Migrator::run` future cannot be proven `Send` inside Tauri commands, so
  migrations use SQLx's `run_direct`, which exists for this problem but is hidden
  from its documentation; recheck it when upgrading SQLx. The storage probe's
  tables gained a `probe_` prefix so they no longer collide with engine tables in
  the shared SQLx scratch database.
- Deferred to their first consumer (build step 3): sync workers and their
  start/pause, the access-token interface and the synchronization status
  dimension. There is still no account-removal UI to show `Engine::unsent_work`.

## Markdown composer editor — 2026-11-18

Agreed in a design review with the user. Replaces the composer preview's
`<textarea>` with a markdown source editor. The user subsequently clarified that
the formatted result must be visible while writing, so the composer also presents
an immediate rendered preview below the source editor.

- **Editing model:** source editing with an immediate rendered preview. The user
  types Markdown in CodeMirror and sees its formatted result in a separate,
  read-only preview as they type; Markdown text remains the only source of truth.
  Built on CodeMirror 6 ([approval](archive/dependency-records.md#codemirror-6-markdown-composer-editor)).
  No toolbar and no document-model editor.
- **Dialect:** CommonMark plus autolinks and strikethrough. Tables, task lists,
  images and raw HTML are excluded; typed HTML is to be escaped, never passed through.
- **Body contract unchanged:** `DraftPreview.body` stays a `String`, now documented
  as markdown source. No IPC type or schema change; the 1 MiB limit stands and the
  engine knows nothing about markdown. The React buffer stays unacknowledged and
  reaches Rust only when the dialog closes. There is no plain-text-only toggle;
  `\*` escapes literal markdown characters. Revisit the toggle with sending (M2).
- **Sending (recorded, not built):** outgoing mail becomes `multipart/alternative`.
  `text/plain` is the markdown source and `text/html` is rendered and sanitized by
  Rust at send time, in the desktop crate because the engine has no dependencies.
  The renderer and its crate need their own dependency approval at M2. The desktop
  preview creates React elements directly from the existing Markdown parser; it
  never creates or injects HTML and is not the future sending renderer.
- **Out of scope for this change:** reply and forward quoting, durable drafts,
  attachments, signatures and sending (M1/M2 as scheduled).
- **Commands:** nine compose-context catalog commands — bold, italic, link, inline
  code, bulleted list, numbered list, block quote, indent and outdent list item —
  are rebindable like any other and appear in the shortcut editor and help. They
  are never in the command palette, and the palette still cannot be opened from the
  composer: `Mod+K` stays inert there so it remains the palette's key. Defaults:
  `Mod+B`, `Mod+I`, `Mod+E`, `Mod+Shift+K`, `Mod+]` and `Mod+[`.
- **Deviation from the review, accepted by the user:** lists and quotes ship with
  no default binding. The proposed `Mod+Shift+7/8/9` cannot work because the
  shortcut system encodes Shift+digit as the produced character, which differs
  between keyboard layouts; physical-position bindings remain deferred.
- **Deliberate native-key exception:** `Mod+B` and `Mod+I` are otherwise reserved
  for native editing. They are allowed only for bold and italic, because the editor
  has no native rich-text formatting and the resolver prevents the default action.
- **Editing behavior:** Enter continues quotes and lists, and Enter on an empty list
  item ends the list (the library default needs two presses for a second item, so it
  is configured with `nonTightLists: false`). Tab is not captured, so focus
  navigation works and there is no keyboard trap.
- **Not verified:** IME composition, VoiceOver, undo and clipboard, focus restore
  and the 50 ms feedback target on a large paste, all in the macOS webview. These
  stay open under the M0 composing and accessibility gates.

## Mail model and keyset pages implemented — 2026-11-18

Build step 2 of the [email engine design](engine/README.md#build-order):

- Migration 0002 replaces the single-folder schema: mailboxes (optional fixed
  role, opaque provider reference), threads (optional provider reference),
  messages with arrival time, set membership, server locations, and pending
  operations made of `add_mailbox` / `remove_mailbox` / `set_unread` deltas. It
  carries existing mail and pending changes over; accounts without mail get no
  invented mailboxes, so their mailboxes come from the provider.
- The `multi_membership` capability selects label rules (archive removes the
  Inbox label, other labels stay) or folder rules (a move replaces the folder).
  Inbox/Archive/Trash remain the derived view the interface organizes by.
- Undo is `RestoreMailboxes` with the exact previous mailboxes rather than a
  folder move, so undoing on a folder provider returns a message to its original
  custom folder. The frontend sends the undo back unchanged.
- A message whose server location is stored is not stored again. Matching copies
  across IMAP folders by Message-ID and content fingerprint waits for MIME parsing.
- Pages are keyset-based, newest first, by (arrival, account, message). Over IPC a
  cursor is an opaque string Rust returned (`<arrival>.<message id>`): it never
  names an account (it belongs to the requested one), the frontend never builds
  or parses it, and it avoids 64-bit integers, which the bindings cannot carry.
  Going back past the start shows the full newest page. The inbox footer shows
  "n of total"; position ranges are not computed.

## Development credential store — 2026-11-18

The user asked to stop the Keychain password prompts during development. Debug
builds are unsigned, so each rebuild looks like a new application to the macOS
Keychain. Debug builds on Unix now store credentials in owner-only files under
`development-credentials/` in the app data directory (atomic, durable writes);
`HOTKEY_DEV_KEYCHAIN=1` opts back into the Keychain. The files are not encrypted,
so they suit development accounts only. Release builds always use the OS
credential store, as the security defaults require.

## Onboarding on restart — 2026-11-18

On app entry, the route checks for accounts already saved by the desktop
lifecycle. A saved account opens the app even when offline, disconnected, or
waiting for reauthorization. A successful empty result starts onboarding. An
account-list error follows the app’s normal recovery flow. The in-memory
completion flag still covers the handoff from the final setup step.

## Sender icons — 2026-11-18

> Superseded on 2026-11-19: the Google favicon lookup, its preloading, the Privacy
> toggle and the CSP allowance were removed. See "Structured senders, snippets and the
> reader".

The reader avatar shows a brand icon for the sender's domain, with initials as the
fallback and while loading. The user approved Google's favicon service
(`t1.gstatic.com/faviconV2`) as the source, plus preloading icons for the visible
page so the avatar is ready when a message opens. Fetching `favicon.ico` from each
sender's own server was rejected: it was slow, often missing, and let every sender
see the user's IP address when they read a message.

- Icons are application chrome, not email content, so the blocked-remote-images rule
  for message bodies is unchanged. The webview CSP allows `img-src` for
  `https://t1.gstatic.com` only.
- Privacy cost: Google learns which sender domains the user receives mail from.
  The Privacy settings toggle (on by default) says so and turns the lookups off.
  Requests send no referrer.
- Subdomains are tried first, then their parent domain, because the service has no
  icon for most subdomains.
- Preloading is bounded (4 concurrent loads), deduplicated and cancelled when the
  page changes. Results live in memory for the session only.
- Open: this should move behind a Hotkey relay endpoint (see M3) so a third party
  does not see per-user sender domains. BIMI remains a later, provider-trusted
  source that would take priority. Taken up on 2026-11-20 by
  [Glyphs](#glyphs-the-sender-icon-server--2026-11-20).

## Storage gate passed; engine robustness — 2026-11-18

The [storage gate](engine/storage.md#storage-gate-results--2026-11-18) ran against
the real schema and **passes at 100,000 messages** for the engine, with recorded
limits. Gmail dogfooding (M2) is no longer blocked on it. The desktop UI, power-loss
durability and attachments remain unmeasured.

- **Measurement found three real problems, each fixed and re-measured:** the
  write-ahead log never restarted under constant reading (103 MiB peak), every Inbox
  page cost O(mailbox) (20 ms at 100,000 messages), and search sorted whole message
  bodies. The Inbox query now walks `messages_by_arrival` and checks membership per
  row; keep that form when editing the paging queries.
- **Write-ahead log policy:** each sync pass ends with a best-effort
  `wal_checkpoint(TRUNCATE)` that waits only 100 ms for readers, because the writer
  is held meanwhile. The log can still grow if readers never pause.
- **Pre-migration backups** (`<file>.backup-v<version>`, newest two kept) cover
  every account database and `app.sqlite`. A failed migration leaves the database at
  its previous version. A migration that cannot be backed up does not run.
- **FTS5 search** is in each account's database, kept current by triggers, and
  excluded from update cost for read and archive changes. It is a disposable index
  with `rebuild_search_index`. Filters and the desktop search UI are not built.
- **Shutdown and supervision:** `Engine::shutdown(grace)` aborts workers at the
  deadline and checkpoints; the desktop calls it on exit. A worker panic is reported
  as a failure.
- **Refactors without behavior change:** `sync.rs` became a `sync/` module and
  `store/mod.rs` a set of responsibility modules; a `PageWalk` guard replaced four
  copies of page-loop protection. Bug fix: deleting a message left its thread row
  behind forever.
- **Not done, on purpose:** the outbox's 38 runtime-checked SQL queries were not
  converted to compile-checked macros. Its integration tests exercise every one, so
  schema drift fails CI, but only at test time.

## Sending, real stars and mailbox navigation in the desktop — 2026-11-19

The desktop now uses engine step 6 (Gmail actions, sending with undo, uncertain-send
recovery) in place of the session previews.

- **Stars** are the engine's `SetStarred` change with an undo receipt, sent through
  `organize_message` like every other organizing change. The session-only star
  preview (`toggle_star`, `SessionPreview.stars`) is removed from the engine and IPC.
  Starring and labelling are refused, and their controls disabled with a reason, on
  accounts without `multi_membership`.
- **Sending:** the composer's Send queues the draft with `send_message` behind the
  engine's default undo window (the IPC also accepts a window in seconds; the engine
  caps it). The undo notice counts down to the engine's `send_after` and calls
  `undo_send`, which returns the draft into the composer. Outgoing state (queued,
  sending, sent, failed, uncertain) comes from `outgoing_messages` and is shown next
  to the organizing changes in Settings → Accounts → Mail changes with Undo, Send
  again, Mark as sent and Discard. An uncertain message says it may or may not have
  been sent and that sending again may duplicate it. A transport failure during any
  outgoing command never invites repeating it; the person is sent to Mail changes.
- **Replies** come from the engine's `draft_reply` (recipients, subject and threading).
  `prepare_reply` is removed from IPC.
- **Composer buffer moved from the Rust session preview to React.** The engine's
  `DraftPreview` has no Cc, Bcc or reply target, so a reply could not survive closing
  and reopening the dialog there. The composer's full buffer now lives in a React
  provider as an unacknowledged editing buffer: it survives closing the dialog but not
  quitting. Starting a reply, or taking back a message from the queue, never overwrites
  work in progress; the action is refused with a plain message first. An untouched
  prefilled reply can be replaced. The Rust `session`, `update_draft` and `discard_draft`
  commands remain registered but nothing in the frontend uses them; durable drafts
  (M1) are to replace both. **Needs a product/architecture decision:** this departs
  from the earlier plan to keep the temporary composer in Rust. (Superseded: the
  session commands are removed and drafts are durable; see
  [Durable drafts in the desktop](#durable-drafts-in-the-desktop--2026-11-19).)
- **Body format:** the Markdown source is sent as the plain-text body. The
  `multipart/alternative` rendering recorded in the Markdown composer decision is still
  to be built.
- **Mailbox navigation** replaces the `starred` search parameter with `mailbox` (a
  positive mailbox ID, validated; Rust rejects an ID the account lacks). The sidebar
  lists Inbox, then the account's Starred, Sent, Drafts, Archive, All Mail and Trash
  mailboxes when they exist, then its own labels (folders on folder providers). Any
  mailbox pages with the same keyset paging as the Inbox (`mailbox_page`). A label
  picker in the reader applies or removes labels.
- Not done: a keyboard command for labels, choosing the sending account in the
  composer, Spam as a navigation entry, unified multi-account views, and manual
  keyboard, VoiceOver and native checks of the new controls.

## Sending, uncertain-send recovery and drafts in the engine — 2026-11-19

Build steps 6 and 7 are implemented in the engine and `crates/gmail`.

- **Stars and labels** are membership. A star is membership of the mailbox with
  `Role::Starred` (Gmail `STARRED`), so it flows through the existing delta outbox as
  a label change; labels are role-less mailboxes and refused on folder-model
  providers. Migration 0008 widens the role check (a `-- no-transaction` migration,
  because rebuilding a table referenced by foreign keys needs `foreign_keys = OFF`
  outside a transaction).
- **Paging** chooses its strategy by mailbox size: arrival-order walk for large
  mailboxes, membership sort up to 2,000 messages, with identical results.
- **Gmail write path** (`crates/gmail`): `apply` maps deltas to `modify`, `trash` and
  `untrash` (404 → obsolete, other 4xx → rejected, temporary or auth failures retry),
  with the last delta on a label winning. `send` never retries internally: any 2xx is
  accepted, 4xx refused, a missing or rejected token is "certainly not sent", and
  everything else (including a lost connection) is an unknown outcome. `find_sent`
  looks the message up with `rfc822msgid:`.
- **Sending** (migration 0009): the engine composes the final message (plain text,
  RFC 2047, `Bcc` kept for the provider to strip), stores it before any attempt and
  holds it for the undo window (10 s default, capped at 60 s). The state machine is
  `scheduled → sending → sent | failed | uncertain`; every transition is one guarded
  SQL statement and `sending` is committed before the provider is called. An unknown
  outcome is looked up by `Message-ID` before anything else is sent: found → sent,
  not found → uncertain. Uncertain messages are re-checked (interval is a setting,
  60 s) for 24 hours but **never resent automatically**; only the person chooses
  *Send again* or *Mark as sent*. A provider that is not ready (`NotSent`) reschedules
  the message and backs the worker off. The worker wakes at the end of the undo
  window instead of waiting for the next poll.
- **Replies** use reply headers stored when the body is downloaded (migration 0010):
  `Reply-To`/`From`, `To`/`Cc`, and `References`. Reply-all leaves out the account's
  own address; replying to one's own message answers its recipients; a forward starts
  a new conversation quoting the original.
- **Drafts** (migration 0011): the stored draft is what the person edits and is saved
  durably before the interface says so. A draft's `version` and `pushed_version`
  say whether the provider holds it as written. Edits are pushed after an idle delay
  (5 s, a setting) by the worker without running a whole pass. Reconciliation never
  overwrites either side: a draft edited elsewhere replaces an untouched local one;
  edited on both sides, both are kept (the provider's becomes a draft of its own);
  created elsewhere, it is imported; deleted elsewhere, it is removed locally unless
  it holds edits the provider never saw (then it is pushed again as a new draft).
  A draft the provider stored just before a crash is recognized by its stable
  `Message-ID` and linked rather than duplicated. Sending a draft moves it into the
  outgoing queue atomically; undoing or discarding a message puts it back among the
  drafts, with its provider copy, in the same transaction, so the text is never lost.
  The provider's copy is deleted after the message is sent; deletions are recorded
  durably and block re-importing in the meantime. Draft sync is best effort: a
  provider that fails drafts never fails mail or sending, and only rejected
  credentials end a pass. Local drafts of a provider without draft support stay on
  the device.
- **Gmail drafts** use `drafts.create/update/get/delete/list`; the revision is the
  draft's current message id, which Gmail replaces on every update.
- **Resolved:** the composer's editing buffer is a React buffer backed by a stored
  draft (autosave), which supersedes the earlier "React buffer only" interim in the
  desktop decision above.
- **Deferred:** permanent delete (it is not a reversible delta, so it needs its own
  confirmed, non-undoable command path); attachments (messages and drafts are plain
  text; attachment storage is the next feature); HTML alternative parts; localized
  reply prefixes (`AW:`, `SV:`); messages above Gmail's JSON body limit (they are
  refused, not sent in parts); the opt-in live Gmail tests exist but have not been run.

## Durable drafts in the desktop — 2026-11-19

The desktop uses engine step 7 (drafts stored durably and kept in step with the
provider) in place of the session draft preview.

- **Removed:** the engine's `DraftPreview`, `SessionPreview`, `Session`,
  `update_draft` and `discard_draft`, their IPC commands and the `PreviewTooLarge` and
  `SessionUnavailable` errors with their mirrors. `ReplyMode` moved next to
  `draft_reply`.
- **IPC:** `save_draft`, `list_drafts`, `get_draft`, `discard_draft` and `send_draft`.
  Draft IDs cross as strings like outgoing IDs. `send_message` is gone: sending names a
  stored draft, so a composer is always backed by one. `undo_send` and
  `discard_outgoing` return the restored draft with its id.
- **Autosave:** a framework-independent `DraftSaver` in `lib/composer` keeps the text,
  saves about 600 ms after the last edit, when a field loses focus, on close and before
  sending, one save at a time. "Saving…" shows while changes are waiting or a save is
  in flight, "Saved on this device" after Rust acknowledged it, "Saved" when the drafts
  list reports `on_provider` and has been re-read since the last save. A failed save
  keeps the text, shows a safe message and offers Try again or Close without saving.
  Only failures are announced to assistive technology.
- **When a draft is created:** at the first edit or when sending, not when a reply
  opens, so an untouched reply or blank composer leaves nothing behind. This is a
  product choice; creating the stored draft on open is a one-line change in
  `DraftSaver`.
- **Closing and starting:** closing saves first and the composer stays open, showing
  why, if the save failed. No discard prompt: Discard is an explicit action that
  deletes the stored draft (and the provider copy). Starting a reply, or reopening a
  draft or an undone message, saves the message on screen first and refuses with a plain
  message if that fails.
- **A draft that vanished** (sent or discarded elsewhere) is stored again as a new draft
  when a save finds it gone, rather than losing the text.
- **Drafts view:** the Drafts sidebar entry opens `/drafts` (account in the validated
  search), listing the engine's stored drafts with the provider status and Discard. It
  does not use the Drafts-role mailbox's pages, which hold the provider's copies of the
  same drafts. The sidebar always offers Drafts, even for accounts whose provider lists
  no Drafts mailbox.
- Not done, on purpose: a keyboard command and arrow-key navigation for the drafts list,
  draft attachments, choosing the sending account in the composer, showing unsynced
  drafts in an account-removal confirmation (the desktop has no removal confirmation
  that shows `unsent_work`), and manual keyboard, VoiceOver, IME and real Gmail checks.

## Structured senders, snippets and the reader — 2026-11-19

Wires message data from the engine to the reader without the frontend guessing.

- **Sender is structured.** The engine stores the sender's name and address as separate
  columns (`sender_name`, `sender_address`) and exposes them as `mime::Address` on
  `Message` and `MessageSummary`. The old `sender` column stays as the one `Name ·
  address` line the full-text index covers, so search needs no rebuild. The migration
  splits stored lines: text before ` · ` is the name, after it the address; a line with
  `@` and no separator is an address; anything else is a name. A message with no
  address shows its name only.
- **List rows never carry a body.** `Page` and `SearchResults` hold `MessageSummary`
  with a `snippet`: at most 200 characters of the body with quoted lines (`> ...`) left
  out and whitespace collapsed, computed when the body is stored. The migration
  backfills existing rows with the first 200 characters, turning line breaks into spaces
  (runs of spaces are left; the interface collapses them). Header-only messages have an
  empty snippet until their body arrives.
- **One message for the reader.** `Engine::message` returns the body and the `To` and
  `Cc` recipients; the desktop exposes it as `message`. Recipients are stored from the
  body's headers (`to_recipients`, `cc_recipients`), so messages stored earlier have
  none until their body is downloaded again; there is no way to re-download a complete
  body yet.
- **On-demand body.** `Engine::request_body` marks the message (`body_requested`), puts
  it ahead of the newest-first backlog in the download queue and wakes the account's
  worker, which also ends a back-off. It does not download inline: the engine does not
  hold the provider. Opening a message with a missing body requests it once
  automatically, and the reader offers **Retry download**. The body arrives through the
  existing mail-changed event.
- **Reading marks a message read, quietly.** A message that stays selected for one
  second is marked read through the ordinary `organize_message` read-state change
  (recorded locally, synchronized later), at most once per message while the list is
  mounted so marking it unread by hand sticks. It shows no undo notice because reading is
  not an action the person took; the change is still an ordinary operation and can fail
  and appear under Mail changes. The delay keeps a held J/K from marking everything it
  passes. It is off while the Unread tab is shown, because a message leaving that list
  would hand the selection to the next one and read the page away. No new command was
  added. Trade-off: the first message of a list is selected by default and is therefore
  marked read a second after the list appears; revisit when the reader has focus
  semantics distinct from selection.
- **Sender icons removed.** The lookup guessed a domain (`<first word>.com`) from the
  display name and asked Google about it. The real address domain would be better, but
  any lookup still tells a third party which domains the person receives mail from, so
  the avatar is a monogram only: the first letters of the first two words of the name,
  else the first letter of the address, else `?`. The webview CSP no longer allows
  `https://t1.gstatic.com`. Revisit with a relay or BIMI (roadmap M3) as its own
  decision with its own setting.
- **Reader copy and accessibility.** The "Reading view" label, the fake inline reply
  box and the marketing empty state are gone; the footer's Reply, Reply all and
  Forward are the reply affordance. The empty reader says why nothing is open (nothing
  chosen, still downloading, or an empty mailbox). The message list is a listbox of
  `div` options with Enter and Space handling, unread and starred states are spoken as
  text, and the reasons for disabled reader actions are shown as a visible note and
  referenced with `aria-describedby`, not only in `title`. None of this was checked with
  VoiceOver.

## Rust-owned preferences and honest Settings — 2026-11-19

- **Preference store:** `preferences.rs` (schema, limits, validation) and
  `preference_storage.rs` (file and IPC), modeled on the shortcut settings. One
  `preferences.json` in the app config directory, replaced atomically through the same
  routine as `shortcuts.json`. Theme, density, animations, sender icons, the two
  developer toggles and four engine settings are in it. IPC: `load_preferences`
  (values plus the accepted range of each engine setting) and `save_preferences`.
- **Invalid or unreadable file:** the app starts with the defaults rather than failing
  to open, and the next save replaces the file. This differs from shortcuts, where a bad
  file is an error, because nothing here is worth blocking the window for.
- **Engine settings and their limits:** undo window 0 to the engine's `MAX_UNDO_WINDOW`
  (now exported; 60 s), poll interval and uncertain re-check 15 s to 1 h, draft upload
  delay 1 to 300 s. Rust validates every value; the interface offers presets inside the
  reported limits. `send_draft` lost its `undo_window_seconds` argument and reads the
  saved preference, so the window applies to the next send. Sync workers read their
  settings when they start, so interval changes apply from the next launch (the Settings
  footnote says so); restarting running workers on every change was not worth the risk
  of interrupting a pass.
- **Theme without a flash:** the root route loads the preferences and app info before
  rendering, and the provider applies them in a layout effect, so the first paint has
  the saved theme. The window is also hidden until the first screen reports ready.
  Edits are shown at once and a failed save re-reads Rust's value.
- **One place for each toggle:** Compact and Animations live in Appearance (and in the
  onboarding appearance step, which shares the store); they were removed from General.
  The static "Typeface" tag is gone.
- **Sender icons:** the toggle stays, because the Google favicon lookup still exists
  and the setting still turns it off. It should be removed together with that lookup.
- **Debug-only developer surfaces:** a new `app_info` command reports the build profile
  (`cfg!(debug_assertions)`) and the version. The Developer section (renamed from Labs),
  the performance readout, the sync inspector and the palette's "Open developer tools"
  are available only when `debug_build` is true; a saved developer toggle has no effect
  in a release build. `developer_tools_available` was removed in favor of `app_info`.
- **Version:** the one source is the Cargo package version. `tauri.conf.json` no longer
  sets `version`, and the interface reads it from `app_info`.
- **Copy:** marketing taglines, the "Local preferences" and "Not connected" or "Coming
  soon" placeholders (notifications, launch at login), the synthetic-data statement and
  the literal "Safe defaults" rows were removed or rewritten to describe the current
  build. The credentials text now says the OS credential store in release builds and
  unencrypted development files in debug builds. "Check for updates" was removed until
  an updater exists.
- Not done: a manual run of the Settings screens. The sender-icon flag was removed
  with the lookup (see "Structured senders, snippets and the reader"); a stored
  preferences file that still has it no longer parses and falls back to the defaults.

## Search in the desktop — 2026-11-19

Engine search (FTS5, coverage-aware) now has an IPC and an interface, and the Unread
tab is engine-backed instead of filtering the loaded page.

- **Engine:** `PageRequest::unread_only` lists and counts only unread messages in
  `inbox` and `mailbox_page` (cursors are positions, so paging still works), and
  `Engine::search_filtered` adds the same filter to search. `search` is unchanged.
  The walk choice (arrival order or membership) follows the mailbox's size, not the
  filtered count. A mostly read, large mailbox with the Unread filter walks past the
  read messages; no unread index was added because it was not measured. Measure
  before adding one.
- **IPC:** `search_mail(accountId, query, limit 1-99, unreadOnly)` returns the newest
  matches, the sync coverage, `complete` (every message downloaded) and
  `moreAvailable` (an extra row beyond the limit was found). Queries over 256
  characters or limits outside 1-99 fail with `invalidSearch`. Query text is never
  logged or placed in an error. `rebuild_search_index(accountId)` exists for repairing
  a damaged index; no interface calls it yet. The engine has no paging for search, so
  results are the newest 50 and the interface asks for narrower words.
- **Route:** the inbox route takes `q` (trimmed, at most 256 characters) and
  `unread` (`true`) in its validated search. While `q` is present the list shows
  search results from the whole account, not the chosen mailbox. The search box
  applies about 250 ms after typing stops, on Enter at once, and Escape clears it. It
  replaces the history entry instead of adding one per pause. A failed search does
  not replace the screen with the route error page: the box and the failure stay on
  screen with Try again, and the previous results stay visible while the next ones load.
- **Coverage:** results carry a warning unless coverage is `complete`: nothing
  downloaded, only recent senders and subjects (message text cannot be searched yet),
  or older mail still downloading. This reads the engine's coverage. It does not say
  how many messages are missing; the engine has no such count.
- **Shortcut:** the `filter` command (page filter, `/`) is now `search` ("Search
  mail"), focusing the search box. Saved settings that used `filter` are read as
  `search` when loaded (`ShortcutConfig::from_stored_json`).
- **Not done:** result paging, search filters (sender, date, label), searching only
  within the chosen mailbox, a button for the index rebuild, and manual keyboard,
  VoiceOver and real Gmail checks of search.

## Sync visibility, stuck work and account removal in the desktop — 2026-11-19

Accepted.

- **Sync snapshot and controls:** `sync_snapshot` (coverage, stored message count,
  downloads paused), `sync_account_now` and `set_downloads_paused` are thin commands
  over `Engine::sync_coverage`, `stored_message_count`, `backfill_paused`, `sync_now` and
  `set_backfill_paused`. The last completed pass is `lastSyncedAt` on the account
  status (session-only: it is not persisted, so a fresh launch says "Syncing…" until the
  first pass ends). The provider does not report how many messages remain, so first-sync
  progress is a count ("N messages downloaded so far"), never a percentage.
- **Sidebar:** one status line (syncing, up to date with time, paused, offline, sign-in
  needed, stopped), a check-now button, pause/resume while downloading, and a panel
  during the first download (coverage `notStarted` or `recentHeaders`). The shortcut
  `syncNow` ("Check for new mail", default `Mod+Shift+S`, in the Rust-owned schema) and
  its palette entry run the same command for the viewed account.
- **Persistent indicator:** `Engine::needs_attention` counts refused organizing
  operations and refused or uncertain sends per account (`needs_attention` command).
  An always-mounted live region in the sidebar shows a count and links to Settings →
  Accounts, where the account's Mail changes opens by itself and offers the existing
  Retry, Discard, Send again and Mark as sent. Change events refresh it. Uncertain
  organizing operations are not counted: Rust re-checks them itself and the person has
  no action for them.
- **Removal and disconnect:** both open a confirmation. It reads `Engine::unsent_work`
  fresh (`unsent_work` command) and lists the counts. Removal needs an explicit
  acknowledgement when anything is unsent, and also when the counts could not be read
  (the loss is then unknown, not zero). The result states whether Google revoked access
  or could not be reached (with where to finish it). A failed removal says the account
  may still be listed. Removing clears the account's cached mail snapshots.
- **Unavailable mailbox:** a page read failing with `sourceUnavailable` makes the inbox
  loader succeed with `mailUnavailable`, and the screen shows an inline state with Try
  again and Account settings. `DesktopRequestError` now carries Rust's failure `kind`
  (never shown) so callers can choose a recovery.
- **Organize undo:** `lastChange` moved from inbox state to the query cache, so it
  survives switching mailbox or account. The undo is still the request Rust returned for
  the durable operation, and Rust refuses it if the operation has moved on.
- **Status watcher leak (verified real):** `watch_account_status` spawned a task that
  only ended when sending failed, and a forgotten webview channel does not fail sends, so
  each layout mount (two under StrictMode) kept a task and hub subscription for the
  session. It now returns a listener ID, `unwatch_account_status` aborts the task, and
  the layout cleanup calls it (also when cleanup runs before the ID arrives).
- Not done: the engine has no "active channel", so sync-now wakes the account's worker
  rather than prioritizing a visible mailbox; sync detail is not persisted across
  launches; the new commands are listed in `build.rs` and the capability (the search,
  preference and app-info commands from other branches are not, as merged); no manual keyboard, VoiceOver or
  live Gmail checks were run.

## Conversations, unread counts and the unified Inbox — 2026-11-19

Accepted. Wires plan item 9, the per-account and unified parts of item 7, and the
unified-view part of item 12 (`docs/ui-wiring-plan.md`).

- **Conversation lists in the engine:** `Engine::conversation_page` lists a mailbox one
  row per thread. The row is the thread's newest message *in that mailbox* (a thread
  whose newest message is in Sent still shows in the Inbox while an earlier message is
  there), with the thread's total message count and unread count. The same call lists
  `ConversationScope::UnifiedInbox`: every readable account's Inbox merged in the one
  keyset order `(arrival time, account, message ID)`. Each account is walked with a
  bound adjusted for ties against another account's cursor, then the rows are merged,
  so paging neither skips nor repeats conversations that arrived at the same instant
  (tested). A unified page leaves out an account whose store failed to open or that
  cannot read mail; a single-account page reports the failure instead. Going back past
  the start shows a full first page, like message pages.
- **Not measured:** the conversation walk goes through `messages_by_arrival` and is
  meant for the Inbox and other large mailboxes; a sparse mailbox walks past most mail,
  and the "newest in the mailbox" test adds a lookup per candidate row. It has not been
  run against the 100,000-message storage-gate database. The unread filter keeps
  conversations with an unread message in the listed mailbox.
- **Threads in the reader:** `Engine::thread` returns every message of a thread, in any
  mailbox, oldest first, with text; the reader shows them all. The newest message and
  every unread one start open, older read ones collapse to a sender, time and one-line
  preview, and any can be opened or closed. The choice is decided once per message, so
  the automatic mark-read does not collapse a message under the reader.
- **Thread actions without a grouped operation:** the engine records one undoable
  operation per message, and there is no grouped operation. `Engine::execute_thread`
  applies a change as those ordinary operations: moves, labels and marking *read* reach
  every message of the thread (a half-archived thread would come back); marking
  *unread* and starring reach the newest message only, which is the message the row
  shows. If one message fails, the operations already recorded are undone before the
  error is returned, best effort. `organize_thread` returns one undo request per
  recorded operation, the notice offers a single Undo, and undoing sends them in turn;
  if one is refused the rest stay available. A truly atomic multi-message undo would need
  a grouped operation in the outbox and is not built.
- **Search rows:** search still returns messages. A result row acts on its message's
  whole thread (the same `organize_thread`) and opens the whole thread in the reader;
  it shows no message count because search does not know it. List `Message` rows now
  carry `threadId`.
- **Unread counts:** `Engine::unread_counts` returns, for each mailbox, how many
  *conversations* have an unread message in it (Gmail's convention for the Inbox). The
  sidebar shows it for the Inbox, Starred, Spam and the account's own labels, not for
  Sent, Drafts, Trash, Archive or All Mail. It sits under the account's query key, so
  `MailChanged` refreshes it with everything else.
- **Unified view and the last viewed account:** `?unified=true` (validated search
  parameter on the shell route) shows every Inbox together, with an "All inboxes"
  sidebar entry from the second account on (its count is the unified unread total).
  Rows name their account; every action, label list and reply uses the row's own
  account. A `mailbox` beside it means the person asked for that mailbox, so it wins.
  Search is per account in the engine, so the unified view disables the search box and
  says so instead of searching one account silently. There is no default-account
  preference: opening the Inbox without an account returns to the account viewed last,
  held in the query cache for the session (it is not persisted across launches), then
  the first. Replies and drafts already took their account from the message, so the
  composer's sending-account choice (plan item 12) is unchanged and still open.
- Not done: conversation-level search, grouped undo, persisting the last viewed account,
  per-mailbox conversation views other than keyset pages, and manual keyboard,
  VoiceOver or live Gmail checks of any of this.

## Spam and label management — 2026-11-19

Wiring plan items 14 and 18.

- **Spam is a folder.** `Folder::Spam` joins Inbox, Archive and Trash. The derived folder
  order is Trash, then Spam, then Inbox, then Archive. On label providers, moving to Spam
  removes the Inbox and Trash labels and adds the Spam label; other labels and stars stay.
  Inbox, Archive and Trash all leave Spam, so there is no separate "not spam" change:
  moving to the Inbox is not-spam, and undo restores the exact previous mailboxes like
  any move. Folder providers replace the single folder. An account without a Spam mailbox
  can still archive, trash and restore; only moving to Spam is refused
  (`OrganizeUnavailable`). Gmail needed no new calls: `SPAM` goes through `messages.modify`.
- **One command, two meanings.** The shortcut command `spam` (`!` in the Superhuman and
  Gmail presets, unbound in Outlook) reports the selected message, or marks it not spam
  when it is already in Spam. The reader button and its label follow the same rule. The
  sidebar shows Spam as a navigation entry with its own icon (no longer the Trash icon).
- **Label management is online, not queued.** `Engine::create_label`, `rename_label` and
  `delete_label` ask the provider first and change local state only after it agrees, so a
  failure changes nothing and a retry is safe. Names come from the person and the provider
  may refuse them, which a queued change could not report back. The provider contract
  gains `supports_label_management` (default false) and `create_label`, `rename_label` and
  `delete_label`; the engine also requires the account's multi-membership capability, so
  folder accounts are refused with `OrganizeUnavailable`. It uses the running sync
  worker's provider, so a stopped worker (signed out) gives `ProviderUnavailable`.
- **Only real labels change.** The store finds the provider reference only for a mailbox
  without a role, so Inbox, Spam, Starred and the rest cannot be renamed or deleted. Gmail
  additionally accepts only `Label_` IDs, which keeps system labels such as
  `CATEGORY_PROMOTIONS` out of reach and bounds what reaches a URL.
- **Names:** trimmed, 1 to 225 characters, no control characters, and unique ignoring case
  among the account's labels (checked locally before asking the provider). Violations and
  provider refusals (a 400 or 409) are `LabelRejected`; network, auth or throttling
  failures are `ProviderUnavailable` (`providerUnreachable` over IPC, so it cannot collide
  with the account error of a similar name).
- **Deleting keeps mail.** The dialog states that messages are kept and only lose the
  label, and that Gmail removes the label for other devices too. Locally, the label's
  memberships and any queued changes that mention it are dropped in one transaction.
- **UI:** the label picker has a "Create and apply" field, so a new label is made and put
  on the open message in one step; it opens even for an account with no labels. Settings
  has a Labels section per account: create, rename in place and delete with confirmation.
- Not done: a label deleted in another client is not removed locally (synchronization
  only adds and updates mailboxes, matching on the provider reference), so it lingers
  until the account is re-added; a rename elsewhere does update on the next sync. Nested
  Gmail labels (`a/b`) are plain names and label colors are not managed. The new
  commands are listed in `build.rs` and the capability. No manual keyboard, VoiceOver or
  live Gmail checks were run.

## Composer flush and sender, keyboard navigation, cleanup — 2026-11-19

- **macOS window close — 2026-12-02:** Closing the main window hides it, keeping
  mail sync and the composer running. Reopening from the Dock restores the same
  window. Explicit quit and window close on other platforms use the draft flush below.
- **Flush on close and quit:** the composer's text is an unacknowledged React buffer, so
  Rust cannot save it. `quit_flush.rs` holds a window close or quit (both `CloseRequested`
  of the main window and an app-initiated `ExitRequested` with no exit code) while the page
  has said it is listening (`set_quit_flush_ready`), emits `quit-requested`, and exits when
  the page calls `finish_quit(saved)`. If the save failed the app stays open and the
  composer shows the failure; a page that never answers is abandoned after three seconds
  and the app exits; a repeated close or quit goes through at once. Without a listening page
  (first-run setup) nothing waits. Only the first request waits, tracked by an attempt
  number so an abandoned wait's timeout cannot cut a later one short. The state machine is
  unit-tested; no live quit (Cmd+Q, red button, Dock quit) was exercised by hand.
- **Sending account:** a new message can move between accounts in the composer (a native
  `<select>`: a Base UI Select portals outside a modal `<dialog>` and cannot be used there).
  The text is stored in the new account first and the old stored copy is discarded only
  after that is acknowledged, serialized with autosaves in `DraftSaver.changeAccount`, so
  the text is never held by neither. A failed store leaves the message where it was; a
  failed discard still moves it and says an earlier copy remains. A reply stays with the
  account it answers.
- **Keyboard:** `goStarred`, `goSent`, `goDrafts`, `goTrash`, `switchAccount` and
  `openLabels` joined the Rust-owned schema (bindings regenerated). Go-to commands find the
  mailbox by fixed role in the viewed account's mailbox list; `switchAccount` goes to the
  next account (staying in Drafts when there). Superhuman and Gmail bind `G` then
  `S`/`T`/`D`/`#` and `L`; `Mod+Shift+O` switches account in every preset; Outlook leaves
  the single-key ones unbound. The Drafts list registers next, previous, first and last
  over its rows. Spam navigation is left to the Spam work.
- **Accessibility (static):** the active settings section and sidebar entry expose
  `aria-current`. `Dialog` no longer forwards the native `close` event to `onClose`, which
  could only report a close twice (Escape is already intercepted by `cancel`); every
  caller keeps its dialog open until it decides otherwise. Not checked with VoiceOver.
- **Removed:** twelve unused CSS rules; unused `packages/ui` exports (`Text`, the variant
  helpers, `SidebarGroupContent`, three `Select` parts, the Bell and Laptop icons and the
  `@hotkey/ui/lib` subpath); and **`storage_probe`**. The probe was evaluation-only and the
  real-schema storage gate (see "Storage gate passed") supersedes it, so its example,
  its SQL in `sqlx-prepare.sh` and its `.sqlx` entries are gone; its recorded numbers stay
  in `engine/storage.md` and cannot be reproduced without an earlier revision.
- **Kept deliberately:** `AccountLifecycle::credentials_rejected` keeps its
  `expect(dead_code)` outside tests: nothing calls it until a provider request reports a
  rejection, which needs the sync path to surface authorization failures. `resetOnboarding`
  is used by tests and the "replay setup" idea, so it stays.
- **Stale statements corrected:** the desktop README, roadmap, organization plan state
  table, onboarding "connected" copy and the Viewed account description.

## Engine completion and sync speed — 2026-11-19

Accepted. Plan: [engine-completion-plan.md](archive/engine-completion-plan.md). Nothing is
implemented yet; the roadmap tracks the items.

- **The problem.** A first sync of a real Gmail account showed under 100 messages after
  a few minutes. From the code, each backfilled message costs 100 quota units over
  three serial calls (metadata twice, then raw), a pass holds the account's sync lock
  so queued user actions wait for a backfill page, and a 429 in backfill backs off the
  whole worker. No timings exist yet: Phase 1 measures first, with counters and one
  timed live baseline, before the limiter is built.
- **Quota.** Gmail's page (updated 2026-05-01) gives 6,000 units per user per minute and
  1,200,000 per project per minute; `messages.get` costs 20 (60 for `raw`), `threads.get`
  40, `messages.list` 5, `history.list` 2. The development project's console shows
  6,000 per user and also a "Previous quota" of 15,000, so which is enforced is
  unconfirmed; the plan budgets against 6,000. Batching does not reduce quota and is
  not used.
- **First-run target.** The newest 1,000 Inbox messages listed in about 5 minutes (sender,
  subject, date, read state, snippet) and the newest 500 fully downloaded in about 10;
  a body requested by opening a message is fetched at once. 1,000 complete in 10
  minutes is not possible within the quota. Full history stays the default,
  downloading in the background.
- **First batch.** Phase A: 20 complete conversations through `threads.get`, then the newest
  1,000 Inbox messages as headers plus Gmail's snippet. Phase B: bodies for the newest
  500, one `raw` fetch each. Phase C: everything else in role order (Inbox, other roles,
  Spam and Trash last), each fetched once as `raw`. This replaces the 30-day window
  and the 200-conversation start with two `SyncSettings` values, and changes the
  "headers before bodies" rule for older history only.
- **Counts.** While a mailbox downloads, the list count and sidebar counts show Gmail's
  conversation counts (`labels.get`), adjusted at once by the person's pending
  operations; once the mailbox is complete they come from local storage. The cause of
  the "growing" Inbox number was that both were local counts.
- **Budget and scheduling.** A per-account token bucket in quota units lives in the Gmail
  adapter; the engine tags each call Foreground, Incremental or Backfill. 80% of the
  per-user budget in steady state, 90% during phases A and B (A and B cost about
  51,000 units, 9.4 minutes at 90%, 10.6 at 80%); halve on any 429 and recover
  gradually; 4 requests in flight per account. Backfill runs in time-bounded slices,
  failures back off per lane, and foreground work no longer waits for the pass. These
  values stay internal in `SyncSettings`; only pause-downloads and the inspector
  counters are user-facing.
- **Cheaper recovery.** `reconcile_missing` lists references and diffs them locally (about
  1,000 units for 100,000 messages instead of about 2,000,000).
- **Deferred.** The grouped outbox operation for atomic thread undo (after dogfooding),
  permanent delete (outside the first-release scope), and sender icons (a separate
  roadmap item).
- **Release gate.** The shared project quota is not engineered around. Before public
  binaries: confirm Google's billing terms for the 80,000,000-unit daily threshold and
  request a quota increase if needed. Self-hosted builds use their own OAuth client.
- **Dependencies.** Proposals for an HTML sanitizer, raw-MIME compression and content
  hashing are drafted for approval; none is added. IMAP/SMTP and relay proposals wait
  for those phases.
- **Not decided.** Which per-user quota is enforced; the billing terms; which count a
  folder provider shows at M4 (IMAP `STATUS` counts messages, not conversations).


## Phase 1 live measurement and quota budget — 2026-11-19

The fresh-sign-in baseline reached the initial header checkpoint at the 405-second
sample (650 stored messages, 989 requests, 16,317 estimated units, four rate-limit
responses, 38.8 seconds of retry backoff). A normal Hotkey process overlapped part
of that run, so it could not determine the quota in isolation.

The user closed the normal app. A separate fresh-sign-in, read-only observation
then waited 61 seconds and used at most four concurrent metadata reads. It stopped
on a rate-limit response after 304 requests / 6,080 estimated units in 33 seconds.
Retain the plan’s 6,000-unit budget; do not rely on the console’s previous 15,000
allowance. This observes throttling near the documented limit, not Google’s exact
server configuration. The helper is opt-in, keeps credentials in memory, and makes
no provider writes or local mail database.

Local checks and both live tests passed. No pre-change live baseline was captured;
no before/after elapsed-time speedup is claimed. On 2026-11-19 the user explicitly
accepted closing Phase 1 with this comparison limitation documented. Phase 1 is
closed as stable within its accepted scope. Five-minute first-run timing,
quota budgeting and concurrency acceptance remain Phase 2 work. See
[the evidence record](archive/engine-phase1-evidence.md).

## Phase 2: request budget, lanes and scheduling — 2026-11-19

Accepted as the implementation of Phase 2 in the
[engine completion plan](archive/engine-completion-plan.md); evidence in
[engine-phase2-evidence.md](archive/engine-phase2-evidence.md). It refines the plan in these
ways:

- **The budget mechanism is in the engine, the costs are in the adapter.**
  `hotkey_engine::budget` holds `Lane` and `RequestBudget`, a provider-neutral token
  bucket; the Gmail adapter owns one per account and charges the quota table's costs.
  The earlier decision put the limiter "in the Gmail adapter". Only the cost model is
  provider-specific, and an IMAP adapter would otherwise copy the mechanism.
- **Lanes by handle.** `MailProvider::with_lane` returns a handle whose reads use a
  lane; anything that changes state is foreground whatever the handle. A provider that
  ignores lanes returns `None` and is used as is. `set_request_budget(percent)`
  moves the share of the allowance (80% steady, 90% during phases A and B).
- **Adaptive rate.** A throttling answer halves the rate (floor a tenth), pauses the
  non-foreground lanes for `Retry-After` or 5 s doubling to 120 s, and the rate climbs
  10% of normal per 20 quiet seconds (the plan said per minute: a stray 429 should not
  cost minutes). Foreground may borrow up to two bursts of debt. The bucket holds 300
  units, so a minute carries at most 300 plus its share of the refill: under 6,000 even
  at 90%.
- **Places in flight.** Four per account with the background lanes limited to three, so
  one is always free for the person; sixteen per process bound blocking threads.
- **Throttled reads are repeated, writes never.** A throttled Gmail read waits and is
  tried again up to four times in all; a throttled write is reported to its caller,
  which knows whether repeating it is safe (a send never is).
- **One worker, three lanes, independent schedules.** Foreground (outbox, sends,
  drafts, bodies the person opened), incremental (mailboxes, counts, changes) and
  history each have their own due time and backoff. History runs in steps and is
  cancelled the moment foreground work, a wake-up or an incremental check is due;
  incremental is cancelled for foreground work only. Cancelling is safe because every
  write is a transaction and a replayed step skips what is stored. A recorded change
  wakes the foreground lane only; a push that did something makes incremental due, which
  is the pull after the push.
- **Events.** `Retrying` is announced for foreground and incremental failures only: a
  throttled or slow history is not the connection failing, and the request counters show
  it. `Synchronized` follows an incremental success or a recovered foreground; history
  steps emit none (stored mail reaches the list through the store's own notifications).
- **History in the provider's order.** Gmail encodes its order in the page token
  (`<segment>:<Gmail's token>`): Inbox, Sent, everything else without Spam and Trash,
  then Spam, then Trash. The engine pages `list` and never sees segments. A token this
  adapter did not make is `PageExpired`, which restarts the listing. Inbox and Sent are
  listed again inside "everything else" on purpose: a stale search index must never make
  a message look absent, because a complete listing is what removes local copies.
- **Phase B and C in the engine.** B downloads bodies of the newest `prioritized_bodies`
  messages; C fetches each remaining message once with its body, and a message stored
  with headers only gets its body when history reaches it. History skips what it holds
  unless the scope restarted after an expired cursor, when it refreshes known messages
  (migration 0014, `refresh_known`), which keeps the old repair after an expiry without
  paying 20 units a message on a first sync.
- **Downloads run a few at a time** with `JoinSet` (no new dependency); storage writes
  stay on the calling task, one transaction per message. `SyncSettings` gains
  `prioritized_bodies`, `fetch_concurrency` (3), `budget_percent` (80) and
  `first_run_budget_percent` (90); `backfill_pages_per_pass` now means steps of an
  explicit pass and zero still pauses downloads.
- **`Engine::synchronize_once` takes `&Arc<P>`**, because concurrent downloads own their
  provider handle. It runs foreground, incremental and one history step per
  `backfill_pages_per_pass`.
- **Tests.** The first-run timing is checked on the budget with a paused clock and the
  exact request mix, and the engine's own test asserts the mix. The scheduling tests run
  in real time against a quota-emulating provider with the allowance scaled up: SQLite
  runs on its own threads, and a paused clock jumps ahead whenever the runtime waits for
  them, which makes any elapsed-time measurement meaningless.
- **Dependency note.** No crate was added. The dev-dependencies of the engine and the
  Gmail adapter enable tokio's `test-util` feature (a feature of the approved tokio, no
  new package) for the paused-clock tests of the budget and the adapter's retries.
- **Not done.** A cost model for IMAP, concurrent counts requests, and the live
  acceptance run. (Lane attribution and the budget wait reached the inspector later, see
  the W6 and Phase 2 follow-up below.)

## Core actions audit, live settings, label removal, search paging, last account — 2026-11-19

- **Move to an own mailbox is a command.** `Change::MoveToMailbox` takes a mailbox
  without a role. With labels it leaves Inbox, Spam and Trash and keeps other labels;
  with folders it replaces the folder. Undo is the generic restore of the previous
  mailboxes.
- **Sending is refused when a connected provider cannot send.** The engine did not
  check; mail waited for ever. With no provider connected it is still queued, because
  offline composing is a product promise.
- **Permanent delete stays deferred** (not reversible; outside the first release).
- **Per-lane counters.** `RequestMetrics.lanes` (requests, estimated units, budget wait
  per lane) comes from the Gmail adapter and the budget; the IPC and the debug-only
  inspector show it. Budget wait sums the wait of every request, so concurrent requests
  can add up to more than wall-clock time.
- **Backoff is charged once.** The worker records only the part of a lane's backoff
  not already charged for another lane.
- **Settings reach running workers.** `Engine::update_sync_settings` validates, keeps
  the latest value for workers started later (it wins over the settings a caller passes
  to `start_sync`), and sends it to running workers, which switch between steps. A
  shorter poll interval brings the next check forward; a longer one applies after the
  next check. Saving preferences calls it.
- **A label deleted elsewhere is removed locally** when the mailbox sync no longer lists
  its provider reference. Roles and labels without a reference stay; an empty list is
  ignored. Messages lose only that label; queued changes naming it are dropped.
- **Search paging** is by position (arrival time and message ID), not by count, so pages
  stay put during sync. The IPC returns `next`; the interface asks for one more page and
  re-reads the pages it shows on refresh.
- **The last viewed account** is a field of the preference file, written by its own
  command, and never overwritten by saving settings from a stale screen. A file saved
  before the field existed still loads.
- **Open.** Thread mark-unread and star still reach only the newest message; the atomic
  thread undo is still deferred.

- **Not done.** Lane attribution and the budget wait in the inspector (the adapter counts
  them; the IPC is unchanged), a cost model for IMAP, concurrent counts requests, and
  the live acceptance run.

## Storage completion and attachments (W4, W7 engine side) — 2026-11-19

Implements steps 4 of the [remaining engine plan](archive/engine-remaining-plan.md): workstream
W4 and the engine side of W7, with the desktop transport and a minimal interface. It
refines the plan in these ways:

- **Raw MIME is a table, `raw_partial` a flag.** `message_raw` (migration 0015) holds the
  zlib-compressed message and its uncompressed size. `messages.raw_partial` is 1 when no
  complete copy is stored: a message over 2 MiB, one stored with headers only, and every
  message that existed before the migration. Expanding is bounded by the recorded size
  (and by 64 MiB), so a damaged row cannot make the engine allocate without bound. The
  level (6) and threshold come from the measurement in
  [engine/storage.md](engine/storage.md#raw-mime-and-attachment-files--2026-11-19).
  `Engine::raw_message` is the export and reparse path; it reports `RawCopyUnavailable`
  for a partial message.
- **Attachment bytes come from the raw copy when there is one.** A message that kept its
  raw copy serves its attachments from it, with no provider request. Only a `raw_partial`
  message asks the provider, as a foreground-lane request (`MailProvider::attachment`;
  the default reads the raw message, the Gmail adapter does better). Keeping an
  attachment offline completes the raw copy of a partial message, when its attachments
  total under 32 MiB.
- **Pinning is derived, not stored.** A file is protected from eviction while a received
  attachment marked `keep_offline`, a draft attachment or an unsent outgoing message
  refers to it. Nothing needs to be unpinned when a message or draft goes away, and
  eviction removes unreferenced files regardless of the budget.
- **Draft files move with the draft.** Queuing a draft copies its rows to
  `outgoing_attachments` in the same transaction that deletes the draft; undo and discard
  copy them back; sent mail releases them. Sending composes the message from the stored
  files and stops if one cannot be read. A draft edited elsewhere, or created in another
  client, has its files imported without counting as a local edit.
- **Publication order is temp, fsync, rename, directory fsync, then the row.** The file
  and its first reference commit in one transaction under a per-account gate shared with
  eviction and the startup sweep, so a file is never deleted between being written and
  being recorded. The sweep runs when an account opens: it removes `tmp/` leftovers and
  files no row names, forgets received downloads whose file is missing or the wrong size,
  and keeps draft and unsent files (a send then fails instead of dropping a file).
- **Search index rebuild is one transaction in chunks.** Progress is reported after each
  2,000 messages; readers keep the old index until commit; a failure leaves it intact.
  The earlier single `rebuild` statement could not report progress.
- **Storage events are a broadcast channel, plus pollable state.** `StorageEvent`
  carries rebuild progress and an account that could not be opened; a failed migration is
  told apart from other failures and says whether the pre-migration copy exists.
  `Engine::storage_problem` serves observers that were not subscribed yet, and the desktop
  account list carries it.
- **No native file picker.** No dialog plugin is approved, so the composer uses an HTML
  file input and the file crosses IPC as base64, limited to 10 MiB. The engine accepts
  up to 25 MiB per file and draft and 20 files, and also a path (`AttachmentSource::Path`,
  streamed in chunks) for a future picker.
- **Opening an attachment copies it under its own name** (the store names files by hash)
  into the cache directory, emptied at launch, and hands it to the system. Applications
  and scripts are refused.
- **Dependencies.** `sha2 =0.11.1` and `flate2 =1.1.11` (pure-Rust backend), as approved
  2026-11-19, and nothing else. The lockfile gained only the two dependency edges; every
  crate they need was already locked for the desktop.

Not done, recorded as limitations:

- Gmail's JSON `drafts` and `send` endpoints take the raw message in the request body.
  The adapter does not use the media-upload endpoints, so a message with attachments over
  a few megabytes may be refused by Gmail. A refusal is a normal failed send or a draft
  that stays local; nothing is lost. Live behavior is unmeasured.
- A draft's files do not follow it to another account: the composer blocks changing the
  sender while files are attached.
- Eviction runs after each download, when an account opens and when a draft file is
  removed. A sent message's files wait for the next of those, not for the send.
- The rebuild button has no interface yet (the command and events exist); migration
  failure is carried in the account list but has no screen of its own.
- Inline images are listed as attachments; the reader is plain text and does not embed them.
- The 100,000-message gate was not re-run with raw copies and attachments. Each kept
  message adds its compressed size to the database, 20 to 40 percent of its raw size in
  the synthetic measurement, so the 523 MiB figure for 100,000 messages will grow.

## W3: conflict rules, notification channels and suspension — 2026-11-19

Implements W3 of the [engine completion plan](archive/engine-completion-plan.md). Verified with
fakes and the paused clock, not against a provider.

- **Conflict rules are pure functions in `crates/engine/src/conflict/`.** `merge` replays
  pending deltas over the confirmed state (last writer wins per field; a folder provider
  keeps only the latest destination and ignores removals of the old folder), builds the
  single batch change for several operations on one target, and computes undo
  compensation that never overrides a newer decision. `ordering` picks the next push
  batch strictly in order per target: an earlier queued, failed or uncertain operation
  blocks its target and no other; attempted work is replayed first. `vanished` decides
  what a vanished last copy means (keep the message and mark its operations `obsolete`
  when the person's operations refer to it, otherwise delete it), maps a provider's
  "message missing" to `obsolete` and a refusal to a failed operation, and settles a
  folder move whose source vanished (already at the destination is `synced`, gone is
  `obsolete`). Storage loads the facts and applies the answer. Behaviour is unchanged:
  the existing suite passed without edits, and no SQL macro query changed.
- **Ordering now reads every unresolved operation to choose a batch.** The previous
  query chose in SQL. The outbox is small and bounded by what the person queued, and
  the rule is the part worth testing, so it moved. Revisit only if a measurement shows
  an outbox in the thousands.
- **The folder-move rule is exported (`conflict::resolve_moved_source`)** but nothing calls
  it yet: no folder-provider adapter exists. It is the IMAP adapter's to use.
- **The notification contract is provider-agnostic** (`notification`): a channel gives
  hints (no payload, "something changed"), heartbeats and a close, and promises a
  heartbeat interval. `MailProvider::open_notification_channel` returns one or `None`
  (the default). Hints never carry mail data and only wake an incremental check.
- **The engine owns channel health** (`sync/monitor.rs`). A channel is demoted when it
  closes, fails to open or stays silent for three heartbeat intervals, which also
  catches a channel that fails without saying so. Demotion runs an incremental check at
  once and restores the normal poll interval; the monitor then asks for a new channel
  with the worker's backoff. A channel that worked before failing restarts the backoff.
- **Polling never stops.** With a healthy channel the incremental lane waits
  `safety_poll_interval` (new setting, default 10 minutes, never below `poll_interval`)
  instead of `poll_interval`. A hint during an incremental pass schedules another pass
  instead of interrupting it. `Engine::notification_mode` reports `Notified` or
  `Polling`; the desktop does not show it yet, since no adapter provides a channel.
- **Not detected:** a channel that keeps heartbeating but never reports a hint while mail
  arrives. The safety poll finds the mail; telling that case apart needs the poll to
  report whether it found changes, and is left for the relay (W9), the first real channel.
- **Suspension.** `Engine::set_sync_suspended(account, bool)` stops the worker starting
  anything and drops running incremental or history work (transactional, resumed from
  checkpoints). A foreground round already running finishes. The person's changes are
  still saved and acknowledged and wait in the durable outbox; resuming checks everything
  at once. It is a runtime flag, not a restart, so the outbox, drafts and checkpoints are
  untouched either way. While suspended the account reports `WaitingForNextCheck`: a new
  activity would change the generated IPC and the desktop for no gain yet.
- **Desktop path verified, not extended.** Startup and connect call `start_sync`, disconnect
  and removal call `stop_sync`, a rejected credential ends the worker and marks the
  account for reconnect, and focus calls `sync_active_accounts`. Engine tests cover a
  stopped worker leaving queued changes for the next one and a suspended worker pushing
  them on resume. Wiring system sleep or network loss to suspension is a desktop change
  for when those events exist.
- **Tests.** Table-driven unit tests for each rule; paused-clock tests for the monitor
  (silent failure, close, replacement after backoff, no channel, failing open); real-time
  worker tests for a hint beating the poll, a silent channel replaced by polling and the
  suspend, resume and restart cases (SQLite runs on its own threads, so these cannot use
  a paused clock). No dependency was added.

## Derived mail HTML — 2026-11-19

The engine derives HTML from stored raw MIME at read time using the approved
ammonia 4.2.5. Parsing/sanitizing runs in blocking work with two concurrent slots;
HTML larger than 4 MiB and missing raw copies retain the plain-text reader.
No sanitized copy is persisted. The desktop adds an opaque-origin sandboxed frame,
no script/origin/navigation grants, a no-referrer policy and a deny-network CSP.

This initial conservative policy removes links, image sources and styling.
An explicit remote-image loader and inline CID display remain unfinished;
do not claim the complete content-reading feature or native isolation acceptance.
Automated hostile-input and frame-policy tests cover the implemented boundary.

## Search, header threading and recovery continuation — 2026-11-19

Search accepts literal sender/recipient substring filters, UTC calendar-day bounds,
mailbox names and attachment metadata predicates. Text remains escaped FTS phrases.
All predicates apply to one matching message. Conversation search chooses the newest
matching message before applying the cursor, so older matches in the same thread do
not reappear on later pages. Empty text plus filters is valid; unknown mailbox names
produce no matches. Typed filters support mailbox IDs and optional message grouping.
Cross-account search merges by arrival, account and message identity and returns
coverage for every participating account. Role-based unified conversation lists omit
accounts without that role. The desktop still exposes only unified Inbox navigation;
the other unified operations are engine APIs.

For providers without thread identities, RFC Message-ID, References and In-Reply-To
connect durable account-local placeholders, including missing parents and messages
that bridge existing threads. Merges share the message transaction and preserve the
oldest local thread. Provider-supplied grouping stays authoritative. Parent deletion
must retain referenced placeholders; the full sync suite exposed an attempted thread
deletion violating that foreign key, now covered by a late-reply regression. Existing
providerless mail is seeded by Message-ID on migration; historical references are not
reparsed in bulk. Cross-folder deduplication remains second-adapter work.

Repeated restarts with a lost send response and delayed Sent visibility must produce
one send attempt. Credential rejection followed by expired-history reconciliation
must retain queued offline intent on both label and folder providers. These cases
extend the existing crash/disk-full, draft and outbox recovery tests. The behavioral
[provider contract](engine/provider-contract.md) maps these obligations to evidence.
Daily use, real-token recovery, native HTML isolation and performance acceptance are
separate gates and remain open.

## Next desktop features and remote-content defaults — 2026-11-19

The user requested HTML in the message preview, sender logos / BIMI in the header,
a fix for archive/send toasts that never disappear, push notifications, open on
start, unified Labs tooling with graphical UI and IPC performance monitors,
remote-content controls and updated About branding/copy. These are recorded as
unchecked work in the [next desktop backlog](roadmap.md#next-desktop-work--requested-2026-11-19).
The request does not establish implementation or production acceptance.

**Remote content policy changes:** the user explicitly requested remote images
and styles to load by default, with settings to enable or disable them. This
supersedes the older block-by-default product policy and the corresponding default
in the repository working rules for this feature. Separate persisted controls
belong in Privacy & Security. Remote loading can expose network metadata and
trigger tracking requests; the settings must explain that effect. Disabling a
resource class must govern actual requests, including resources referenced by CSS.
Email scripting remains disabled and message content remains isolated from app
commands. This policy does not authorize relaxing those boundaries.

The existing sanitizer and deny-network frame remain the implementation until
the rendering and preference work is complete. Native network/isolation checks
are still required; changing the product default does not prove safe rendering.

**Scope still to resolve:** "open on start" is interpreted as launch at OS login;
foreground versus background launch remains open. Push notifications are native
mail alerts, separate from provider change hints and the optional Gmail relay;
delivery while the app is quit needs an explicit scope decision. Logo sourcing
and BIMI validation/trust remain undecided, with a monogram fallback. Reintroducing
the removed Google favicon service is not implied. Labs unification keeps the
current debug-only boundary unless a later decision changes it. External
dependencies and services still require explicit approval with the normal proposal.

## Desktop reading, feedback and diagnostics implementation — 2026-11-19

First implementation batch from the next desktop backlog:

- **HTML:** the existing ammonia 4.2.5 boundary now preserves embedded/inline CSS,
  classes and absolute HTTPS image and stylesheet references. Script/event/form/
  frame/SVG/MathML content stays removed; anchors remain inert, and relative and
  non-HTTPS HTML resource attributes are removed. CSS is confined by the opaque
  frame and its CSP, not certified as safe CSS for the application's DOM. Do not
  reuse this output outside that renderer. Inline CID images are embedded as `data:` URLs for PNG, JPEG, GIF and WebP parts (1 MiB each, 4 MiB per message); SVG and unmatched references are dropped, and the frame always allows `data:` images.
- **Remote content:** independent Rust-owned `remoteImages` / `remoteStyles`
  preferences default to true, including when reading an older preference file.
  Disabling images blocks image requests including CSS backgrounds; disabling
  remote styles blocks external stylesheets/imports while keeping embedded CSS.
  The frame remounts when either policy changes. Parent CSP permits HTTPS images,
  styles and fonts because `srcdoc` inherits it; the frame applies the tighter policy.
  Fonts embedded as `data:` are always allowed; HTTPS fonts (2026-11-20) load with
  remote styles, since the stylesheets that declare them come from the same place.
  Scripts, connections, nested frames, forms and media remain denied in the
  frame. The sandbox grants only `allow-scripts`, so one constant script can zoom mail
  wider than the frame out to fit and report the content height; it is allowed by
  SHA-256 in both the frame CSP and the app CSP,
  and every other script, including a hostile one in the message, is denied. The frame
  stays opaque-origin; no same-origin, popup, form or navigation grants. The parent
  accepts a bounded numeric height only from that frame's window, so a long message
  scrolls with the reader as one page.
  Privacy copy describes tracking exposure and settings show sanitized save errors.
  HTML bodies have no plain-text switch; plain text remains the fallback when a message has no HTML.
- **Mail links (2026-11-20):** the sanitizer keeps `href` on anchors for `https`, `http`
  and `mailto` addresses only. The frame never navigates (and the app CSP's
  `frame-src 'none'` would block it): the hashed script reports a clicked link's address
  to the parent, which accepts a bounded string only from that frame. A `mailto:` link
  opens the composer from the viewed account with its recipients, subject and body; any
  other address goes to the `open_link` command, which re-checks that it is an `http(s)`
  address with a host, at most 8 KiB, with no whitespace or control characters, and hands
  it to the system browser through the already-approved `open` crate. A test requires
  every generated command to be in the app manifest and the main window's capability,
  since a command missing there is denied only at runtime. Hovering a link shows its
  address. The frame turns off DNS prefetching so link hosts are not resolved just
  because a message was opened.
- **Keyboard in mail (2026-11-20):** a focused mail frame would swallow key presses, so
  the hashed script reports each key press (key, code, modifiers and repeat only) and the
  parent replays it on the frame element, where shortcuts and the command palette treat it
  like any key press in the reader. The frame keeps its own handling, so copying works.
- **HTML presentation:** mail renders on a white canvas in the column under the message
  header, with no added gutter, so its text lines up with the header at every window
  width and template backgrounds stay inside the column. In dark mode (2026-11-20, replacing
  the inset light sheet) the canvas is the reader's background and the frame script
  recolors mail written for light mode, as Gmail and Outlook do: backgrounds and borders
  with luminance above 0.25 are darkened, text below 0.18 is lightened, keeping hue and
  saturation, so colors that already suit a dark page, including a message's own
  dark-mode styles and colored buttons, stay. Anything over a background image is left
  alone so its text stays readable, and images are not altered; a transparent dark logo
  can still be hard to see. After theme recoloring, the frame also restores readable text
  when near-white or near-black text matches a solid background, including through
  transparent wrappers. Switching theme recomputes the preview colors. The document
  always takes its content height, including for templates that set `height:100%`, and
  anchors keep a link color and underline so messages read as they do elsewhere.
  Only images outside tables are fitted to the frame, and a lone `height` attribute is
  honored; templates size icons and logos that way.
- **Notices:** organizing reminders expire after eight seconds, including across
  mailbox remounts. Replacement cancels the older timer and a generation guard
  prevents stale timers clearing a repeated identical action. Archive and send
  reminders always offer Dismiss. Send reminders poll the local outgoing snapshot
  every second while mounted, retain their undo countdown and expire at the undo
  deadline plus eight seconds (bounded to 68 seconds). Confirmed sent feedback
  still lasts four seconds. Dismissal never changes the durable queue; Mail changes
  and the shell's attention indicator continue to surface failures/uncertainty.
- **Developer:** the persisted performance toggle now enables one shell-wide UI
  and IPC monitor, with bounded graphs and a per-command table. Frame timing is
  animation-frame FPS and p95 interval, not GPU utilization. IPC measures actual
  generated command round trips, including scheduling and Rust work, with active,
  completed and failed counts and p50/p95 for the latest 120 completions. No args,
  results or error details are retained. Stopping clears collection and ignores
  late completions from the old session. The exporter and its drift check generate
  the measured invoke boundary together. The separate empty-request benchmark UI
  was removed; devtools and the sync inspector remain. Debug-only gating stays.
- **About:** use the same existing application logo as onboarding, the product
  tagline, current Gmail/offline workflow and explicit alpha limits. The version
  remains Rust-owned. Header avatars still use monograms pending source/trust selection.
- **Notifications and login:** the user approved the
  [native plugins](archive/dependency-records.md#desktop-notifications-and-launch-at-login). The engine records alert
  candidates only for mail imported by incremental change pages, never initial sync,
  history or body upgrades, and claims them durably before delivery so a restart
  cannot replay them. Desktop Rust rechecks that mail is unread in the Inbox,
  excludes Sent, drafts, Spam and Trash, and coalesces bursts into one generic alert
  with no sender, subject or body. Alerts are opt-in (`mailNotifications`, default
  off). Launch at login reads the OS registration directly, reports a stale app path
  for repair and re-reads it after an unconfirmed change; the UI shows a toggle only
  as the OS acknowledges it.

Verification and native evidence are recorded in [development](development.md#desktop-reading-feedback-and-diagnostics-checks--2026-11-19).
This batch does not close the complete feature backlog or production acceptance.

## Shared mail runtime and backend reliability — 2026-11-20

The desktop and headless clients open `hotkey-mail::MailRuntime`. It owns account
metadata, credential adapters, Google authorization and the engine's startup and
shutdown. The engine retains mail commands, storage and provider synchronization.
Tauri owns its IPC contract, native integration and preferences. Existing database
paths, the account migration and the desktop credential namespace are preserved.
Only one runtime owns a profile at a time because it owns the writers, download
workers and attachment maintenance. Rust embedding uses the typed interface and
subscriptions; the CLI exercises the same runtime with local JSON queries and
bounded sync sessions. Dependency versions are unchanged.

Thread edits commit every per-message receipt in one local transaction. Undo
continues to act on individual receipts. Provider draft revisions commit text and
all file references together after the files are durable. A failed import keeps
the previous draft available and is retried on a later sync pass. Draft attachments
enforce limits against the bytes and rows committed and return the specific
attachment ID. Loading draft files for sending verifies their content hash.

Removal now deletes local account state and credentials under the same lifecycle
serialization before waiting for the remote revocation. A completed revocation can
clear only its own account generation. Workers receive shutdown together, and the
Gmail budget records throttling even if the async caller stopped waiting for HTTP.

The conversation count query starts with indexed mailbox membership and checks
the outbox baseline for edited messages. Identical provider counts no longer
invalidate subscribers; complete-history unread views skip provider projections.

On macOS 27.0.1 (arm64), an in-memory SQLite 3.54.0 comparison used 100,000
synthetic messages, two messages per thread, and one outbox baseline per 37
messages. The old and new queries agreed on the counts. Over 30 warm runs, the
median for the 1,000-message mailbox went from 25.29 ms to 0.83 ms for all
conversations and from 14.63 ms to 0.75 ms for unread. For the 50,000-message
mailbox the medians went from 42.40 ms to 30.03 ms and from 22.94 ms to 17.47 ms.
The timings measure the SQL statements in isolation.

Verification passed with `bun run verify` (591 Rust tests, 269 frontend tests,
warnings-as-errors Clippy, TypeScript and generated binding drift), the SQLx
metadata check, and the standalone Cargo CLI. The headless tests exercise
exclusive profile ownership, persisted drafts, event subscriptions and cached
mail through the binary on a synthetic profile. Live Gmail, real Keychain,
native UI acceptance and the full mixed-load storage benchmark remain opt-in.

## Sidebar layouts and account sync icons — 2026-11-20

> **Superseded 2026-11-23** by [Account identity and the account-scoped
> sidebar](#account-identity-and-the-account-scoped-sidebar--2026-11-23). The two
> layouts, folded account sections, `sidebarLayout`, `collapsedAccounts`, the per-account
> sync icon and the quiet account list are gone. What remains true: the look (muted
> Settings icon, translucent sidebar tint) and the Tooltip and Collapsible primitives.

The sidebar had two layouts, chosen in Settings → Appearance and stored by Rust in
`preferences.json` (`sidebarLayout`, default `accounts`). **This supersedes the
earlier "unified is the default for multiple accounts".**

- **By account (default).** One foldable section per account: a header with the
  account's sync icon and address, and inside it that account's Inbox, role folders,
  Drafts and labels or folders, with per-account unread counts. Sections start
  unfolded. The folded accounts are saved in `collapsedAccounts` through their own
  command (`set_account_collapsed`), like the last viewed account, so a stale
  settings save cannot undo them; at most 64 are remembered and only a known account
  can be folded. A muted "Add account" row follows the sections. There is no "All
  inboxes" entry; leaving the grouped layout while a merged view is open returns to the
  viewed account's Inbox.
- **Grouped.** Inbox, Starred, Sent, Archive, Spam and Trash each merge their role
  across accounts (`ConversationScope::UnifiedRole`, with unread counts where the
  per-account sidebar shows them). Only roles some account has are listed. Drafts is
  one entry that opens the viewed account's drafts, labelled with its address, because
  drafts are per-account records; a merged drafts list can follow. Labels and folders
  are shown only in the by-account layout (Gmail label management comes later), and
  search stays per account, so a merged view disables it with the existing note. With
  more than one account, rows and the reader name their account. A quiet list of the
  accounts and their sync state sits at the bottom, informational only.
- **Sync icon.** The standalone "Accounts" section and the footer sync block are gone.
  An account's icon is its Google mark at rest, a spinner while it syncs (including the
  first download), a cloud with a line through it when offline or signed out, and an
  error mark when it needs attention. A tooltip gives the fuller sentence (activity,
  first-download progress, time of the last pass); assistive technology reads a short
  summary that does not change as the last pass ages. "Check for new mail" was already a
  command; "Pause or resume downloading" is now one too (`toggleDownloads`, unbound),
  and the first-download panel's text lives in the tooltip.
- **Look.** Settings is a small, muted icon at the bottom, full contrast on hover or
  focus. The sidebar tint drops to about 38% (light) and 30% (dark) of the panel colour
  and the web blur is gone, so the native window material shows through; reduced
  transparency still paints it solid.
- **Primitives.** Tooltip and Collapsible come from the pinned shadcn 4.23.0 CLI as
  Base Lyra registry snapshots (see
  [dependency approvals](archive/dependency-records.md#shadcn-tooltip-and-collapsible--2026-11-20)).


## Labels as folders and Gmail system labels — 2026-11-20

> **Partly superseded 2026-11-23** by [Account identity and the account-scoped
> sidebar](#account-identity-and-the-account-scoped-sidebar--2026-11-23). Still true: a
> label is a folder, `/` nests, the bracket rule, parents include their descendants,
> unread counts, the engine kinds and the Gmail adapter's mapping. **Replaced:** hiding and
> showing labels and Settings → Labels (every folder the person made is shown, and the
> page is deleted), categories, Important and Chat as sidebar folders (hidden, with no
> setting), the "Add label" mode of the picker (only Move to folder remains), per-account
> sections, and "user folders never merge" (they are listed per account under All
> Accounts).

Accepted after a design interview. It resolves the sidebar for accounts with many
labels (Superhuman namespaces, Gmail categories, star variants) without hiding
anything from the person. Implemented in the same pull request as this record
(see "Implementation" at the end).

- **A label is a folder.** Every Gmail user label is a folder and `/` nests them.
  Chips for labels are not part of the product; rows show only the star colour.
- **Order and names.** Basic folders (Inbox, Starred, Sent, Drafts, Spam, Trash), then
  the categories, then the user folders. The tree shows leaf names, nested levels start
  collapsed and the expand state is remembered per account. The label picker and the
  palette show full paths (`Clients/Acme/Invoices`) with fuzzy matching, and the palette
  reaches every folder, hidden ones included.
- **A parent includes its descendants**, matching Gmail's `label:a` search. A parent
  with no label of its own is shown virtually and opens the union of its children.
- **Unread counts** appear on the Inbox and on user folders when above zero, and a
  parent counts its descendants. Categories show no count.
- **Hidden labels.** A path segment that starts with `[` and ends with `]`
  (`[Superhuman]/AI/Respond`) is hidden from the sidebar and the label picker. Whole
  segments only, so `Work [old]` stays. `IMPORTANT` and `CHAT` start hidden, and star
  labels are never folders. Hidden labels stay synchronized and reachable through the
  palette. Settings → Labels splits into Folders and Hidden with a show or hide toggle
  per label and "Show all hidden". Overrides are saved per account, keyed by the
  provider's label reference so a rename keeps them, in the Rust-owned preferences.
- **Categories.** Social, Promotions, Updates and Forums use Gmail's tab names and
  order. There is no Personal or Primary entry: the Inbox plays that role and stays the
  full `INBOX` label. A category folder is a filtered Inbox view (the category label
  **and** in the Inbox), so archiving a message removes it from its category. User
  folders remain plain label membership and keep archived mail; do not align the two.
  Defaults: Social is a green people icon, Promotions a blue tag, Updates an orange bell
  and Forums purple chat bubbles, with theme-token colours and icons from the existing
  set in `packages/ui`. Category folders are views only: they are not offered as
  "Move to" or "Add label" targets, which keeps the existing rule that only `Label_`
  labels are written.
- **Stars and colours.** Starred includes the provider's ordinary `STARRED` membership and any returned
  colored-star memberships, without duplicate conversations.
  Colored rows and palette filters are conditional on the provider exposing distinct
  color memberships; Gmail support is unverified and must pass the check below before
  being advertised. Without those memberships, show the ordinary star and offer no
  color filter. Choosing a star colour is a later feature. User labels show their Gmail
  colour on the folder icon, read-only; editing label colours stays open.
- **Move versus add.** "Move to" applies the label and archives from the Inbox; "Add
  label" keeps the message in the Inbox. Both use the label picker.
- **Boundaries.** The Gmail adapter maps `CATEGORY_*` and any returned star labels to
  neutral kinds; it does not infer star colors from the label's background color or
  assume Gmail returns color memberships. The engine carries the kind, path and color. Desktop `lib/`
  owns the icon and colour table, the bracket rule and the tree building as tested pure
  functions. Preferences persist overrides and expand state.
- **Accounts.** Categories merge across Gmail accounts in the grouped layout the way
  Spam does. User folders never merge, because the same name can mean different things
  in two accounts, so they stay in the by-account layout only.
- **Star-color verification gate.** Google's documented
  [system labels](https://developers.google.com/workspace/gmail/api/guides/labels)
  include `STARRED` but establish no source of per-message star color. Before claiming
  Gmail colored rows or filters work, compare `users.labels.list` and
  `users.messages.get` (`format=metadata`, including `labelIds`) for development-account
  messages with different star colors, then repeat both calls after changing a color.
  Check both distinct color membership and whether `STARRED` accompanies it. Record
  only aggregate observations, never mail or identifiers. If neither response differs
  by color, Gmail colored rows and color filters are unavailable: retain ordinary
  Starred, revise the feature scope accordingly and do not invent color labels.
  This live comparison has **not run**; the mappings below are conditional handling
  covered by synthetic fixtures, not evidence Gmail supplies these labels.
- **Delivery.** One pull request, in commits: this record, the engine and Gmail
  adapter, the desktop IPC and preferences, the folder tree and the other screens.

### Implementation

- **Engine.** `mailboxes` gains `kind` (NULL for a plain label; `category:<name>`,
  `star:<color>`, `important`, `chat`) and `color` (migration 0019, filled by the next
  mailbox synchronization). The label path is the label's name: providers write it with
  `/`, so the engine carries no separate path. A label lists itself and the labels whose
  names start with `name/` (matched ignoring case, so `a` does not list `ab`); a
  category lists the mailboxes' members that are also in the Inbox. Both go through one
  query that takes a set of member mailboxes (`json_each`) and an optional second
  mailbox the message must also be in. `Engine::folder_conversation_page` lists a path
  with no label of its own, and `ConversationScope::UnifiedCategory` merges a category
  across accounts. Kinds are provider bookkeeping, so they count with the role mailboxes:
  adding or moving to one is refused (`OrganizeUnavailable`).
- **Gmail adapter.** `CATEGORY_*` map to categories, `IMPORTANT` and `CHAT` to their
  kinds and the superstar labels to a star color. The glyph variants (`RED_BANG`,
  `BLUE_INFO`, `GREEN_CHECK`, …) take their color's star, because the interface has one
  star shape, if Gmail returns those memberships (not yet verified).
  [labels.list](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.labels/list)
  omits colors, so each user label is read with `users.labels.get`, sequentially through
  the existing account budget (one additional read and quota unit per user label per
  mailbox refresh). Failure aborts the snapshot rather than replacing colors with
  missing values. A label's `backgroundColor` is its folder color, independent of star
  color; Rust keeps it only when it is `#rrggbb`.
- **Desktop.** `lib/folders` holds the bracket rule, the visibility defaults, tree
  building, search, star colors and the category tab names as tested pure functions;
  the icon and color table is `components/sidebar/folder-icons.tsx` with `--folder-*`
  and `--star-*` tokens in `style.css`. Preferences gain `labelVisibility` (keyed by
  account and mailbox ID, which the engine keeps per provider label, so a rename keeps
  the choice) and `expandedFolders` (by path), each set by its own command so a stale
  Settings save cannot undo them. A folder with no label of its own is addressed by the
  `folder` search parameter; a merged category by `category`.
- **Differences from the interview.** A parent's unread count sums the per-label counts
  of the folders below it, so a conversation labelled in two sibling folders counts
  in both, as it already did in each label's own count. The palette finds a folder by
  typing its path (or "Starred: Red"); it has no `star:red` operator syntax. "Move to" is
  a mode of the label picker, not a new shortcut: the shortcut schema is Rust-owned and a
  command needs a binding decision of its own. A row shows a star when the message
  carries a colored star even if the provider did not also mark it starred.
- **Icons.** Social, Promotions, Updates and Forums use original users, tag, bell and
  messages icons (`packages/ui`), authored for Hotkey so no vendored source was added.
- **Performance.** The 100,000-message storage gate (`measure_mixed_load`, release)
  measured the conversation page at p50 75.7 ms against 69.3 ms in the earlier
  measurement; the unread-count query, which this change did not touch, moved from 64.5
  to 74.3 ms in the same run, so the difference is machine noise at the median. Builds
  were running beside it, so its tail (p95 859 ms) says nothing and the run must be
  repeated on an idle machine before a production performance claim.
- **Not done.** Editing label colors; the live star-color API comparison above; and
  manual keyboard, VoiceOver and live Gmail checks of the folder tree, Hidden list,
  picker and palette. A returned color-only membership is included in Starred even
  without `STARRED`; this is covered by synthetic fixtures, not live Gmail evidence.


### Folder review corrections — 2026-11-21

Migration 0020 marks existing role-less, NULL-kind mailboxes as unclassified. They
remain readable but cannot be add/move targets until the next successful mailbox sync
classifies them. This temporarily includes ordinary labels: the engine must not guess
provider meaning from identifiers, and the adapter clears the marker for real labels.
Virtual folders no longer also highlight Inbox.

Preferences use a separate byte bound derived from their collection caps, including
JSON escaping, so every validated folder collection can be saved; shortcut files retain
their 64 KiB limit. Unstarring clears ordinary and colored-star memberships in one
undoable operation and queues both removals for the provider. A color-only membership
counts as starred in message state. Reader and row visuals agree. Starred unread
counts use the same union, counting each conversation once even across messages in
different star mailboxes. While history is incomplete, an ordinary provider Starred
count cannot replace this union count; it uses local coverage like the Starred list.
The colored-star unread union has no new 100,000-message performance measurement. Label visibility
changes move focus to the account heading before the optimistic update removes a row.
Unknown stored mailbox kinds use the decoded label fallback for descendant selection.
Successful folder search scores remain nonnegative even near the maximum path length.


## Glyphs: the sender icon server — 2026-11-20

The user chose to build the sender-logo source as a separate open-source server,
**Glyphs** (`apps/glyphs`), settling the "Revisit with a relay or BIMI" notes in
[Sender icons — 2026-11-18](#sender-icons--2026-11-18) and in
[Structured senders, snippets and the reader](#structured-senders-snippets-and-the-reader--2026-11-19).
The full design is in [services/glyphs.md](services/glyphs.md); the dependencies it needs are
a proposal in [the Glyphs dependency record](archive/dependency-records.md#glyphs-sender-icon-server--2026-11-20), approved on 2026-11-21.

- **Source.** BIMI first, then the domain's own site icon, else nothing (the client
  keeps its monogram). The server fetches from sender domains so the desktop never
  does, which is why the removed direct `favicon.ico` fetching stays removed. Google's
  favicon service is not used again.
- **Trust.** BIMI is served when the domain publishes DMARC `quarantine` or `reject` and
  the SVG passes strict SVG Tiny PS validation; there is **no certificate (VMC/CMC)
  check in v1**. The logo is keyed to a domain whose DNS owner chose it, so an unverified
  logo can only misrepresent that domain's own brand. The server never sees a message, so
  the client was to show an icon only for a message that passed authentication
  (dropped on 2026-11-22, see [the client decision](#sender-logos-in-the-desktop-client--2026-11-21)). A
  certificate check is a later upgrade with no API change.
- **Key.** The exact domain, then the registrable domain from the Public Suffix List, as
  BIMI specifies. The site-icon step runs only on the registrable domain, a refinement
  that avoids fetching pages from sender subdomains.
- **Output.** One fixed 128×128 opaque PNG tile (revised 2026-11-22: it was transparent
  padding, never cropped; see [the design](services/glyphs.md#normalization)); bitmaps under
  64 px are rejected so a crisp monogram wins over a blurry favicon. SVG is never sent to
  the client, and SVG site icons are not used in v1.
- **Mailbox providers.** Consumer mailbox and ISP domains (Gmail, Outlook and similar)
  answer `404` without a lookup, so a person's address never borrows the provider's logo.
- **Privacy.** The server learns a domain and a network address and nothing else: no
  account, mailbox or identity. It never logs domains or client addresses, and its
  metrics are a closed set of types with no per-domain or per-client series. Responses
  are cacheable by domain. **The desktop feature will be opt-out** (on by default) with a
  Privacy toggle and an onboarding disclosure that a sender's domain is sent to a
  Hotkey-operated service. This is a user choice for convenience over the strictest
  default and is the one place this feature departs from the opt-in posture used for
  telemetry. The toggle and disclosure belong to the client work.
- **Client wall.** Requests must carry a `Hotkey Email/<version>` User-Agent or get
  `403`. It is a courtesy filter, not a security boundary; the rate limiter, cache and
  outbound limits provide the actual protection. No identity or token binds a request.
- **State and failure.** In-memory only. Hits are cached for 7 days, misses for 1 day,
  transient failures for about 5 minutes internally, and a stale hit is served for up to
  30 days past expiry when a refresh fails.
- **Operations.** A separate ops listener (loopback by default; it refuses to start on a
  non-loopback address without a bearer token) serves health, a JSON metrics snapshot and
  a self-contained, anonymous dashboard over 5-minute buckets for 7 days.
- **Delivery.** One draft PR carries the design, the dependency proposal, these records
  and then the implementation. The user approved the dependency table on 2026-11-21 and
  the implementation followed. Deployment and hosting are not decided and need their own approval, like the
  relay's.
- **Parked: Gravatar for personal addresses.** The user wants it considered later. It
  keys on a hash of the full address, so it would tell a third party a per-person
  identifier and not only a company domain. It needs its own decision and setting and
  probably a different path from Glyphs.

### Glyphs implementation notes — 2026-11-21

The server is implemented in `apps/glyphs` (see the [app README](../infra/glyphs/README.md)).
Decisions made while building it:

- **Dashboard access.** The dashboard page is static and holds no data, so it and `/healthz`
  are open on the ops listener; the bearer token protects `/metrics`, and the page asks for
  it (kept in memory only) when the server answers `401`. `/metrics?window=<seconds>`
  limits the history returned, and every history row carries every column so the single
  range control can scope all panels.
- **Pages are cut, not refused.** A page longer than 256 KiB is read up to the cap and
  searched for icon links; images and logos over their caps are still refused.
- **Site results are shared across subdomains** through a second cache keyed by the
  registrable domain, so a sender's many subdomains cost one page fetch.
- **DNS.** The system configuration is the default. `GLYPHS_DNS_SERVERS` names resolvers
  explicitly; there is deliberately no silent fallback to a third-party resolver, which
  would see every sender domain.
- **Live run.** A manual run against real sites on 2026-11-21 produced correct icons for
  github.com, paypal.com and linear.app (two through BIMI, one through a site icon) and
  for stripe.com, cnn.com, slack.com and dropbox.com (one through BIMI, the rest through
  site icons), mapped `mail.stripe.com` to `stripe.com`, and answered `404` for gmail.com
  and a nonexistent domain. The split by source comes from the anonymous metrics, which
  by design do not say which domain used which. It also found three defects the fakes could not
  (native TLS not selected, large pages refused, subdomains refetching), all fixed with
  regression tests. This is a development check, not production acceptance: no deployment,
  load, hostile-site or long-running evidence exists yet.

## Sender logos in the desktop client — 2026-11-21

The Glyphs server is deployed as a prototype at `https://glyphs.fly.dev`, so the desktop
client that the [Glyphs decision](#glyphs-the-sender-icon-server--2026-11-20) left open is
built. The user chose the Privacy placement below and approved the `ureq` scope in the
desktop crate on 2026-11-21.

- **Where it fetches from.** Desktop Rust, not the webview. The service answers `403` to
  anything but a `Hotkey Email/<version>` User-Agent, which a webview `<img>` cannot send.
  The webview receives a `data:image/png` URL, which its existing content security policy
  allows for images, so the policy did not change. The IPC command `sender_logo` takes an
  account and a message, never a domain: Rust reads the stored message, so the interface
  cannot be made to look up a domain it was not shown.
- **No per-message authentication gate.** **This supersedes the Glyphs decision's rule
  that the client shows an icon only for a message that passed authentication.** The user
  first chose to parse the receiving server's `Authentication-Results` and built it, then
  reversed that on 2026-11-22 once it was clear the server already requires the domain to
  publish an enforcing DMARC policy (`quarantine` or `reject`) before it returns a logo. The
  gate was removed (the parser, migration 0021 and the provider hook) because it duplicated
  that check, hid logos on all mail stored before it existed and on every message whose body
  had not downloaded, and needed a backfill. **Accepted residual risk:** the server judges
  the domain's policy, not each message, so a forged message that a provider delivers anyway
  (for example into Spam, or from a domain whose policy a provider does not enforce) shows
  that brand's logo. Hotkey does not suppress logos in Spam; add that if it matters.
- **The server's DMARC rule covers site icons too (2026-11-22).** A review found the
  enforcing-DMARC requirement applied only to BIMI logos; the site-icon fallback returned a
  logo for any domain, so the reasoning for dropping the gate was not true as built. The user
  chose to require an enforcing policy for site icons as well. A domain without one now gets no
  logo, which costs some smaller senders their logo. The desktop's Settings text and the
  module documentation were true only after this change.
- **More domains are sent.** With no gate, the domain of every sender whose message is shown
  in the reader is asked about, including spam, subject to the setting. Each distinct domain
  is asked once and remembered.
- **The setting.** `senderLogos` in `config.toml`, on by default (the opt-out posture the
  Glyphs decision chose), with a Settings > Privacy row that explains what is sent and a
  matching switch on the onboarding Appearance step as the disclosure. Rust checks it on
  every request, so a stale interface cannot send one.
- **Cache and limits.** In memory only: logos 24 hours, "no logo" 6 hours, a failure 5
  minutes, 512 domains, four lookups at once, and one lookup per domain however many
  messages ask. The server's own cache absorbs repeats after a restart. Fetches run on the
  blocking pool with a 3 second connect and 8 second total timeout, no redirects, no
  proxy, a 256 KiB cap and a PNG signature check. A failure is a missing logo and never an
  interface error.
- **Which server.** `HOTKEY_GLYPHS_URL` replaces the default; only `https`, or `http` to
  this machine for a local `cargo run -p hotkey-glyphs`, is accepted. The host is read from
  the parsed address and userinfo is refused.
- **Logo shape is the server's job.** Logos differ in shape (a dark rounded square, a narrow
  mark in transparent margins), so one tile style cannot suit all. The desktop first measured
  and fitted each logo on a canvas, then the user moved that to the server on 2026-11-22: it
  is done once per domain and cached, every client gets the same result, and the desktop only
  shows an image. The desktop's fitting was removed. The new output needs the server
  redeployed; until then the desktop shows the old transparent-padded PNGs.
- **Not done.** Internationalized sender domains are not looked up (the service takes
  punycode and the desktop has no IDNA conversion). The production host and domain remain
  undecided. The reader was run natively against a copy of a real Gmail profile on
  2026-11-21 and showed the logo in the header; no dark-mode, VoiceOver or Settings check
  was made.

## User-editable config files — 2026-11-20

Settings and shortcuts move out of `app_config_dir` JSON into two plain TOML files a
person can keep in a dotfiles repository. **This supersedes the storage location and
format in "Rust-owned preferences and honest Settings — 2026-11-19" and the "Specta
derives stay in the desktop adapter initially" note in the scaffold approval.** The
user chose each point below on 2026-11-20.

- **Files.** `config.toml` holds the portable settings: theme, density, animations,
  remote images and styles, mail notifications, sidebar layout, the developer toggles,
  the undo window and the three sync intervals. `shortcuts.toml` holds the shortcut
  `preset`, `singleKeys` and the sparse per-preset overrides. Each keeps its
  `version = 1` key and the 64 KiB cap. The last viewed account and the folded sidebar
  sections are machine-local (they hold local account ids), so they move to
  `state.json` in `app_config_dir`; their commands keep their names, and saving
  settings still never touches them. The old `preferences.json` and `shortcuts.json`
  are not read, moved or deleted: the app is in alpha and nothing is migrated.
- **Location.** `HOTKEY_CONFIG_DIR`, else `$XDG_CONFIG_HOME/hotkey` when absolute, else
  `$HOME/.config/hotkey` on macOS and Linux or `%APPDATA%\hotkey` on Windows.
  Development builds use `hotkey-dev` as the folder name, so `bun run dev` does not
  rewrite the files in a real dotfiles repository unless `HOTKEY_CONFIG_DIR` names
  that repository. The override applies to both builds.
- **A crate, not the desktop app.** `crates/dotfiles` (package `hotkey-dotfiles`) owns
  the file mechanics, the `Preferences` and `ShortcutConfig` schemas with their
  validation, the stores, the path rules and the default templates, so another front
  end can reuse them. It has no Tauri and no async runtime: blocking I/O, plain
  mutexes never held across an await. Desktop Rust keeps the IPC commands, the
  `spawn_blocking` wrappers and the mapping to the engine's sync settings.
  `AGENTS.md` says so. The crate does not depend on the engine, which would pull its
  storage stack into a reusable crate: it keeps the engine's defaults and the undo cap as
  constants, and a desktop test pins each one to the engine's own value. Generated
  TypeScript types come from an optional `specta`
  feature on the crate that the desktop app enables, so there is one schema and no
  mirrored copy to drift.
- **Symlinks.** A symlink to a regular file is followed, and the temporary file is
  written next to the real target before the rename, so a stow or chezmoi link
  survives. Only these two files follow links; the rest of the app's storage keeps
  refusing them.
- **Edits keep the person's file.** A save compares the submitted values with the
  in-use snapshot and applies only changed fields to a fresh disk read. Shortcut
  overrides removed from that snapshot are explicit removals; overrides newly added
  outside the app survive unrelated saves. `toml_edit` keeps comments, ordering and
  spacing, including comments inside binding arrays. Shortcut saves return the merged
  state, and delayed focus reloads cannot replace a newer cache update.
- **A broken file is never overwritten.** An invalid file (bad TOML, a value outside
  its limits, an unreadable or oversized file) runs on that file's defaults for the
  session, refuses saves to it, and shows a banner with the path and the key or line,
  never raw parser output. "Reset to defaults" first copies the file to `<file>.bak`,
  replacing an earlier regular backup but refusing a symlink at the backup path.
  Each file fails alone: a broken `shortcuts.toml` does not
  stop settings, and the reverse. Unknown keys are ignored and listed as a warning; a
  wrong value for a known key makes the file invalid.
- **Reloading without a watcher.** When the window regains focus the interface calls
  `reload_config`. Rust compares each file's bounded contents and metadata with its
  snapshot, so timestamp-preserving dotfiles edits are detected. It parses what changed
  and returns which files changed and their status; the query cache follows, and a short "Settings reloaded" notice (announced through a live
  region) appears only when something changed. No file watcher is added.
- **Default files.** Each file's template ships in the crate, shows every setting with
  its default and accepted range (every shortcut command, commented out), is written on
  first launch only when the file is missing, and is the file people copy from the
  repository. A test keeps each template parsing to the defaults and naming every
  field. A template that cannot be written (a read-only directory) is reported in the
  banner; the app still starts on the defaults.
- **Dependencies.** `toml_edit` for parsing and in-place edits, in the new crate only;
  see [dependency approvals](archive/dependency-records.md#dotfiles-crate-dependencies--2026-11-20).

## Notification content, clicks and permission — 2026-11-22

The user chose these for the opt-in mail alerts. They supersede the earlier rule that
alerts carry no sender or subject.

- **Content.** One new message shows its sender (display name, else address) as the title
  and its subject as the body. Several messages, or mail from several accounts, show
  "N new messages". Message text is never shown. Sender-controlled text has control
  characters stripped, whitespace collapsed and its length bounded. The cost is accepted:
  mail metadata can remain in the system's notification history and on the lock screen.
  Settings say so.
  No release has shipped with generic alerts and the preference defaults to off, so the
  wider content needs no separate consent step or migration. Revisit this if a build with
  generic alerts is released first.
- **Clicks.** One message opens its conversation; a burst opens the Inbox. The target
  rides in the alert, Rust focuses the main window and emits `notification-opened`, and
  the page replaces the whole search with the merged Inbox, selecting the conversation
  named by a `thread` search parameter. An unreadable target opens the Inbox. A
  conversation outside the loaded page selects nothing and shows a notice, so no unrelated
  conversation is shown or marked read. With nothing selected, list navigation stays
  available: `next` and `first` select the first row, `previous` and `last` the last, while
  reply, forward and the message actions stay unavailable until a row is selected.
- **Rate limit.** At most one alert a minute. Mail that arrives meanwhile stays in the
  engine's bounded queue (128) and joins the next alert. The interval is also checked at
  delivery; mail claimed in a cycle that began while alerts were off is dropped if it
  would break it. Click reporting costs one waiting thread per alert on macOS and
  Windows. `mac-notification-sys` ends that wait when the user acts on or dismisses the
  alert or it leaves Notification Center, with no timer, so the rate limit alone does not
  bound the threads of alerts nobody handles. The user chose a cap: a launch tracks at
  most 64 alerts on macOS and Windows (not Linux, where the session bus is shared) and a
  click gives its slot back. At the cap alerts pause without claiming mail, Settings says
  so, and a click or a restart resumes them; the test alert counts too. Dismissals are not
  visible to Hotkey, so the count is conservative.
- **Permission.** `tauri-plugin-notification` always reports `Granted` on desktop, so
  Hotkey cannot read or request macOS authorization. Settings offer a test alert and
  the system notification settings instead. Reading the real state needs native
  `UNUserNotificationCenter` code with FFI and is a separate decision.
- **While quit.** Not required now. Alerts stop when Hotkey quits. Revisit with the Gmail
  push relay and a background-process design; closing the window still quits the app.
- **Sound.** Every alert, including the test alert, plays a sound. macOS plays the bundled
  `new-mail.caf` sound (the name needs its extension), `sounds/new-mail.caf` placed in the app's `Resources` by `tauri.conf.json`
  (see [dependency approvals](archive/dependency-records.md#notification-sound--2026-11-24)).
  The user chose macOS only, so Windows keeps the system `Default` sound and Linux and
  BSD the `message-new-instant` theme sound. There is no Hotkey setting; the system's
  per-app notification settings and Do Not Disturb decide whether it plays.
- **Dependencies.** No new crate; see
  [dependency approvals](archive/dependency-records.md#notification-click-handling--2026-11-22).

## Shared release version sequence — 2026-11-22

The user approved plain versions starting at 0.1.0, one increasing nightly/stable
sequence, patch bumps for normal changes and minor bumps for declared breaking
changes; 1.0 is reserved for public M3. Stable promotes the exact tested signed
nightly without rebuilding. Automatic nightly checks run daily, eligible 72 hours
after the last successful nightly with relevant main changes; failures retry without
resetting that interval and manual builds can run earlier. Docs-only changes skip.
Repository-owned scripts replace any release-please plan. Private source/releases,
self-signed macOS feasibility gating, separate updater signatures and the singular
`update.hotkey.email` endpoint supersede conflicting earlier policy here.
See [release procedure](releasing.md) for allocation persistence, publication
reconciliation, immutable artifact promotion, interfaces and outstanding server
contract mismatches. Signing, desktop updater and hosting are separate scopes.

## Continuous message list — 2026-11-22

The user chose to replace the previous/next page footer with one continuous
timeline for every conversation list (single-account mailboxes, the unified "All
inboxes", unread-only, labels and folders). The engine's keyset cursors are
unchanged; this is a design decision, and implementation details are tracked
separately. Search keeps its explicit "Show more": its results are a bounded,
ranked set. The list stays a timeline; pressure to clear the inbox waits for any
later AI-assisted triage.

- **Orientation.** The footer keeps a quiet count ("125 of 8,431"). The bottom shows
  "You've reached the oldest message", or "Older mail is still syncing…" while any
  account in the list is still downloading older mail, including in "All inboxes".
- **Loading.** The next page loads ahead, about 10 rows before the end, so a normal
  session shows no loading state. A held key that outruns it stops the selection on
  the last loaded row under an inline "Loading…" row and never skips or wraps. A
  failed load shows an inline "Couldn't load older conversations" row with Try
  again; loaded rows and keyboard navigation keep working.
- **Stability.** New mail never moves scroll or selection; an "N new" indicator
  appears instead, and rows slide in directly only when the list is at the very top
  with nothing selected below. Loaded rows are never dropped while the list stays
  open; a list or filter change, or a refresh, resets it. Opening and closing a
  thread leaves the list unchanged; switching mailbox and returning starts at the
  newest row.
- **G then G (supersedes the "current list/page" wording above and in the
  [shortcut system](shortcut-system.md)).** It selects and scrolls to the newest row,
  absorbs pending new mail, and keeps the loaded rows. It is the only keyboard route to
  the "N new" indicator; the indicator is also clickable. No shortcut is added.
- **Removing a row.** The selection moves to the next older row (the previous row at
  the end), the gap closes at once and undo restores the row in place. Exits animate
  in about 150–200 ms and overlap; animation never blocks input. New rows slide in at
  the top, older pages appear without animation, and reduced motion makes every
  change instant.
- **Accessibility.** The listbox exposes the true position and total ("120 of 8,431")
  to VoiceOver. Page loads are silent; load failure, the end and syncing states, and
  an archive with its undo are announced. Focus never moves when rows load.
- **Acceptance.** On the 100,000-message dataset while sync runs, J/K and scrolling
  show feedback within 50 ms with several thousand rows loaded, and held-key
  navigation does not reach the unloaded tail in normal use. Hardware, OS, build mode
  and dataset are recorded. Windowing of loaded rows is added only if these numbers
  fail.


## Account identity and the account-scoped sidebar — 2026-11-23

Accepted after a long design interview with the user. It replaces the two sidebar layouts
and the Labels page. Implemented in one pull request, in small commits.

**Account identity**

- Each account has a **name, a color and an icon**, set after it connects and editable later.
  They live in the shared application database (`accounts` table, migration `0002`:
  `name`, `color`, `icon`, `position`, `connected_at`), not in the dotfiles. **This departs
  from "the `dotfiles` crate owns user-editable config"**: the identity belongs to the
  account's lifetime, disappears with its row and is never reused with its ID. Names are
  unique ignoring ASCII case, 1–40 characters, no control characters.
- Rust owns the closed sets: ten swatches and the provider logo plus 24 icons, stored as
  keys. The interface maps them to `--account-*` tokens and vendored Remix Icon SVGs. No
  emoji and no free color picker.
- **Defaults** are written in the same step that creates the account: the first account is
  "Personal", the second "Work", then "Account N", skipping names taken; the color is the
  provider's (Google red, Microsoft blue, IMAP green) or the next free swatch, never guessed
  from the email domain; the icon is the provider's. Existing accounts were backfilled by the
  migration the same way, without replaying the dialog.
- **The dialog is enforced** after a new connection (onboarding and Settings): prefilled, it
  can be accepted with Continue and cannot be dismissed otherwise. Reconnecting an account
  that exists does not show it. Settings reuses the editor, with Cancel. The icon is chosen in
  a grid during connection setup. For existing accounts, the Settings icon tile
  opens the command palette at icon selection for that account. The palette presents searchable
  grids of icons and colors in sequence. Choosing the color applies both.
- **Order** is the person's, stored as `position`, edited by drag and drop in Settings with a
  dependency-free sortable (grip handle, pointer drag, and Space, arrows, Space, Escape from
  the keyboard with announcements). It drives the selector, the status list and the account
  shortcuts. New accounts go last.

**Sidebar**

- Top to bottom: Compose, the account selector (**All Accounts** or one account, hidden with
  a single account) as a dropdown menu as wide as Compose and right under it (the shadcn
  `dropdown-menu`, added with the pinned CLI), seven fixed rows (Inbox, Starred, Drafts, Sent, Archive, Spam, Trash),
  and below them the **folders the person made** (excluding paths with bracketed provider/tool segments; no divider line), with a ghost `folder-add`
  button.
  Provider bookkeeping (Gmail categories, Important, Chat, colored stars, All Mail) and names
  with a bracketed segment are not listed, and there is no setting to show them yet.
- The scope is saved in the machine state (`lastViewedAccountId`; `null` is All) and restored
  on launch. A removed account falls back to All. Viewing another account's folder never
  changes the scope. Under All Accounts the Inbox is the merged Inbox, role rows merge their
  role across accounts with summed counts, and Drafts open the account viewed last (drafts
  are per account).
- **Folder rows.** Every folder is `folder-2-fill` (`folder-open-fill` while open), in the
  label's own color, else the account's. Under All Accounts every account's folders are
  listed, grouped by account in the person's order, and a tooltip names the account. Rows carry
  no badges, only the unread count. Clicking the
  icon toggles, the name navigates, arrow keys expand and collapse, children animate. A folder
  is one row: the icon, name and count are inside the same button. Showing a folder inside
  others opens the ones above it once; after that they open and close only by hand. The list
  scrolls on its own and fades into the status line. The Commands button is gone from the
  sidebar: the palette is opened with its shortcut.
- **Status line.** One gray line above the build label, shown for one account too, with a
  quiet dot. A single account reads in its own words ("Up to date", "Syncing"); several are
  counted, most urgent first: "N need attention" (red text), "N syncing" (pulses), "N offline",
  "N connected". A disconnected account never warns. Each account's own state is in Settings →
  Accounts; `lib/account-standing` supplies the same words to both. The hover list of accounts
  was removed.
- **List heading.** The mailbox icon slides in on hover; with the sidebar closed it stays, and
  under one of several accounts the heading reads `(account) Personal / (icon) Inbox` with the
  account opening the same selector.
- **Shortcuts.** `showAccount1` … `showAccount9` (Option or Alt plus the digit) and
  `showAllAccounts` (Option or Alt plus 0) join the Rust-owned schema, read from the physical
  digit key because the layout types a symbol. This relaxes the earlier rule that all Option
  combinations are left to text input; only these bindings, which never resolve in a text
  field, are allowed. Go-to commands follow the scope. The palette names each account.

**Folders, one concept on every provider**

- The interface and engine say **folder**; "label" stays inside the Gmail adapter. The provider
  trait is `create_folder`, `rename_folder`, `delete_folder`, `supports_folder_management`;
  the IPC commands are `create_folder`, `rename_folder`, `delete_folder`. A folder provider
  (one folder per message) manages folders like a label provider.
- **Move to folder** (`moveToFolder`, `V`) replaces the label picker's Add and Move modes: it
  is `Change::MoveToMailbox`, which leaves the Inbox, Spam and Trash and keeps other labels on
  a label provider, and replaces the folder on a folder provider. `L` is retired.
- **Deleting never deletes mail.** A label is taken off its messages; on a folder provider the
  adapter moves the messages to the Archive, local membership follows once the provider
  agrees, and the delete is refused (`FolderRejected`) when there is no Archive. Subfolders
  are deleted deepest first; renaming a folder renames the folders inside it.
- **Missing roles on a folder provider** (an IMAP server with no Archive) are resolved by the
  adapter in this order: the declared special-use flag, a well-known name, and otherwise the
  mailbox is created on first need after a one-time confirmation per account; a refusal fails
  visibly and puts the account in "needs attention". No IMAP adapter exists yet, so this is
  contract and not code; the fake provider covers a server without an Archive.
- Creating, renaming and deleting stay synchronous provider calls (no offline queue); the
  controls are disabled with a reason for an account that is offline, disconnected or needs to
  reconnect. Folder actions are in the sidebar: a ghost button creates, and a **native** menu
  (Tauri's menu API, so the system draws it) offers New subfolder, Rename and Delete on
  right-click, the menu key or a hover button. Creating, a subfolder and renaming share one
  name dialog (with an account field under All Accounts), not an inline field.

**Settings → Accounts**

- Add account (`user-add`); per row the grip, a small square with the icon in its color (a
  button that opens the palette's icon step for that account, followed by its color step), the
  name (edited in place with the shadcn.io `Editable`), the address, a short status line,
  Connect, Reconnect or Disconnect, a
  danger-variant Remove (`user-unfollow`) and a chevron that points left and turns down when
  open. The chevron opens only the provider, first connection time and the counts of mail
  received, sent and caught as spam by the provider's filter, from the new local `account_stats`
  query. What Hotkey has sent to the provider (undo, retry, discard) moved to its own
  **Settings → Mail changes** section; the sidebar's attention link and the send notice open it. The counts are of mail on the device, so they read "so far" until the
  history has arrived. Removal is blocked while a send is uncertain.

**Dependencies and attribution.** Twenty-nine Remix Icon v4.6.0 SVGs (an approved source) were
vendored with their hashes in `packages/ui/THIRD_PARTY.md`, and the shadcn `dropdown-menu` and
`popover` were added with the pinned CLI. At the user's explicit request two components from
shadcn.io (MIT; a free account token is needed to download them) were vendored, which added
the exact dependencies `@ark-ui/react` 5.40.1 (Editable) and `tailwind-variants` 4.0.2
(Status), see [dependency approvals](dependencies.md). Menus and popovers fade in with
one small keyframe in `packages/ui`.

**Not done.** Emoji, free colors, editing a label's color, showing provider labels again,
account reordering by the palette, a merged Drafts list, an IMAP adapter, native keyboard,
VoiceOver and live Gmail checks of the new surfaces, and the native menu's behavior in a
release build.

## Account interface refinements — 2026-11-23

The user explicitly removed the Mail changes section from the app. Remove its
settings navigation, screen and links; durable engine queues and the safeguards
against retrying uncertain sends remain. Delivery notices direct users to check
the provider's Sent mailbox before retrying. This supersedes earlier decisions
that put organizing and outgoing recovery controls in Mail changes. A persistent
replacement for those controls is not part of this UI request.

Parent folder rows toggle their children; leaf rows navigate. Account settings
show status beside the address, with no expandable facts or statistics. The icon
picker keeps its grid visible and anchors color choices above the selected icon.

## Account presentation polish — 2026-11-23

The user clarified that color choices should overlap the selected icon along the
z axis, rather than sit vertically above it. The nested color popover is centered
on its trigger and shifts within the viewport. Account settings show an outlined
editable name and address together, with status above the actions in a separate
aligned column. Sidebar account status rows use the same neutral icon treatment
with name, address and state. The footer fades the list out before restoring its
summary. Nested folder glyphs switch without animation. The collapsed-sidebar
header uses a compact, aligned account / mailbox breadcrumb with less left inset.

## Review recovery corrections — 2026-11-23

Mail changes stays removed. The account-removal dialog instead lists persisted
unresolved sends and lets the user record confirmed delivery or keep an uncertain
message as a draft. It blocks deletion while delivery is still in flight or
uncertain; cancellation preserves the sending row for the worker's next lookup.
Folder-deletion receipts carry replacement server locations, persisted atomically
with membership removal. Late outbox acknowledgments cannot re-add deleted mailbox
IDs and preserve Archive for messages moving into the deleted folder.

The user requested stopping the review loop after the current findings are handled
to concentrate on quick UI changes. Do not request another review round as part of
this follow-up; keep the PR draft and hand it back after verification and push.

## Reader builds nearby conversations ahead — 2026-11-24

The user wants conversations near the selection to open already rendered, not only
ones already visited, because the mail is read from the local database and a half-second
build-up on first view is noticeable. This resolves the open product question in the
[reader render note](archive/reader-render-smoothness-research.md): the reader builds the two
conversations on each side of the selection out of sight, through the same frames and
the same remote-content settings as an opened message. With remote images or styles on,
that can fire tracking requests for mail the person has not opened, and a neighbour whose
body has not downloaded has it requested. Only the nearest neighbours are built, once the
selection has rested 110 ms, so a steady pace stays ahead of it and a held key, which repeats
faster, builds nothing; the set is bounded. Scripting stays disabled and the frame sandbox
and policies are unchanged. A privacy setting for building ahead remains open if this proves
unwelcome.

## Context-aware palette, reminders and on-device suggestions — 2026-11-24

The user wants the command palette to be the core of the app and to reach the level of
Superhuman's: it offers the next useful action for the selected conversation, not a
fixed list. Superhuman's public design post (Oct 2021) describes default scores that
decide the empty state (most commands hidden until typed, about five shown), per-command
scale multipliers, aliases shown in the label and context-dependent availability. It does
not describe snooze or content-derived suggestions, so those follow the user's description
and are not claimed to match Superhuman.

**Palette ranking.**
- Rows are ranked by a score: a gate, then a base weight, a state boost and a match score.
  A command that does not apply is dropped. A disabled one is dropped for an empty query
  and, for a typed one, kept below every enabled row with its reason.
- The ranked items are a union of commands and suggestions from providers, so dynamic
  suggestions are first-class rows. The empty state shows six rows, the last cut off to hint
  at more; typing lifts the cap.
- Titles follow state ("Mark as unread", "Unstar", "Not spam"). Archive is titled
  "Mark done" and keeps "Archive" as an alias. Shortcut IDs and the persisted schema do
  not change.
- Usage ranking (frecency) is deferred until the weights have been used.

**Reminders are core** and supersede the earlier deferral of snoozing.
- A reminder is local to Hotkey. The provider is untouched and the conversation is hidden
  from the local Inbox view. Losing local state returns the conversation to the Inbox, so
  a lost reminder fails safe. Gmail on the web keeps showing it.
- A reminder belongs to a whole conversation and one account. It can be set only on a
  conversation that is in the Inbox (decided 2026-11-25), so a reminder never describes mail
  that is already done. The sidebar lists one "Remind Me" entry after Starred, only while a reminder
  exists, across accounts like "All inboxes". Its badge counts reminders due now.
- A due conversation appears in a pinned "Reminded" section at the top of the Inbox, not
  by re-sorting the list, so keyset pagination is unchanged. It leaves the section when
  opened (a click or Enter, not moving through the list), marked done or when its reminder
  is removed. A new reply returns it at once,
  unread, and clears the reminder. A reminder ends without firing when the conversation is
  archived, trashed or marked done anywhere.
- Reminders fire while the app runs. Reminders missed while it was closed appear at launch,
  ordered by their original due time, with one summary alert. Reminder alerts share the
  opt-in `mailNotifications` setting and its durable claim before delivery, and are
  coalesced. Their content is a reminder-specific rule, separate from the mail alerts
  of the [2026-11-22 decision](#notification-content-clicks-and-permission--2026-11-22),
  which show the sender and subject of a single new message: a reminder alert is generic
  ("N reminders are due") and shows no sender or subject. Whether a single due reminder
  should show its subject instead is open.
- Setting one is a second palette step with presets (later today, tomorrow, this weekend,
  next week, in a month) and a live parse of what is typed. Date-only input means 9:00; a
  time alone means its next occurrence. Weekdays, months and relative words may be
  shortened to three letters, "a" and "p" stand for am and pm, and durations read as "2h"
  or "in 3 days". Numeric day/month forms such as "12/3" are refused because they are
  ambiguous.
  Setting a reminder is undoable, and a reminder can be changed or removed.
- Superhuman-preset keys: `h` for Remind me and `g h` for Remind Me; the Gmail and Outlook
  presets ship them unbound. The Superhuman keys were checked against its Mac keyboard
  reference v8: `H` Remind Me (Snooze) and `G` then `H` Go to Reminders.

**Suggestions from message content.**
- An engine signals layer runs plain extractors on every message when its body completes,
  with a stored extractor version, lazy recomputation and a bounded, cancellable backfill.
  Only the newest message of a conversation counts, with quoted text and signatures
  removed. Test fixtures are synthetic.
- Suggestions are shown with a short plain-text evidence snippet and a marker that tells
  them from commands. A suggestion only acts when chosen.
- Dates: a typed date follows the user's locale. A date found in a message that can be
  read two ways produces no suggestion.
- Join meeting is offered only for an allowlist of hosts (Zoom, Google Meet, Microsoft
  Teams, Webex). Copy verification code clears the clipboard after a short time and never
  logs the code.
- Unsubscribe runs instantly, with no confirmation. It runs only the one-click `https`
  form (RFC 8058) automatically; `mailto:` goes through the send path so the undo-send
  window applies; a plain link opens in the browser. Non-`https`, loopback and
  private-network targets are refused, the result always shows in a toast and no address is
  logged. It makes no mailbox change of its own.
  - **Network rules as built:** the desktop reads the method from the engine, never from the
    interface. A one-click request goes only to an `https` address without user information on port
    443, and sends `List-Unsubscribe=One-Click` as a form `POST` with no proxy and no redirects (a
    redirect counts as rejected). Name resolution is checked when the connection is made: if any
    resolved address is loopback, private, link-local, shared (100.64/10), multicast, reserved or
    documentation space, or an IPv4-mapped form of those, nothing is sent. The request has a 5 second
    connect and 10 second total limit. It cannot prove the message was DKIM-signed, as RFC 8058
    expects; the sender's authenticity is the user's to judge before choosing the row.

**On-device model** (resolves part of the AI deferral in the specification).
- Apple's on-device model is an optional layer on the deterministic extractors, never the
  only path for a feature, and the palette works without it. Extraction stays on the
  device: no cloud inference, no message text in logs or diagnostics, and one setting turns
  it off. It reads message text and suggests; it changes no mailbox without the user's
  click. This is allowed before the AI milestone.
- It is on by default when the OS provides it. Its results are cached per message in the
  account database and purged when the setting is off or the message is deleted.
- It runs only for the selected conversation plus a small prefetch, one request at a time,
  400 ms after the selection stops changing, with a two-second budget, and cancels when the
  selection moves. It names a phrase and its intent; deterministic code resolves the date,
  and unresolvable output produces no suggestion. A working indicator shows in the palette
  and in the reader.
- The bridge is a small Swift package behind a C interface, built by `build.rs` only when
  the SDK supports it and replaced by a stub otherwise, with unsafe code isolated in one
  crate. It adds no third-party crate. That setup still needs the repository's dependency
  proposal before any code, and the framework's Swift-only API is to be confirmed against
  Apple's documentation.

**Delivery order.** A palette scoring and state-aware titles; B the signals layer;
C reminders end to end; D date detection (plain code, then the model) with attachments,
search from sender and Join meeting; E Unsubscribe, Add to calendar and Copy code;
F RSVP. The integrations that read message content or contact senders (meeting hosts,
unsubscribe, calendar, codes) are marked on the roadmap for a later review to make them
stronger and more reliable.

## Alert clicks open the narrowest view — 2026-11-24

The user found that clicking an alert always landed on All Inboxes. This supersedes the
**Clicks** rule in [notification content, clicks and permission](#notification-content-clicks-and-permission--2026-11-22).
A click opens the narrowest view its mail allows: one message selects its conversation in
its account's Inbox, a burst from one account opens that account's Inbox, and mail from
several accounts opens the merged Inbox. The stored account scope is not changed by a click.
The test alert and an unreadable target still open the merged Inbox.

## Opening a conversation waits for less — 2026-11-24

The user found a long delay between selecting a message and seeing it, after the reader began
building the next conversation out of sight. This supersedes the 800 ms cap and the blanket
120 ms settle in [reader builds nearby conversations ahead](#reader-builds-nearby-conversations-ahead--2026-11-24).
Only stepping with next and previous rests 120 ms before building, because that is where a held key repeats;
a click, an undo or an alert opens its conversation at once. Neighbours already held stay, but no
new one starts while a conversation is being opened, so it does not share the network with
them. The wait for a conversation's images is capped at 300 ms: an image that arrives later can
push the page down after it is shown, which is accepted in exchange for opening promptly. The
cap is `SWAP_CAP_MS` and can move if layout shifts prove more noticeable than the wait.

## Search across accounts — 2026-11-24

Accepted. This supersedes "search stays per account" in
[the unified Inbox decision](#conversations-unread-counts-and-the-unified-inbox--2026-11-19)
and in the grouped sidebar decision, which disabled the search box in merged views.

- **Scope follows the view.** Under All Accounts, and in any merged role or category, the
  search box searches every readable account; a view that names an account searches
  only that account, as before. Results still cover the whole account, never one mailbox.
- **IPC:** `search_all_mail(query, limit 1-99, unreadOnly, after)` wraps
  `Engine::search_unified` with the same validation as `search_mail`: queries over 256
  characters, limits outside 1-99 and malformed cursors fail with `invalidSearch`, and
  query text is never logged. Each hit carries its account. The cursor is
  `<arrival>.<account>.<message>`. `coverage` lists each searched account, and `complete`
  is true only when all of them are fully downloaded.
- **Same syntax as one account.** `search_unified` now reads `from:`, `to:`,
  `has:attachment`, `after:`, `before:` and `in:` words and returns one hit per
  conversation, through the parser `search_page` uses. An `in:` name is looked up in each
  account, and an account without that mailbox has no matches.
- **Coverage warning.** The warning names the accounts that are missing mail, each with
  its reason, instead of one account-wide sentence.
- **Caching.** Results sit under the shared unified key, so any account's change event
  refreshes them.
- **Not done:** manual keyboard, VoiceOver and live Gmail checks of this search.

## Version bump per approved PR — 2026-11-24

Accepted. This replaces the per-build allocation in
[the shared release version sequence](#shared-release-version-sequence--2026-11-22).

- **The version on `main` is the build version.** Each approved PR bumps it once: patch,
  or minor when the PR declares a breaking change. Docs-only PRs bump too.
- **Bump after approval, not during review**, as a final `chore(release)` commit on top of
  the latest `main`, so concurrent PRs do not conflict on the same lines. `bun run
  release:bump` edits every version location and runs the contract check.
- **Removed:** the reservation ledger, `allocate` and the breaking flag in build receipts.
  Eligibility, stable promotion and the publication requirements are unchanged except
  that a rebuild of an already-built version is rejected instead of consuming a number.
- See [release procedure](releasing.md#bumping-on-approval).

## Holding a list key rolls previews — 2026-11-24

The user missed seeing each message pass while holding J or K, which the reader stopped doing
when it began building a conversation only after the selection rests. This refines
[opening a conversation waits for less](#opening-a-conversation-waits-for-less--2026-11-24).

- **Preview from the list's own data.** While the selected conversation is not on screen and was
  not built ahead, the reader covers the conversation on screen with its subject, sender,
  avatar, time and snippet. No frame is built and nothing remote is requested for a row passed
  over, so the privacy and layout reasons for waiting still hold. The preview is hidden from
  assistive technology, and the conversation replaces it once it is on screen, which can
  change how the text looks.
- **Key repeat is not slowed.** A held list key keeps the system's repeat rate, and the
  reader's rest times stay at 120 ms and 110 ms. A throttle was tried and removed.
- **Build ahead in the direction of travel.** After stepping, the four conversations ahead are
  built instead of two either side, the same number as before. Stepping back builds the
  previous one afresh. With no direction known, as after a click, two either side are built.

## Clipboard guard for copied codes — 2026-11-24

The user approved the [clipboard proposal](archive/dependency-records.md#clipboard-guard-for-copied-codes): AppKit's pasteboard
through the already approved `objc2-app-kit`, no new third-party crate, and a 60-second
delay. A copied verification code is written by Rust, which records the pasteboard's change
counter and clears the clipboard after the delay only if the counter is unchanged, so a later
copy is never erased and the person's clipboard is never read. Quitting clears it at once
under the same condition. Cross-platform clipboard access, the concealed-item marker and the
native verification stay open. This supersedes the interim webview clipboard write.


## IMAP/SMTP ships in the first release — 2026-11-24

The user decided the first release includes generic IMAP/SMTP beside Gmail. This supersedes
the roadmap's M2/M3/M4 ordering and the spec's "follows the first Gmail milestone". Outlook
still follows. The plan is in [the IMAP/SMTP adapter plan](engine/imap-provider.md).

- **Release scope.** The first release needs the adapter's slices 1 to 6: read-only sync,
  organizing, SMTP sending, drafts and notifications. Cross-folder deduplication, the tuned
  cost model and the contract revision stay in M4. The Gmail work in M2 and M3 is unchanged and
  IMAP work stays additive, so it does not block it.
- **Crates.** `hotkey-imap` and `hotkey-smtp`. The engine gains no IMAP identifiers.
- **Transport and authentication.** TLS is required with validation on and no plaintext.
  Passwords or app passwords first; OAuth waits for the Outlook decision.
- **Sync.** One scope per folder with the location `(folder, UIDVALIDITY, UID)`.
  A validity change re-imports the folder and matches by `Message-ID` and header
  fingerprint. Three connections per account at most.
- **Writes.** `MOVE`, or copy plus `UID EXPUNGE`, and unsupported without either. A bare
  `EXPUNGE` is never used.
- **Counts.** The engine computes counts from synced state, so every provider follows one
  rule. This resolves the open IMAP question in the
  [engine completion plan](archive/engine-completion-plan.md).
- **Folders only.** IMAP keywords are not shown as labels in the first release.
- **Sending.** `APPEND` to Sent unless the server saves it, deduplicated by `Message-ID`,
  with the existing uncertain-send recovery.
- **Autoconfig.** Wanted early: a built-in table, the domain's own files, then `SRV`
  records, with the Mozilla ISPDB only after consent.
- **Tests.** An opt-in local Stalwart server, which is AGPL-3.0 and run as a separate
  test process only, plus transcripts for what it cannot cover. Ordinary tests stay on
  fake providers.
- **Client.** `async-imap` with `CONDSTORE` and flag rescans is enough for the first
  release, so `QRESYNC` and `NOTIFY` wait. The dependencies were approved the same day, see
  [the approvals](archive/dependency-records.md#imapsmtp-adapter--2026-11-24).

## One toast stack for transient feedback — 2026-11-25

Floating feedback shares one stack from `@hotkey/ui`: mail actions, shortcut messages and key
sequence hints, delivery of a queued message and configuration reloads. Event handlers post
these to the app's toast manager. A notice that lasts as long as a condition, such as an
unusable configuration file, renders a `ToastCard` inside the same stack instead. Setup keeps
those file notices inline, above the choices they affect. Messages that belong to a form or
list stay inline. Motion is CSS only and follows both reduced-motion settings.

## Selecting several conversations — 2026-11-25

The user asked to select several conversations from the list and apply one action to all of
them. This extends the single-conversation undo of
[organizing commands](#organizing-commands-in-the-desktop--2026-11-18).

- **Batch command.** `organize_threads` applies one change to up to 500 threads. It rejects an
  empty batch, an oversized one and an undo as the change. Duplicates are applied once.
  Threads run one after another, each recorded by the engine before the next starts. A thread
  that fails is reported in `failed` with its typed error and does not stop or revert the rest.
  The list splits a larger selection into requests of at most 500 and joins their outcomes; if a
  later request fails, the earlier outcomes are kept. A transport failure, of the first request too,
  leaves that request's outcome unknown because its response was lost, and the requests after it
  are reported as not changed. A typed rejection is known not to have applied: a first one fails
  the action as usual, a later one reports its threads as not changed.
- **One undo group.** The outcome returns every recorded undo request. The list keeps them as
  the latest change, so one undo reverses the whole batch, within the receipt retention gap below. It stays single-level and open
  inbox only. No engine outbox group was needed: the engine already records one undoable
  operation per message, which is the grouping `organize_thread` returns.
- **Selection model.** UI state in React: an anchor, a cursor and a set of conversation keys.
  Shift+J/K and `x` enter a persistent select mode where J/K extend the range from the anchor;
  Esc, an action, opening a conversation, a click or a change of view leaves it. Cmd+click
  toggles one row, Shift+click selects the range from the anchor, `Mod+A` selects the loaded rows.
- **Actions and picker.** Every action without a destination or the reader works on the
  selection. Move and label need a picker and wait for the command palette to serve as one.
  Read and star flip when every selected thread already has the state and otherwise set it.
- **No confirmation.** Bulk archive and trash do not ask, matching the single-row actions.
- **Key caps.** At the user's request the summary pane shows each action's key with the
  shadcn Base Lyra `Kbd` component, added to `packages/ui` from the pinned registry snapshot
  (hash in `packages/ui/THIRD_PARTY.md`). It has no dependency beyond the existing `cn`.
- **Undo reaches every operation.** Undoing a batch tries every request and keeps the ones the
  engine refused for another attempt, so one refusal does not block unrelated conversations.
- **Known gap: a lost response.** If the response to a batch is lost after some threads were
  recorded, the list has no grouped undo for them. Each stays an individual outbox operation
  that can be resolved there. A batch receipt persisted as threads commit is future work; the
  single-thread command has the same dependency on its response.
- **Known gap: receipt retention.** Each account's outbox keeps only its newest 50 synced or
  obsolete operations, whichever messages they belong to, and the table lives in that
  account's own database. A batch that records more than 50 operations in one account, all
  synced before the undo runs, loses the oldest reversals, which the engine then refuses and
  the list reports; so can a smaller batch once 50 newer operations of that account have
  synced. The retention rule predates batches. Retaining receipts for the whole undo window is
  future work with the batch receipt above.

Native context menus keep the most recent Tauri menu resource alive until
another popup replaces it. The platform popup can return before Tauri delivers
the queued item callback to the webview. Keeping one resource alive lets that
callback reach the app and bounds resource use when a menu is dismissed.

## Strict frontend folder structure — 2026-11-25

The user replaced the earlier rule that put all reusable logic in named `lib/`
folders. An audit found React hooks loose in component folders, exported from
provider files, and inside twenty `lib/` module indexes, so hooks lived in four
different kinds of places. The agreed rules, written into
[development](development.md#frontend-folder-structure--2026-11-25) and
AGENTS.md:

- `routes/` owns navigation, loaders, screen composition and the shared router
  configuration in `routes/router.ts`, which moved out of `lib/router` so `lib`
  imports no React components.
- Every feature folder holds its components, a `hooks/` folder with one React
  hook per `use-<name>.ts` file, `helpers/` with pure single-feature logic, and
  colocated tests. No hook is exported from a provider or component file.
- `lib/` holds only React-free logic shared by two or more features, imported
  by folder through an `index.ts` entry. Biome forbids `react` imports and
  TanStack Query hook imports under `src/lib/**`, keeping `queryOptions` and
  the client types allowed, which enforces the boundary instead of leaving it
  to review.
- The twelve loose files at the `components/` root moved: app-level pieces into
  `shell/`, theme and density context into `preferences/`, and settings-only
  files into `settings/`.

The migration moved the nine loose hook files, extracted the five provider
hooks, moved roughly forty query hooks out of the twenty `lib/` indexes into
the features that call them, moved the router configuration and test into
`routes/`, moved the sortable module to settings helpers and the markdown
preview component to the composer feature, and added an `index.ts` entry to
`lib/shortcuts`. The caller-less `useResolveMailOperation` was removed and the
one-module `lib/developer-tools` was deleted. Every step is a file move plus
import updates; no behavior changed. Each step passed strict TypeScript, Biome
and the 486 frontend tests, with injected violations confirming the Biome
boundary rules fire on `react`, TanStack Query hooks and `components` imports
under `src/lib/**`.

## Reader header appears on scroll — 2026-11-26

The user asked to remove the reader's top toolbar. An open message starts at its subject
with no header. Once the subject scrolls out of view, an animated header shows it over the
message, with the newest message's sender logo when there is one and no initials otherwise.
Reduced motion and the motion setting turn the animation off.

- The toolbar's Archive, Trash, Spam, Star, Move to folder and command menu buttons are
  gone. Their shortcuts and the command menu still run these actions, and the command menu
  shows why one is unavailable, which replaces the reader's note about disabled actions.
- A strip along the top of the reader, and the header while shown, still drag the window.
- The summary of a multiple selection keeps its header and buttons.

## Rich-text email composer — 2026-11-25

Supersedes the source-and-preview editing model in the
[Markdown composer decision](#markdown-composer-editor--2026-11-18).
The existing compose dialog gains one surface for editing formatted bodies in new
messages, replies and forwards. Support paragraphs, headings, ordered and bulleted
lists, quotes, bold, italic, strikethrough, inline code and links. Use cut and paste
to move content. Tables, inline media, task lists and block drag handles are deferred.

- **Keyboard.** Keep native text editing and rebindable compose commands. Markdown
  typing patterns convert in place and immediate Undo restores the literal input.
  Enter creates a paragraph or list item, exits an empty list item, or applies the
  active slash-menu option. Shift+Enter inserts a line break within a block. Tab
  remains available for focus navigation. A slash at the start of a block opens a
  filterable block menu. Arrows and Ctrl+J/Ctrl+K move down and up within that menu.
  Plain letters filter it. Escape dismisses the menu and preserves typed text.
  Applying an option returns focus to the body. The selection formatting menu is
  keyboard-accessible and preserves the editing selection as appropriate. Editor
  Vim modes are deferred to a future opt-in.
- **Content.** A link click positions the caret. Its controls can edit, remove or
  open it. Rich paste keeps supported formats and safe links, and plain-text paste
  is available. Reply and forward originals appear below the response as editable,
  visibly bounded content. Keep readable text, table reading order, safe links and
  available image descriptions. Convert incoming content through the supported
  schema and URL policy before it reaches the editor.
- **Drafts.** Hotkey owns a small versioned document format and adapts it to the
  editor. Version one uses an allowlisted semantic HTML fragment alongside its
  plain-text alternative in drafts and queued messages. This format is independent
  of Tiptap and is sanitized by the engine for local edits and provider imports.
  Known Markdown drafts open formatted. Ambiguous legacy bodies open
  as literal text with a Convert Markdown action. Opening a draft leaves its
  saved body intact. Keep the original through conversion until the revised draft
  is durably acknowledged. A Hotkey save and reopen preserves supported structure.
  Gmail drafts are readable and editable there. Reimport supported content from
  externally edited drafts using the rich-paste rules and existing conflict policy.
- **Delivery.** Rust owns MIME construction. Send safe HTML and a readable
  plain-text alternative automatically. Keep lists legible and include link URLs
  in plain text. Retain the existing durable save, attachment and send recovery flows.
- **Editor.** Tiptap is the selected production candidate, contingent on explicit
  [package approval](archive/dependency-records.md#tiptap-composer-proposal) and native
  prototype evidence. Test keyboard-only compose and reply, both slash-menu
  navigation paths, rebinding, menu and dialog focus restoration, IME, undo, paste
  and screen-reader access in the native desktop webview. Verify draft round trips
  and exercise large forwards before release. See the [editor comparison](composer-editor-research.md).

## Composer formatting, images and recipient completion — 2026-11-26

Extends the [rich-text composer](#rich-text-email-composer--2026-11-25) and replaces
its deferral of tables and inline images. Task lists and block drag handles stay
deferred; the maintainer declined checklists.

- **Formatting.** Add underline, dividers, code blocks, left, center and right
  alignment, tables, and text and background color from a fixed palette. The selection
  toolbar names each control and its shortcut in a tooltip. Table controls appear
  while the caret is in a table, where Tab and Shift+Tab move between cells.
- **Embedded images.** Paste, drop or pick PNG, JPEG, GIF or WebP files, up to 1 MiB
  each and 3 MiB per draft. The draft holds them as `data:` URLs, so saving, provider
  sync and Undo Send need no second store. The engine sends them as related MIME
  parts and restores them from drafts edited elsewhere.
- **Web images.** An HTTPS image is added only through Image from link. Neither the
  composer nor its HTML export requests it; the composer shows its address. Recipients
  load it from that server. Pasted web content and drafts edited elsewhere lose web
  images, so a quoted tracker is not carried along.
- **Outgoing markup.** The engine allows only the composer's elements, plain color
  values and alignment, and adds its own table, image and code styles when it writes
  the message.
- **Recipients.** To, Cc and Bcc complete from the newest 5,000 stored messages of the
  sending account. People written to rank above people who only wrote in. Spam, Trash,
  drafts and automated senders never written to are left out. Nothing new is stored
  and no contacts permission is requested.

## Composer inside the mail workspace — 2026-11-26

Replaces the compose dialog of the
[rich-text composer](#rich-text-email-composer--2026-11-25). The composer is a pane of
the workspace, not a modal.

- **Writing.** A new message opens Drafts, with the composer in the preview pane beside
  the draft list. Reopened drafts and messages taken back from sending open the same way.
  When Drafts was opened for a message from another screen, closing, sending or
  discarding in the composer returns there. Choosing a draft from the list ends that.
  Drafts reuses Inbox navigation and selection gestures. A row's trash button
  discards that row, and the trash shortcut and command palette can discard a
  selection. The palette suggests opening first. Send applies to one draft
  and uses the normal outbox and undo window.
- **Answering.** Reply, reply-all and forward put the composer in the message list's
  place, keep the original in the reader and respect the current sidebar visibility.
  The list keeps its position.
  Organizing the answered conversation waits until the composer closes, so the message
  beside the reply cannot change.
- **Leaving.** Esc dismisses an open menu first, then saves and closes the composer.
  Navigating elsewhere keeps the message, which Drafts then shows. While the composer
  is on screen, the editor uses the compose shortcut context and the focused
  draft list uses the list context. Outside the composer, mail shortcuts work
  as usual. Compose saves the open message and starts a blank one.

## Feature and fix version bumps — 2026-11-26

The user chose minor bumps for features and patch bumps for fixes. This supersedes
ordinary-change patch bumps in the shared release sequence and per-approved-PR
policy. Maintenance and docs still bump patch; declared breaking changes still
bump minor while below 1.0. Public M3 remains the gate for 1.0.

The approval-time bump automatically classifies the PR's commits against
`origin/main` (or an explicit `--base`). Features bump minor; fixes and maintenance
bump patch; breaking headers or footers bump minor before 1.0. Mixed PRs use the
highest applicable bump. Merge and release bump commits do not affect selection.
See [release procedure](releasing.md#bumping-on-approval).

## Folder workflows in the command palette — 2026-11-26

New folder, New subfolder, Rename folder, Delete folder, and Move to folder share
the command palette. Sidebar and context-menu triggers carry their account and
folder context. Commands use the active folder when applicable and prompt for a
target when needed. Creating a folder in All Accounts asks for an account when
more than one account can create it.

Folder names are entered in the palette input. Confirmation and retry are
selectable palette rows. Escape goes back one step, then closes the palette and
restores focus. Folder changes remain open while the provider responds. A failed submission preserves
the input. If creating a move destination succeeds and moving fails, retry
targets the created folder directly. Deletion still requires explicit
confirmation and explains what happens to mail and subfolders.

## Glyphs production hosting — 2026-11-29

The user chose to host Glyphs at `https://glyphs.hotkey.email` on their own VPS with
Dokploy, replacing the `glyphs.fly.dev` prototype. The Fly.io configuration is removed.

- **Deployment unit.** A Docker Compose file in `apps/glyphs`, with a health check,
  resource limits and a read-only, unprivileged container.
- **Proxy.** DNS points straight at the VPS and Dokploy's Traefik terminates TLS. The
  client address for rate limiting comes from `X-Forwarded-For`.
- **Operations.** The ops listener is published only on the VPS loopback interface and
  still requires its token; the dashboard is reached through an SSH tunnel.
- **Desktop default.** The desktop client asks the new domain.

This is configuration, not production acceptance. The deployment, the live domain and the
image build remain to be verified.

## Server-side apps live under infra — 2026-11-29

The user chose a top-level `infra/` folder, listed in the root Bun workspaces, for
server-side applications. Glyphs, the relay and the updater moved there from `apps/`,
which keeps the desktop client. The planned console will live there too. There is still
one lockfile per package manager and one root verification command. Earlier entries name
the old paths. Dokploy's Compose Path for Glyphs is now `./infra/glyphs/compose.yaml`.

## Glyphs stable release requirements — 2026-11-29

The user requires every check in the
[stable release checklist](roadmap.md#glyphs-stable-release) before Glyphs is stable.

- **Telemetry protocol.** Service metrics use OTLP over HTTPS with a separate credential
  per service. Export is off by default, never affects serving and carries metrics only,
  from an allowlist with no sender domain or client address. Settings and release flags
  are separate from telemetry.
- **Open.** The official Rust SDK or an OTLP/JSON exporter of our own, the production
  receiver and storage, the alerting and scanning tools, and the performance targets. Any
  new dependency or service needs approval.
- **Console.** It does not block this release. The built-in dashboard and its token stay.

## Glyphs hostile input limits — 2026-11-29

The [hostile input review](services/glyphs.md#hostile-input-review) found inputs that could
exhaust the server's memory or CPU. These fixes change behavior:

- **Dashed strokes.** A BIMI logo with any dash pattern is refused, and the domain falls
  through to its site icon. Bounding dash cost per file would be harder to verify.
- **Concurrency.** Two decode, render or parse jobs run at once, and one registrable domain
  can hold 8 of the 32 lookups. A burst of many subdomains of one sender can get `503`.
- **Links.** Icon and base URLs over 2,048 bytes are ignored.

## Glyphs API and metrics contracts — 2026-11-29

`/v1` now has a written [compatibility promise](services/glyphs.md#v1-compatibility-promise)
and metrics have a closed [contract](services/glyphs-metrics.md). Both describe existing
behavior and are held by tests. The promise binds later releases, so the user should
confirm its scope when reviewing it. [Operations](services/glyphs-operations.md) holds
the recovery procedures. The [tool proposals](services/glyphs-release-proposals.md) are
not approved.

## Rust dependency scanning — 2026-11-29

The user approved cargo-audit 0.23.0 (Apache-2.0 or MIT, `rustsec/rustsec`) to check the
workspace `Cargo.lock` against the RustSec advisory database. The
[workflow](../.github/workflows/audit.yml) builds it from crates.io with its locked graph,
on lockfile changes and daily, with read-only repository access and no secrets. It is not
linked into any Hotkey build. Building it costs CI minutes, and each run downloads the
advisory database.

- **Its own dependencies.** On this date its published lockfile had four vulnerabilities,
  in `quinn-proto` (two), `quinn-udp` and `url`, and ten warnings. The user accepted this
  for the CI-only scope.
- **Updates.** `url` moved to 2.5.9 (with `form_urlencoded` 1.2.3) for RUSTSEC-2026-0592
  and `cookie` to 0.18.3 for RUSTSEC-2026-0594.
- **Ignored.** [`.cargo/audit.toml`](../.cargo/audit.toml) ignores only RUSTSEC-2026-0459
  (CVE-2026-119375). The bundled SQLite 3.51.3 in `libsqlite3-sys` 0.37.0 **is still
  affected**: it can expose process memory when it opens a crafted database and
  write-ahead-log pair that a less trusted party could have written. The fix needs
  `libsqlite3-sys` 0.39.0 or later, which `sqlx-sqlite` 0.9.0 does not allow and 0.9.1
  does. That upgrade needs its own approval. Remove the entry with it.
- **Limits.** Unmaintained and unsound warnings do not fail the job. Debian packages in the
  Glyphs image, base images and JavaScript packages are not scanned.
- **Alternatives.** cargo-deny, osv-scanner and Dependabot alerts were not chosen.

## Glyphs metrics export — 2026-11-29

The user chose the official OpenTelemetry Rust SDK over an exporter of our own, and then
approved the [instrument names and units](services/glyphs-metrics.md#otlp-instruments), a
60-second interval and the [settings](services/glyphs.md#metrics-export). This closes the
exporter question in the release requirements above.

- **Dependencies.** `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1
  (Apache-2.0, crates.io, `open-telemetry/opentelemetry-rust`), Glyphs only, without
  default features: `metrics`, plus `http-proto` for the exporter. `opentelemetry-http`
  0.33.1 from the same project is also a direct dependency, for the trait that lets the
  exporter use Glyphs' `ureq` client with native TLS instead of adding `reqwest`. They add
  14 packages to the lockfile, including those four, all under permissive licenses, within
  the pinned Rust version. `zerocopy` is the only one of them with a build script.
  `http-proto` also compiles the SDK's trace support, which Glyphs does not use.
- **Risks.** The crates are pre-1.0, so upgrades can break. A scan on this date found no
  advisory for the added packages. Their source was not reviewed beyond the settings,
  environment, retry and shutdown paths Glyphs relies on.
- **Behavior.** Environment settings cannot add headers or redirect the export, because
  the transport builds each request itself. SDK diagnostics are not compiled in. Retries
  are off.
- **Collector.** OpenTelemetry Collector 0.166.0 (Apache-2.0,
  `open-telemetry/opentelemetry-collector-releases`) is approved for tests only, as the
  `otel/opentelemetry-collector` image pinned by digest, with its OTLP receiver and debug
  exporter. Its core configuration module versions include the fixes for the core
  advisories published at that date. The image was not scanned for vulnerable
  dependencies. It runs in CI and locally where Docker exists, and ships nowhere.
- **Alternative.** An OTLP/JSON exporter of our own would add no packages and leave
  encoding and the specification to Hotkey.
- **Open.** A shared metrics store for Hotkey services was recommended, kept off the
  Glyphs server, with a service name and credential per service and apart from product
  analytics. Neither it nor alerting is chosen or approved.

## Backend-neutral on-device AI — 2026-11-29

The user wants on-device model assistance to run Apple Foundation Models or a custom model
on macOS, Windows and Linux. This supersedes the Apple-only wording of **On-device model**
in the [2026-11-24 decision](#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24);
its privacy, budget, scheduling and cache rules stand. The design is in [on-device AI](ai/README.md).

- **Crates.** `ai` is mail-agnostic and forbids unsafe code. `ai-apple` holds the Swift bridge
  and the only unsafe code. `ai-openai-compat` talks to a loopback endpoint. The engine
  depends on `ai` alone; the desktop chooses backends.
- **Custom models** are an endpoint setting only: loopback addresses, checked on the
  resolved address, no redirects, no proxy, the key in the OS credential store.
- **Intents.** The model names one of `none`, `remind_to_reply`, `forward`, `open_link` or
  `copy_code` and a phrase that must appear verbatim in the cleaned newest message.
  Links come from a deterministic `https`-only extractor that refuses loopback and
  private targets, and codes from the signals layer. A payload intent with no payload
  gives nothing.
- **Palette weights** (desktop work still to come). A model-detected intent ranks above the
  predictive rows. Payload intents boost only with their payload; judgment intents
  (remind to reply, forward) boost on the model alone, are capped and never outrank a
  command the user already uses in that state. Order stays fixed while the palette is
  open; a late result applies the next time it opens.
- **Cache.** One reading per message, keyed by task version and a backend-and-model
  fingerprint; a change recomputes lazily and turning the feature off deletes every row.
- **Dependencies.** The engine adds `hotkey-ai`, `serde` and `serde_json` at the versions
  `ai` already uses; the backends' own needs are in their provider documents.
- **Deferred.** The writing helper, a streaming latency profile, per-script token
  estimates, and mail conformance fixtures for custom models.

## Hotkey console — 2026-11-30

The user agreed the console design through grilling, preferring the simplest design that
works. The [console design](services/console.md) records the result. This closes the open
metrics-store question in the [Glyphs metrics export](#glyphs-metrics-export--2026-11-29)
decision and builds on [Server-side apps live under infra](#server-side-apps-live-under-infra--2026-11-29).

- **Scope.** An internal app in `infra/console` for one team: service metrics and updater
  promotion. It has no public route and is not in the mail path.
- **Stack.** TanStack Start on Bun, `@hotkey/ui` for every component including tables,
  cards and charts, Better Auth with two-factor authentication and invite-only signup,
  Drizzle and embedded SQLite for auth only. No organizations plugin; Postgres and Turso
  are not used.
- **Metrics.** One VictoriaMetrics instance, 13 months of retention, reached only through
  a server-side adapter with named queries. Services push OTLP as Glyphs already does, and
  the relay and updater adopt the same exporter. This replaces an earlier idea of
  Prometheus scraping, which would have reworked the approved Glyphs exporter and needed
  every ops listener reachable. Bearer-token checking at the ingest edge is decided in M1.
- **Updater.** GitHub stays the registry. The console only promotes channels and versions
  by committing validated manifest edits through a repository-scoped token; git history is
  the audit log. The updater stays free of a database and signing key.
- **Adoption.** Read from updater counters by version, operating system and architecture.
  No client telemetry is added now.
- **Deferred behind evidence.** Hot changes, app telemetry and analytics, other databases
  and alerting. A telemetry service of our own is rejected; a maintained self-hosted
  product is the path if analytics with identifiers is ever needed.
- **Dependencies.** Approved by the user on 2026-11-30 at the pins in the
  [record](archive/dependency-records.md#console-proposal--2026-11-30): TanStack Start,
  Better Auth, Drizzle ORM, Drizzle Kit and VictoriaMetrics. The charting library and the relay and updater exporters get their
  own approvals with their milestones.
- **Runtime.** The M0 spike verified a Better Auth session round trip through TanStack Start
  on Bun with Drizzle and `bun:sqlite`.

## Console Glyphs history and ingest — 2026-12-01

The user approved the next console step, scoped to Glyphs because it is the only service
mature enough to connect. Relay and updater stay marked unavailable. This refines M1 in the
[console design](services/console.md#milestones).

- **Ingest edge.** `vmauth` v1.157.0 (approved, see the
  [record](archive/dependency-records.md#console-proposal--2026-11-30)) checks the bearer
  token and passes only the OTLP metrics path to VictoriaMetrics. Start with one shared token.
- **One source for Glyphs.** The console reads Glyphs only from VictoriaMetrics, through the
  server-side adapter. Its direct read of the Glyphs ops listener is removed, so the console
  no longer needs access to that port or its token.
- **Views.** Request rate, outcomes, cache result, latency and an up or down state for
  1 hour, 24 hours, 7 days and 30 days.
- **UI.** Tables and cards join the charts in `@hotkey/ui`.
- **Local volume.** The Compose service is now `metrics` with the volume `metrics-data`;
  data in the earlier local volume is not carried over.

## Console container deployment — 2026-12-01

The user asked for console CI, HTTPS ingest and a Dockerfile.

- **Image.** The user approved `oven/bun:1.2.20-slim`, pinned by digest, to build and run
  the console (see the
  [record](archive/dependency-records.md#console-container-image--2026-12-01)).
- **HTTPS ingest.** The deployment's existing reverse proxy, Dokploy's Traefik, terminates
  TLS in front of `vmauth`. No proxy is added.
- **Access.** The console stays private: loopback publishing, reached by SSH tunnel or a
  private proxy. Host port 3100 avoids Dokploy's dashboard on 3000.
- **Listener.** `CONSOLE_HOST` sets the listen address. It defaults to loopback, and only
  the image widens it.
- **Migrations.** The container migrates the auth database before each start, so a
  deployment needs no separate step. A `CONSOLE_DB` that points nowhere therefore starts
  with no accounts instead of failing.
- **React mode.** The server runs without `NODE_ENV=production`, as `bun run start`
  does, so it renders with React's development build. Bun 1.2.20 cannot load the
  production server renderer of React 19.3.1; the container smoke test found this.
  The browser bundle is still a production build. Revisit when the Bun pin is upgraded.
- **Networks.** Dokploy 0.30.0 deprecates Isolated Deployments. Its source adds the shared
  network only to a service with a domain, so the deployment keeps the default settings and
  only `vmauth` joins it. The metrics store is addressed as `console-metrics`, because a
  `metrics` service of another application on the shared network could otherwise answer to
  that name. Not verified on a live server.

This is configuration, not production acceptance.

## Glyphs SVG site icons — 2026-12-01

The user chose to use SVG site icons because the metrics showed many icons lost to the
bitmap size floor. This supersedes the 2026-11-20 rule that SVG site icons are not used.
The `below_floor` metric counts refused candidates, not domains, so it does not show how
many domains will gain a logo.

- **Handling.** A site SVG is validated and drawn on the server; only the PNG is cached,
  in the same in-memory caches. Unsafe or costly content refuses the whole file instead
  of being edited out. See the [rules](services/glyphs.md#site-svg-icons).
- **Order.** Bitmaps of at least 128 px still come first, since sites ship them as
  finished tiles.
- **Rendering.** Site and BIMI logos are drawn at 256×256, so cropping margins no longer
  blurs them. The `/v1` output stays 128×128.
- **Dependencies.** None added.

## Glyphs square tiles — 2026-12-01

The user saw some logos as squares, others as rounded or circular shapes and others as
marks, and wants rounded ones converted to squares. Circles and rounded squares with a
smooth rim now have their outline extended to the corners, including those baked onto a
white or other flat frame. Marks stay padded on a plain square tile, and so do rings and
discs split into several colours, where extending the rim would distort the logo. See
[Normalization](services/glyphs.md#normalization). The thresholds are tested on synthetic
shapes, not on real logos.

## Glyphs relay domains and tall marks — 2026-12-01

The user found three wrong results. The Netflix logo was drawn as a zoomed red square;
every message through Apple's private relay showed one Apple icon. A phishing message
from `correos.com` also showed the WordPress logo, because that site never replaced its theme's
default icon. The user first chose to hide stock platform icons, then withdrew it because it
would also remove `wordpress.org`'s own icon: that case takes no action.

- **Tall marks.** A logo that is not roughly square no longer becomes a full tile unless its
  entire outline is solid, so the Netflix N is padded as a mark. See
  [Normalization](services/glyphs.md#normalization).
- **Relays.** Apple's private relay and similar forwarding domains join the mailbox-provider
  list and answer `404`, so the monogram shows.
- **Dependencies.** None added.

## Glyphs public health endpoint — 2026-12-01

An external status monitor cannot reach the ops listener, which is loopback only. Probing
`/v1/localhost` worked but counted every probe as an invalid or blocked request in the
metrics. The user chose a public `GET /healthz`.

- **Behavior.** It answers `200` with the body `ok\n` before the client wall and rate limit, and records no
  metric. It does no lookup and returns no data, the same body the ops listener already
  serves openly. This supersedes the rule that the public listener answers `400` for
  `/healthz`.
- **Ops listener.** Unchanged, and still loopback only.
- **Monitor.** Which status page or monitor to run is not decided. It should run off the
  Glyphs host so an outage of the host is still seen.

## Public status page — 2026-12-01

The user wants a public status page for Hotkey's services, modeled on UptimeFlare, built with
TanStack Start and `@hotkey/ui` and deployed on Cloudflare Workers. See the
[design](services/status.md).

- **Cloudflare exception.** Workers and D1 are not open source or self-hostable. The user
  accepted them as infrastructure because the page must run outside the VPS it monitors.
  Local development uses Wrangler's emulation. This is an exception to the open-source rule
  for required infrastructure.
- **Rewrite, not fork.** One TanStack Start app in `infra/status`. UptimeFlare supplies the idea
  only. The OpenStatus registry is a reference for page anatomy; no code is copied.
- **Checks.** A one-minute cron from one region, HTTP and TCP. One failure or slow check is
  degraded, and one good check returns it to up. Three consecutive failures are down and open an
  incident; two successes close it. TCP monitors may not use port 25 or Cloudflare-hosted targets.
- **Storage.** D1: 7 days of raw results, 90 days of hourly rollups, incidents kept.
- **Configuration.** Monitors, reports and maintenance live in a typed file in the repo. No
  admin UI.
- **Visibility.** The updater, Glyphs and the relay. The console is never shown, and target
  URLs stay private.
- **Notifications.** One signed webhook on state changes.
- **Deployment.** Preview deploys by workflow. Production deploy, DNS and credentials stay with
  the user.
- **Tests.** `bun test` with injected fakes instead of Vitest, so no test runner is added.
- **Dependencies.** Approved on 2026-12-01 in the [dependency record](archive/dependency-records.md#status-page-proposal--2026-12-01).

## Website animated background — 2026-12-02

The marketing website's ASCII background animates like the desktop onboarding one.

- **Exception.** The user approved a `useEffect` with `requestAnimationFrame` in
  `apps/www/src/components/ascii-background.tsx` as an exception to the no-new-effects and
  no-imperative-timers rules. A canvas needs imperative drawing, and CSS cannot produce the field.
- **Scope.** The exception covers that one component. It stops the loop under reduced motion and
  has no resize or settle timers; `ResizeObserver` redraws directly.
- **Rejected.** Precomputed CSS frames: about 24 times the markup for the same picture.

## Message actions lead the palette — 2026-12-03

The user already knows the keys for everyday commands, so the empty palette should lead with
what the selected message offers. This changes the weights of the
[2026-11-24 decision](#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24).

- Rows from the message (code, meeting, unsubscribe, link, calendar, invitation answers and
  attachments) rank above every command, including Undo. Detected dates and sender search
  keep their earlier place.
- Unsubscribe leads a newsletter and stays instant, so opening the palette and pressing Enter
  unsubscribes. Codes and meeting links still rank above it. On such a message the model's
  link choice gets no boost.
- Open link no longer needs the model. The engine offers the only link worded as an action,
  or else the only link; several candidates offer nothing. Footer, subscription and meeting
  links never count. It is derived on demand from the stored message, HTML anchors first,
  and is not persisted.

