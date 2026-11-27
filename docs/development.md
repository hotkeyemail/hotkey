# Development

## Toolchain and setup

Use Node 24.6.0, Bun 1.2.20 and Rust 1.100.0 as pinned in the repository.
Root development tools are Turbo 2.11.11 and Biome 2.6.8. macOS native builds
require the installed Xcode SDK; set
`DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` when needed.
If Bun is not on PATH, add `$HOME/.bun/bin` to your shell configuration.

```sh
bun install --frozen-lockfile
bun run verify
bun run dev
```

Tauri starts Vite directly, with React HMR, generated TanStack hash routes and
Tailwind's official Vite plugin. No custom supervisor, CSS watcher, hosted service
or provider account is needed for ordinary checks. Running the app and seeing
mail needs a Gmail development account and a Google OAuth client (see below);
automated tests use synthetic data only.
Initial dependency downloads require network access.

## Commands

| Root command | Purpose |
| --- | --- |
| `bun run dev` | Launch the desktop application |
| `bun run build` | Build the native app through Turbo |
| `bun run check` | Binding drift, Cargo all-targets and strict TypeScript |
| `bun run fmt` | Format frontend/config files and Rust |
| `bun run fmt:check` | Check formatting without edits |
| `bun run lint` | Biome checks and Clippy, warnings treated as failures |
| `bun run lint:fix` | Apply safe Biome fixes and formatting |
| `bun run test` | Run locked production Cargo tests |
| `bun run test:frontend` | Run desktop frontend behavior tests |
| `bun run verify` | Formatting, lint, Rust/frontend tests and type checks |

Bun discovers `apps/*` and `packages/*`. Turbo follows package dependencies for
checks; the desktop package owns root-workspace Cargo tasks. Task-result caching
is disabled; Cargo keeps its incremental cache. No remote caching is required.
See [desktop commands](../apps/desktop/README.md) for binding generation and
frontend-only builds. Use Bun for package scripts and dependency management.

Direct Rust verification from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

SQLx checks static queries at compile time. Ordinary builds and tests use the
committed `.sqlx/` metadata and need no database (`SQLX_OFFLINE` is implied when
`DATABASE_URL` is unset). After changing a query or migration, regenerate the
metadata against a disposable database built from the migrations:

```sh
cargo install sqlx-cli --version 0.9.0 --locked --no-default-features \
  --features sqlite --root target/sqlx-tool          # once
apps/desktop/src-tauri/scripts/sqlx-prepare.sh          # regenerate .sqlx/
apps/desktop/src-tauri/scripts/sqlx-prepare.sh --check  # drift check
```

The script builds a disposable database under `target/sqlx-dev` from the application
migrations (`crates/mail/migrations`), the per-account mail migrations
(`crates/engine/migrations`), and needs the `sqlite3` command-line tool. It runs SQLx from the workspace root so every crate's test-only queries are included. Commit `.sqlx/` with the query or
migration change. Never point `DATABASE_URL` at user mail. The CLI's own SQLite is
unrelated to the application's linked engine.

## Convention checks

The Conventions workflow runs on every pull request, including title and
description edits.

- PR branches are named `type/short-name`, such as `feat/add-search`. The name
  is lowercase letters and digits separated by `-`, `.` or `_`.
- Non-merge commit subjects and the PR title use `type(scope): description`, such
  as `feat(web): add search`. The scope is required.
- Branches and subjects use the type `build`, `chore`, `ci`, `docs`, `feat`,
  `fix`, `perf`, `refactor`, `revert`, `style` or `test`.
- The description does not start with a capitalized
  word (acronyms are allowed) or end with a period. Aim for 72 characters; more
  than 80 fails.
- Commit messages, including merges, and PR descriptions carry no AI attribution
  or AI co-author trailers. Human co-authors are allowed.
- The PR description follows the [PR skill](../.agents/skills/pr/SKILL.md):
  Summary, Evidence and Merge Danger in that order, with `**Before:**` and
  `**After:**` evidence, a one-way or two-way `**Door:**` and a
  `**Blast Radius:**`. Generated CodeRabbit summaries are ignored.

Imperative mood, body quality and commit scope stay review concerns. Check a
branch locally before pushing:

```sh
bun run conventions:commits origin/main HEAD
gh pr view --json headRefName,title,body > /tmp/pr.json && bun run conventions:pr /tmp/pr.json
```

## Local IMAP/SMTP test server

IMAP adapter integration tests run against [Stalwart](https://stalw.art) v1.2.0, an AGPL-3.0
server used only as a separate test process (see [dependency approvals](dependency-approvals.md#imapsmtp-adapter--2026-11-24)).
It is opt-in and is not part of `bun run verify` or `bun run test`. It needs `openssl`
and ports 8080, 1143, 1465, 1587 and 1993 free on `127.0.0.1`.

```sh
bun run stalwart:start   # downloads the pinned build into target/stalwart, verifies its SHA-256, provisions a test account
bun run stalwart:stop
bun run test:stalwart    # checks of the pinned release metadata
bun run test:imap        # starts the server, runs the ignored hotkey-imap tests against it, stops it
```

`start` prints, and writes to `target/stalwart/endpoint.json`, the synthetic account, its random
password, the test certificate to trust and the capabilities the server advertises after login.
Every start discards earlier server data and generates a new certificate and passwords. The
server listens for implicit TLS on 1993 and `STARTTLS` on 1143 for IMAP, and on 1465 and 1587
for SMTP submission, all bound to `127.0.0.1`. The harness removes the server's other default
listeners and offers no plaintext mail protocol; the management API stays on `127.0.0.1:8080`.

Direct frontend checks use the installed tools:

```sh
bunx --no-install biome format .
bunx --no-install biome check --error-on-warnings .
bun run --cwd packages/ui check
bun run --cwd apps/desktop test:frontend
bun run --cwd apps/desktop frontend
```

## Ownership and generated files

The framework-independent engine owns mailbox behavior. The shared `hotkey-mail`
runtime owns the account lifecycle and starts mail storage and synchronization.
Desktop Rust owns transport, OS integration and preference persistence. Routes compose screens
and own navigation, loading and the shared router configuration. Components present query
snapshots and editing buffers, with their hooks in feature `hooks/` folders.
See the [organization plan and implementation record](code-organization-plan.md) and the
[current folder structure](#frontend-folder-structure--2026-11-25).
The composer's text is an unacknowledged React buffer until Rust acknowledges a
`save_draft`; drafts are then durable engine state (see Drafts below). The Gmail read
adapter and sync worker are described below.

Regenerate Specta bindings with `bun run --cwd apps/desktop bindings`; the drift
checker verifies `src/lib/tauri/generated/bindings.ts` without rewriting it.
TanStack owns `src/routeTree.gen.ts`; Tauri owns generated command permissions
and schemas. Do not delete required generated contracts or edit them by hand.

Biome's shared `biome.json` covers JS/TS/JSX/TSX, JSON/JSONC and CSS with Tailwind
v4 syntax. Root lint checks formatting, lint rules and import organization;
warnings fail. Build outputs, generated source and historical UI evidence are
excluded. Rust, Markdown, Python and Swift use their respective tooling.

## Frontend folder structure — 2026-11-25

An audit found React hooks in four kinds of places: loose in component folders,
exported from provider files, inside `lib/` module indexes, and as hook files in
`lib/`. The rules below replace the earlier sentence that put all reusable
logic in `lib/`; see the
[decision](decisions.md#strict-frontend-folder-structure--2026-11-25).

- `routes/` owns navigation, loaders, screen composition and the shared router
  configuration in `routes/router.ts`.
- `components/<feature>/` holds component files, `hooks/` with one React hook
  per `use-<name>.ts` file, `helpers/` with pure single-feature logic, and
  colocated tests beside the files they test. `index.tsx` is the feature's
  screen or section entry, never a barrel re-export. A stylesheet belongs in
  the folder only when its markup exists nowhere else.
- App-level components (app shell, resize handle, account mark, route state,
  attention indicator, sidebar controls) live in `components/shell/`; theme
  and density context live in `components/preferences/`.
- `lib/<module>/` holds React-free logic shared by two or more features, one
  folder per module with an `index.ts` entry and colocated tests, imported by
  folder. Biome forbids `react` imports and TanStack Query hook imports under
  `src/lib/**` (`queryOptions` and the client types stay allowed), so query
  hooks live in the feature that calls them.

## Dependencies and attribution

Exact dependency scopes, sources, assessments and approvals are consolidated in
[dependency approvals](dependency-approvals.md) and the [decision record](decisions.md).
Manifests and lockfiles describe the current dependency graph. Removed historical
CSV inventories must not be treated as a current redistribution audit.

[UI attribution](../packages/ui/THIRD_PARTY.md) indexes retained source, fonts and
icons. The complete notices remain in [UI LICENSE](../packages/ui/LICENSE).
Vite copies that file byte-for-byte to `dist/licenses/hotkey-ui-LICENSE.txt`.
The application license remains undecided. Do not replace individual upstream
notices with a general application license.

## Google sign-in for development

Connecting an account needs a Google OAuth client of type **Desktop app**. Create one
in the Google Cloud console: an OAuth consent screen (External, in Testing, with your
development Google account as a test user), then Credentials → Create OAuth client
ID → Desktop app. Hotkey requests `openid`, `email`, and full Gmail access.

Provide the client in a `.env` file at the repository root (ignored by git; copy
`.env.example`), or through the environment. It is never committed:

```sh
HOTKEY_GOOGLE_CLIENT_ID=…apps.googleusercontent.com
HOTKEY_GOOGLE_CLIENT_SECRET=…
```

Real environment variables take precedence over the file, and an empty variable counts
as unset. Only debug builds read `.env` (a small built-in reader: `KEY=value` lines,
`#` comments, optional `export ` and one pair of quotes; no expansion), so release
builds depend on the environment alone. This also applies to the opt-in live test.

Google issues a secret to desktop clients but does not treat it as confidential.
Without both values the app starts normally and reports sign-in as not set up.
Release builds store credentials in the macOS Keychain under the service
`dev.hotkey.desktop`. Debug builds are unsigned, so the Keychain would ask for your
login password after every rebuild; they store credentials instead in
`development-credentials/` inside the app data directory, one owner-only file per
account. Those files are **not encrypted**: use development accounts only. Set
`HOTKEY_DEV_KEYCHAIN=1` to make a debug build use the Keychain. Account metadata is
in `app.sqlite` and each account's mail in `accounts/<id>/` inside the app data
directory. Connect an account from the onboarding account step.

Opt-in checks (they touch real machine state and are excluded from `bun run test`):

```sh
# Real macOS Keychain, throwaway service names, cleaned up afterwards.
cargo test -p hotkey-mail keychain -- --ignored
# Real Google development account: opens a browser, connects, restarts, removes.
cargo test -p hotkey-mail live_google -- --ignored --nocapture
```

## Run Hotkey headless

Build and run this binary with Cargo. It uses the same profile format, account
recovery and synchronization as desktop. It can open the system browser for Gmail
consent and uses the OS credential store by default.

```sh
cargo run --locked -p hotkey-mail --bin hotkey-headless -- --help
hotkey_profile="$HOME/.local/share/hotkey-headless"
cargo run --locked -p hotkey-mail --bin hotkey-headless -- "$hotkey_profile" connect
cargo run --locked -p hotkey-mail --bin hotkey-headless -- "$hotkey_profile" sync 30
cargo run --locked -p hotkey-mail --bin hotkey-headless -- "$hotkey_profile" inbox
```

Use the same Google OAuth configuration as desktop. `sync <seconds>` runs the
background workers for the supplied interval, including queued edits and sends.
It prints account status and shuts down. `accounts`, `inbox`, `message` and
`search` print JSON from local storage without starting synchronization. `inbox`
and `search` return up to 50 matching entries. Redirect their output only to
destinations where you want mail to be stored.

Use a separate directory for a new headless profile. The default credential
namespace is derived from its canonical path. To open an existing desktop profile,
close the desktop first and set `HOTKEY_KEYCHAIN_SERVICE=dev.hotkey.desktop` when
that profile uses Keychain. For an existing owner-only development store, use a
debug build with `HOTKEY_DEV_CREDENTIALS=1`. Use the profile's original credential
store when reopening it. A file lock prevents current Hotkey runtimes from opening
the same directory simultaneously.

For a Rust client, open `hotkey_mail::MailRuntime` with a profile directory,
credential store, identity provider and `LifecycleConfig`. `accounts()` exposes
setup, account management and pushed status snapshots. `engine()` exposes typed
read, search, organization, draft, attachment, sending and sync commands, plus
mail change and storage event subscriptions. Host preferences can be passed in
`LifecycleConfig` or applied to the engine during the session. Stop accepting
commands and await `shutdown` before releasing the profile. Clients in different
processes need a transport owned by one host to share a live profile.

## UI and native verification

Earlier native checks covered inbox/reader navigation, filtering, themes,
text selection, command/composer dialogs, window chrome and shortcut editing.
The later [organization verification](code-organization-plan.md) records engine
session ownership, generated transport checks, route guards and native checks.
A [historical baseline](ui-evidence/README.md) is retained for context; obsolete
screenshots and stale source-hash receipts were removed.

Full VoiceOver, real IME, native HTML isolation, performance/resource measurements,
clean-machine operation and remaining focus/shortcut acceptance work remain open.
Builds and type checks do not establish these gates. Release readiness does not
follow from local verification, and neither do real-provider draft sync or crash
recovery of drafts.

## Workspace housekeeping

Unused static HTML samples, mobile icons, placeholder scripts, optional Just
wrappers and unused UI exports were removed with user approval. Windows/macOS
icons and local build artifacts are retained. Source provenance now lives in
one UI attribution document rather than separate JSON ledgers. Full license
texts are unchanged. Future test samples must remain synthetic and contain no
credentials or personal mailbox content.

## Sidebar action order and command launcher

> The Commands button described here was removed on 2026-11-23; the command palette opens
> with its shortcut (and from the reader's menu). The account selector now sits under Compose.

Compose now comes before the command palette launcher. The launcher reads
“Commands”, displays its configured shortcut, and uses a locally drawn terminal
prompt icon (no external source/dependency added). Its accessible name is
“Open command palette” and its tooltip explains “Find and run a command”.
Spacing keeps the actions together before mailbox navigation.

Passed root fmt:check, root lint (including Clippy), desktop frontend
(TypeScript/Vite), shared UI TypeScript, targeted Biome and git diff whitespace
check. Native visual checks and behavior tests were not rerun for this
presentation-only order/label/icon change.

Cleanup verification on the existing Mac: `bun run verify` passed (Biome and
rustfmt, warnings-as-errors lint/Clippy, locked Rust tests, 32 frontend tests,
binding drift and strict TypeScript). `bun run --cwd apps/desktop frontend`
passed. The bundled UI license and original LICENSE have identical SHA-256
`af9537de7f8735b0d55636d7953375a056c4f63ecc5d4748810fec9390b4949c`.
Retained Markdown file links, cleanup scope, Windows/macOS icon retention,
build artifact retention and `git diff --check` passed. No native acceptance,
release packaging or clean-machine checks were run for this cleanup.

## Shared route fallbacks — 2026-11-17

> Superseded on 2026-11-25: the router configuration and its tests moved from
> `lib/router` to `routes/router.ts`, and the folder rules below were replaced
> by the [current folder structure](#frontend-folder-structure--2026-11-25).

`src/lib/router/index.ts` configures shared ErrorBoundary, LoadingBoundary and
NotFoundBoundary defaults, used by production and memory-history tests. Routes
inherit them unless a specialized fallback is necessary. Retry invalidates failed
loader data and resets caught render errors; error text comes from the sanitized
error module. Unknown routes have a valid return-to-inbox action. Pending feedback
starts after 200ms and stays visible for at least 200ms to limit flashing.

Presentation follows the earlier desktop's router-wide approach, using the current
Hotkey fonts, theme tokens, icons and buttons. Root-level fallbacks reserve the
native drag strip; nested fallbacks fill the remaining workspace beside the sidebar.
No new dependency or Rust behavior was introduced.

Passed: `bun run fmt`, `bun run verify` (format/lint, workspace Rust checks/tests,
binding drift, TypeScript and 33 frontend tests), frontend production build, and
macOS debug `.app` packaging. Native light error/not-found layouts, retry feedback
and return-to-inbox recovery were checked. Loading screenshot and dark/minimum-size
checks were interrupted by desktop-control conflicts and remain unverified. See
the [capture/hash receipt](ui-evidence/route-boundaries/visual-evidence.json).

Desktop library modules use named folders with colocated implementation/tests.
For example, `lib/error/index.ts` and `index.test.ts` live together; router
configuration and route tests live in `lib/router`. Imports target the module
folder, so callers remain stable when its internal files change.

### Commands button overflow and window breathing room

Removed the visible Commands shortcut, which could overflow the narrow sidebar
when multiple bindings were configured. All configured bindings remain in the
button tooltip. Moved native traffic lights from y=16 to y=22 and aligned the
shared header/sidebar-toggle row at 48px, leaving more top breathing room.
Root fmt:check/lint, targeted Biome, release macOS packaging (including
TypeScript/Vite) and git diff whitespace checks passed. Restarted release app
was visually inspected in light appearance at 1200×720: Compose/Commands order,
no shortcut overflow, and native control/header alignment confirmed. Full
accessibility, minimum-size/dark checks and behavior tests were not rerun for
this presentation/configuration adjustment.

## Contextual command palette — 2026-11-17

Removed the palette's visible title while preserving its accessible dialog name.
Results have 44px minimum height, 20px icons and right-aligned shortcut hints.
Shared context eligibility now governs palette discovery and execution, including
Settings-only exit, retained list/reader context, alias search and contextual-first
empty-query ordering. Developer tools use native build eligibility; update checking
is explicitly disabled pending integration. No dependencies changed.

Passed `bun run fmt`, `bun run lint:fix`, `bun run verify` (Biome/rustfmt,
warnings-as-errors Clippy, 17 Rust tests, 38 frontend tests, binding drift,
Cargo all-targets checks and desktop/shared UI TypeScript),
`bun run --cwd apps/desktop frontend` (production Vite build), and
`git diff --check`. Generated IPC and permission files were regenerated through
the Rust exporter/build. Native visual/focus, VoiceOver and release-runtime
inspector checks were not run; automated checks do not establish those gates.

Palette actions now use an exhaustive, typed icon mapping in `command-menu.tsx`,
using the existing shared icons for compose, settings, inbox, reply/reply-all,
forward, star, archive, trash and navigation. New actions must select an icon;
there is no generic fallback. Passed `bun run fmt`, `bun run lint:fix`,
`bun run fmt:check`, `bun run lint` (including Clippy), desktop TypeScript/Vite
production build and `git diff --check`. Behavior tests and native visual checks
were not rerun for this icon-only presentation change.

## Gmail read synchronization

Authenticated accounts start a read worker. Disconnect stops it before credentials
are deleted. Refresh tokens stay in the credential store, and access tokens are
cached in memory. Rejected refresh credentials require reconnect.

The Gmail worker starts with the first 20 complete Inbox conversations, then lists
up to 1,000 newest Inbox messages with headers and provider snippets, one metadata
request each. This batch has its own persistent page/count checkpoint (migration
0013). Bodies and older history follow; prioritizing only 500 bodies and role-ordered
single-raw history are Phase 2 work. Adapters without the optional Inbox listing
retain the recent-window fallback. Older mail backfills in pages, with headers
committed before bodies. SQLite keeps independent history
and listing checkpoints, the recent cutoff, and pending body downloads. An
expired listing token restarts that listing. An expired history cursor triggers
scope reconciliation. Committed message locations make replay idempotent.

Workers check incremental changes ahead of backfill, wake on desktop focus or
network restoration, and back off after temporary failures. The engine can pause
and resume background downloads without stopping incremental sync. Gmail HTTP
requests and MIME parsing use separate process-wide concurrency limits. Each
message has its own write transaction. The inbox refreshes from typed account
notifications and shows when local coverage is incomplete. Full-text search is
tracked separately from this coverage signal.

The sidebar's status line at the bottom says how many accounts are syncing, offline,
connected or in need of attention, and pulses while mail syncs. Hover or focus it to
read each account's state from its badge, including checks for
new changes, initial Inbox download, recent headers, full message bodies, older
mail, and the wait between polls. The worker publishes these phases before doing
the work. Updates contain phase names without message data.

Enable **Settings → Labs → Sync inspector** to see the live Rust snapshot
revision and each account’s internal ID, authentication, connection, worker
activity, and failure flag. The toggle resets on quit. **Sync now** in the
inspector requests an early poll for all running workers. During incomplete coverage, conversation totals and sidebar unread counts use
provider conversation counts with queued local edits projected at thread level.
Counts refresh near the beginning of a pass, after pushes, to avoid counting an
acknowledged edit twice. Unreachable or unsupported provider counts and complete
coverage use local counts. Counts are cached in memory, so offline restart starts
with local counts. Opening a header-only message
asks the engine to download its body first and shows a waiting state with **Retry
download** until it arrives. **Settings → Accounts** offers
Gmail sign-in, reconnect and disconnect. Disconnect keeps local mail available.

The ordinary tests use a synthetic Gmail HTTP server, disposable SQLite
databases, and Gmail-like and IMAP-like fake providers. The opt-in
`live_google_account_flow` check also waits for read sync to reach a persistent
checkpoint before testing restart. Run it only with a development account.

Keep applied migrations byte-for-byte unchanged. Migration 0005 adds the pending
body index and remote-missing marker so databases that already applied migration
0004 can upgrade with their stored sync checkpoints intact.


## Organizing outbox

Archive, trash, move to Inbox and read state update the local database and record
a durable operation in the same transaction. In Settings → Accounts → Mail
changes, you can inspect the receipts, undo eligible changes, and retry or
discard failed work. The inbox shortcut uses the same undo receipt as Settings.

The queue keeps confirmed provider state separately from the visible state.
Provider refreshes reapply queued changes. Undo before push removes the queued
operation and rebuilds the local view. Undo after confirmation queues an inverse
for fields without newer edits. The engine retains up to 50 completed receipts
per account. Failed work can block later operations on its message until it is
retried or discarded. Changes to other messages can proceed.

The worker coalesces queued edits on one message before pushing. In-flight
organizing requests must be idempotent, so restart can replay a request whose
response was lost without pushing newer changes ahead of it. A vanished message
marks its pending work obsolete. Gmail-like and IMAP-like fakes cover both
provider shapes. The Gmail adapter pushes queued organizing changes. See
[Sending and mailbox navigation](#sending-and-mailbox-navigation--2026-11-19)
for the later sending work.

Verified with `bun run verify` (199 Rust tests, 128 frontend tests, formatting,
lint, types, and binding drift), SQLx metadata drift, and the production frontend
build. The outbox integration tests exercise restart, lost replies, coalescing,
rejection, retry, discard, undo, and worker wakeup. Live Gmail and native desktop
interaction were outside this verification.

## Storage gate and engine robustness

The ordinary suite includes the gate's deterministic cases: a killed writer process
loses no acknowledged change, an interrupted sync resumes without loss or
duplicates, accounts stay independent under concurrent load and failure, and a full
disk is refused whole. They start this test binary again as a child, so they take
about 15 seconds because every commit is fsynced.

The 100,000-message measurement is opt-in. It prints latency distributions, import
rate, write-ahead log growth, memory and cold start, and asserts correctness only:

```sh
HOTKEY_GATE_MESSAGES=100000 cargo test --release -p hotkey-engine \
  --test storage_gate measure_mixed_load -- --ignored --nocapture
```

Use a release build, close other heavy work while it runs (about 6 minutes), and
record the result in [storage-design.md](storage-design.md) when it changes.

Before a migration changes an existing database, a copy is kept beside it as
`<file>.backup-v<version>` (the newest two). To undo a bad migration, quit the app
and replace `mail.sqlite` with the backup; delete the `-wal` and `-shm` files next
to it first.


## Sending and mailbox navigation — 2026-11-19

Send queues a message in the engine behind a 10 second undo window; the undo notice
and Settings → Accounts → Mail changes show queued, sending, sent, failed and
uncertain messages from Rust's outgoing queue. Stars and folder moves are engine changes
with undo receipts. The sidebar lists the basic folders every provider has and the folders
the person made, and every mailbox pages like the Inbox. See the
[decision record](decisions.md#sending-real-stars-and-mailbox-navigation-in-the-desktop--2026-11-19)
for what moved and what is deferred. Ordinary tests use fake engines only. Sending to
a real Gmail account, native keyboard, VoiceOver and IME checks were not performed.

## Drafts in the desktop — 2026-11-19

The composer autosaves into the engine's durable drafts about 600 ms after the last
keystroke, when a field loses focus, on close and before sending. The composer reads
"Saving…" while a save is waiting or in flight, "Saved on this device" once
`save_draft` returned, and "Saved" once the drafts list reports the draft on the
provider. A failed save keeps the text, says so through the shared error messages and
offers Try again. The sidebar's Drafts entry opens `/drafts`, which lists the engine's
stored drafts (not the Drafts mailbox's pages) with Discard and the provider status.
Sending names a stored draft (`send_draft`); undo and discard from the outgoing queue
reopen the restored draft by id. See the
[decision record](decisions.md#durable-drafts-in-the-desktop--2026-11-19). Ordinary
tests use fake engines only; real Gmail draft sync and native keyboard, VoiceOver and
IME checks were not performed.

## Preferences and debug-only surfaces — 2026-11-19

Preferences (theme, density, animations, developer toggles, undo window,
poll interval, uncertain re-check and draft upload delay) are stored by Rust in
`config.toml`, a file you can edit and keep in a dotfiles repository (see
[User-editable config files](#user-editable-config-files--2026-11-20)). Saving a sync
interval gives it to the running workers; the undo window applies to the next send.

The Developer settings section, the performance readout, the sync inspector and the
palette's "Open developer tools" exist only in debug builds (`bun run dev`). Rust's
`app_info` command reports the build profile, and the interface gates on it, so a
release build cannot reach them even from a saved preference or a URL
(`/settings?section=labs` opens General). The app version shown in the sidebar and in
About is the Cargo package version.


## User-editable config files — 2026-11-20

Settings and shortcuts live in two TOML files that Hotkey reads, validates and edits in
place. The [decision record](decisions.md#user-editable-config-files--2026-11-20) has the
reasoning; this is how to use them.

| File | Holds | Default file |
| --- | --- | --- |
| `config.toml` | Theme, density, animations, remote content, notifications, developer toggles, undo window and sync intervals | `crates/dotfiles/templates/config.toml` |
| `shortcuts.toml` | The shortcut preset, single-key shortcuts and per-preset overrides | `crates/dotfiles/templates/shortcuts.toml` |

The default files show every setting with its default and accepted range, and Hotkey
writes each one on first launch when it is missing. A key you leave out keeps its default,
so a file with a single line works. Machine-local state (the account the sidebar lists,
`null` for All Accounts, and the open folders, which hold local account ids) is in
`state.json` in the app's own config directory and is not part of the dotfiles. A
`sidebarLayout` key left in `config.toml` from an earlier version is ignored and listed in the
quiet note about unknown keys.

**Where the files are.** `HOTKEY_CONFIG_DIR` (an absolute path) names the directory
outright. Otherwise it is `$XDG_CONFIG_HOME/hotkey` when that is absolute, else
`~/.config/hotkey` on macOS and Linux and `%APPDATA%\hotkey` on Windows. A debug build
(`bun run dev`) uses `hotkey-dev` instead of `hotkey`, so development never rewrites the
files in your dotfiles repository; set `HOTKEY_CONFIG_DIR` to point a debug build at them
on purpose. The files from before this change, `preferences.json` and `shortcuts.json`,
are not read and not removed.

**Keeping them in a dotfiles repository.** Symlink the files (stow, chezmoi or `ln -s`).
Hotkey follows a symlink to a regular file and replaces the target, so the link survives a
save. A link to a directory or to nothing is refused and reported.

**Editing.** Edit and save the file in any editor. When the Hotkey window regains focus it
compares each file's bounded contents and metadata, takes in a change and says "Reloaded
config.toml from disk." There is no file watcher. Changing a setting in Hotkey edits only
that line, so comments, spacing and keys Hotkey does not know stay as you wrote them, and a
key that is missing and equal to its default is not added.

**When a file is wrong.** A file that is not valid TOML, has a value of the wrong kind or
outside its limits, is not UTF-8 or is over 64 KiB is not used: Hotkey runs on the default
for that file only, shows a notice that names the file, its path and the line or key, never
the file's contents, and refuses to save changes to it, so your file is never overwritten.
Fix it and refocus the window, or choose "Reset to defaults", which copies the file to
`<file>.bak` (replacing an earlier copy) and writes the default one. A key Hotkey does not
know, such as one from a newer version, is ignored, listed in a quiet note and left in the
file. A default file that cannot be written (a read-only folder) is reported the same way.

**Checks.** The crate's tests cover the file store (symlinks, limits, atomic replacement),
the comment-preserving edits, the directory rules, both schemas and the default files, which
must parse to the defaults and name every key and command. The desktop tests pin the crate's
engine defaults to the engine's own constants. The interface was not exercised in a running
window for this change; native keyboard, focus-event and accessibility checks are not
recorded.

## Engine Phase 1 measurements — 2026-11-19

The debug sync inspector polls numeric per-account request measurements every two
seconds: requests, estimated quota units, rate-limit responses, elapsed completed
backoff waits, and fixed-histogram latency p50/p95 upper bounds. Counters reset with
the account adapter; no message identifiers, content, addresses or tokens are stored
in them. Latency includes the HTTP call, response download and JSON decode, excludes
token/semaphore wait, and remains accounted if the async caller is cancelled.
Quota costs use [Google’s method table](https://developers.google.com/workspace/gmail/api/reference/quota),
checked 2026-11-19 (including draft raw reads at 60 and trash at 20 units). Metadata
uses the base read cost; actual provider billing is not observed. Phase 2 will add
scheduler lanes and per-lane attribution. Counters saturate at u32::MAX.

The ordinary Gmail HTTP fake can impose latency and a per-minute unit budget around
its fault script. The sync suite includes failed reconciliation after a successful
first page, first-Inbox restart/failure/limit checks and pending count projection.
The storage gate also measures 100 warm conversation pages and unread-count reads
after reopening its synthetic 100,000-message database.

To measure the first header batch with a fresh Google sign-in, without changing
normal Hotkey accounts:

```sh
cargo test -p hotkey-mail live_google_sync_baseline --locked -- --ignored --nocapture
```

It reads the configured development OAuth client, opens Google sign-in, keeps tokens
in memory and downloads into a disposable database. It prints only aggregate
counts, coverage and timings every 15 seconds, stops when the initial header batch
finishes (or after ten minutes), shuts down the worker and deletes the temporary
mail. It does not send mail or queue provider edits. This is a post-change baseline;
no timed pre-change live baseline was captured. See [Phase 1 evidence](engine-phase1-evidence.md).


An adapter-only synthetic benchmark isolates the old state-plus-header sequence
from the combined metadata call. It uses identical synthetic responses on both
paths, a local HTTP server and configurable latency; no credentials or real mail:

```sh
HOTKEY_FAKE_MESSAGES=100 HOTKEY_FAKE_LATENCY_MS=2 cargo test -p hotkey-gmail \
  measure_metadata_round_trips --locked -- --ignored --nocapture
```

It reports completed messages, elapsed milliseconds and aggregate counters. The
per-minute fake quota ceiling is disabled for this timed comparison; ordinary
emulator tests separately enforce the ceiling, window reset and throttling faults.


Phase 1 measurement found and fixed a mailbox-first correlated conversation lookup.
Conversation and unread pages now use the existing thread index before checking
membership; both query directions and SQLx metadata changed together. The retained
synthetic 100,050-message dataset and final read/integrity measurements are documented
in [storage design](storage-design.md#phase-1-conversation-query-measurement--2026-11-19).


For an isolated quota observation, close other Hotkey instances and run:

```sh
cargo test -p hotkey-mail live_google_quota_observation --locked -- --ignored --nocapture
```

This opens fresh Google sign-in, keeps credentials in memory, lists one message,
waits 61 seconds, then reads metadata at a target of one request per 100 ms with
at most four in flight. It stops issuance on the first read failure, at 240 seconds,
or at 2,400 attempts, and drains issued reads before the final receipt. No engine,
mail database, body download, send, modification or internal read retry is involved.
A non-rate-limit failure makes the result inconclusive. Aggregate counts and latency
bounds are printed; message IDs, headers, addresses and tokens are not.

The maintainer’s recorded observation throttled after 304 reads / 6,080 estimated
units. Use the documented 6,000-unit budget; do not depend on the console’s earlier
15,000 value. See [Phase 1 evidence](engine-phase1-evidence.md) for the baseline,
competing-process limitation and the missing pre-change comparison.

## Engine Phase 2 tests — 2026-11-19

- `crates/engine/src/budget.rs` unit tests drive the request budget on tokio's paused
  clock (rates, lanes, reserve, throttling, recovery, and a ten-minute saturation check
  that no sliding minute exceeds the allowance).
- `crates/engine/tests/phase2.rs` holds the acceptance tests. The first-run timing test
  runs the exact request mix of phases A and B through the real budget on the paused
  clock. The others run the real worker and store in real time against
  `tests/common/sim_gmail.rs`, a quota-emulating provider whose allowance is scaled up
  (`FAST`), and cover: the share asked for in each phase, one body download per message,
  history order, overlap limits, a queued change reaching the provider within a second
  during history, throttled history not announcing a lost connection, and an opened
  message's body arriving as foreground work. They take about twelve seconds.
- Do not use the paused clock in a test that opens a store: SQLite runs on its own
  threads, so the clock jumps ahead whenever the runtime waits for them (a pool connect
  times out at once, and elapsed times mean nothing).
- Gmail's retry pauses are tested on the paused clock with real sockets; they pass
  instantly.
- Explicit passes (`Engine::synchronize_once`) take `&Arc<provider>` and run one
  history step per `backfill_pages_per_pass`.

## Reading/search/recovery continuation — 2026-11-19

Passed root `bun run verify`: formatting, warnings-as-errors Clippy, locked Cargo
tests (571 passed, 14 opt-in/helper tests ignored), 256 frontend tests, generated
binding drift and strict TypeScript. Also passed the production frontend build,
SQLx metadata drift with the pinned sqlx-cli 0.9.0, and `git diff --check`.
The final recovery assertion was strengthened to require one synchronized receipt
and one provider apply; its focused suite passed again.

New evidence covers inert HTML derivation after restart, frame-policy markup,
filter-only searches and attachment metadata, conversation grouping across pages,
cross-account timestamp ties, missing header ancestors and bridges, parent deletion
followed by a late reply, delayed Sent visibility across repeated restarts, and
authorization rejection followed by expired-history reconciliation for both provider
shapes. Full verification first caught thread deletion violating a retained
ancestor-placeholder foreign key; the fix and late-reply regression passed the
sync suite and the subsequent full run.

Not run: live Gmail, the opt-in 100,000-message measurement, native WebKit network
and command-isolation checks, keyboard/IME/VoiceOver acceptance or daily dogfooding.
The frame-policy test inspects generated markup; it is not native isolation proof.

## Desktop reading, feedback and diagnostics checks — 2026-11-19

Passed root `bun run verify` (formatting, strict Biome/Clippy, locked Rust tests,
frontend behavior tests, generated binding drift and TypeScript), production
frontend build and `git diff --check`. Verification used a shell descriptor limit
of 10,240 (`ulimit -n 10240`) after Bun initially hit `EMFILE` at the lower limit. Notice regressions cover expiry, repeated
identical actions, stale timers and send deadlines including offline waiting.
Preference tests cover older-file defaults and persistence of disabled controls.
Diagnostics tests cover bounded samples, concurrency, failure counts, duplicate
completion and late completion after reset.

Native HTML check, separate from the ordinary suite:

```sh
bun run --cwd apps/desktop test:html-isolation
```

Requires macOS, existing Xcode/Swift, Python 3, OpenSSL and the pinned Bun. It uses
synthetic content only, an ephemeral localhost TLS server and a temporary test
certificate trusted only by the harness for localhost. It does not change the
system trust store or access mail. It renders the actual `EmailHtml` component
under the production parent CSP in a native WKWebView. Malicious script is
intentionally passed directly to the frame to test the sandbox independently of
sanitization. The engine tests cover sanitization separately.

Passed on Mac14,2 / arm64, macOS 27.0.1 (26A434), system WebKit version 22625,
Xcode's macOS 15.5 SDK and Swift 6.1.2. All four image/style combinations enforced
image loads, image redirects, embedded CSS backgrounds, external stylesheets,
CSS imports and external CSS backgrounds independently. Hostile scripts and fonts were
blocked, the frame had an opaque origin, its hashed height reporter delivered messages to the parent, and no observed request sent a referrer.
A layout fixture stretches the page to the viewport with content three times wider than
its frame; the reported height must be the zoomed-out content height. Another sizes an
image only by its `height` attribute, which must be kept.
A light-mode mail with a link renders in both appearances: in dark mode its white
background, light border and black text must be recolored while a dark block and text over
a background image keep their colors, and in both a link click must reach the parent
without navigating the frame. The checks read colors and click from a separate script
world inside the frame.
Both disabled produced no resource requests. The initial harness compiler/SDK
mismatch was resolved by selecting the matching Xcode compiler and SDK explicitly.

Limits: this is a synthetic WKWebView policy check, not native Tauri command/ACL
acceptance, visual proof for real newsletters, keyboard/IME/clipboard/VoiceOver
acceptance or a GPU/IPC performance benchmark. Real Gmail and full native app
interaction were not exercised. CID rendering and sender logos/BIMI remain open.
OS notifications and launch at login are implemented behind fake-adapter tests; native
permission, delivery and installed-app registration checks are still open. Performance collection is local to a debug
monitoring session and stops/clears when disabled. The old Labs copy claiming that
persisted toggles reset on quit has been corrected.

## Updater service checks — 2026-11-21

`apps/updater` (`hotkey-updater`) is a standalone HTTP service. Local commands,
configuration, proxy requirements and the synthetic manifest are in its
[runbook](../apps/updater/README.md); the desktop client contract and release
checklist are in [the design](update-server-design.md).

Passed in the existing update-server thread worktree on macOS arm64:

- Root `bun run verify`: formatting, strict Biome, workspace Clippy with warnings
  denied, locked Cargo tests, 280 frontend tests, generated binding drift,
  workspace Cargo checks and TypeScript. Existing opt-in live/provider/Keychain
  and storage measurement tests remain ignored. Biome printed an existing
  informational `useIndexOf` suggestion in desktop drafts; it did not fail.
- Final `cargo test --locked -p hotkey-updater`: 21 passing tests, including
  intermediate upgrade routing, nightly-to-stable ordering, withdrawal, bounded
  manifest validation, stale/unavailable responses, failed refresh preservation,
  sequential polling recovery/cancellation and a real loopback HTTP response.
- Final `cargo clippy --locked -p hotkey-updater --all-targets -- -D warnings`
  and `cargo build --locked -p hotkey-updater`.
- Binary smoke with a synthetic unavailable HTTPS source on loopback: `/healthz`
  returned 200; `/readyz` and update checks returned 503 with `no-store`; stdout
  was empty and stderr contained only the fixed fetch-failure category; SIGTERM
  exited successfully within five seconds. No production source or artifact used.
- Staged diff and Cargo.lock review: only the intended service, rename and docs;
  four new registry crates and no existing dependency version changes.

Not run: Linux service/proxy acceptance, a successful real HTTPS manifest fetch,
production deployment, native desktop update/channel/key rotation behavior,
prerelease macOS launch/notarization, migration recovery, or real signed-artifact
updates. Paid Apple membership and the desktop updater are separate prerequisites.
The dependency review was targeted, not a full graph/system-library security audit.
No native keyboard, composing, accessibility, HTML isolation or performance
acceptance is claimed by this server change.

## Glyphs sender icon server — 2026-11-21

`apps/glyphs` is a workspace member, so the root Cargo checks cover it, and `bun run test`
runs its tests (about 100 unit tests and two integration suites over loopback sockets). It
needs no account and no network for ordinary checks:

```sh
cargo test -p hotkey-glyphs
cargo clippy -p hotkey-glyphs --all-targets --locked -- -D warnings
```

See the [app README](../apps/glyphs/README.md) for running and configuring it, and the
[design](glyphs-design.md) for what is verified. Live checks against real sites are manual:
run the binary and request a few well-known domains. The fakes cannot reveal a TLS provider
or a system DNS problem, and a live run did exactly that on 2026-11-21 (see the
[decision](decisions.md#glyphs-the-sender-icon-server--2026-11-20)). Linux needs the OpenSSL
development package, as the Gmail adapter does.

## Desktop notification native checks — 2026-11-22

Automated: the engine claims (`crates/engine/tests/incoming_alerts.rs`), alert wording,
rate limit and click-target parsing (`notifications/` unit tests) and the frontend target
search (`lib/desktop-integration`). Not yet done, and needed before production
acceptance, on an installed macOS build (a development build is attributed to the
terminal) and then Windows:

- Turn alerts on, deliver a new message to a synthetic account and see sender and subject.
- Deliver several at once and see one counted alert, then confirm the next alert waits a minute.
- Click a single-message alert, with the window in the background and minimized, and
  confirm its conversation is selected; click a counted alert and confirm the Inbox opens.
- Use "Send a test alert" with notifications allowed and then denied in system settings.
- Leave alerts unhandled and record the process thread count: it should grow by one per
  alert up to 64, then alerts pause with a notice in Settings; clicking one resumes them.
  Also note whether dismissing alerts lowers the count, which the cap cannot see.
- Check that a subject containing `<b>x</b>` and `&` shows as literal text on Linux.
- Confirm alerts stop when the preference is off and when Hotkey quits.
- On an installed macOS build, confirm `Hotkey.app/Contents/Resources/new-mail.caf`
  exists, hear it with a single, a counted and a test alert, and confirm it is silent when
  the system mutes sounds for Hotkey. A development build is attributed to the terminal
  and may not find the bundled sound. The system resolves the sound through the bundle
  identifier, so remove other builds with `dev.hotkey.desktop` (such as an old
  `/Applications/Hotkey.app`) first, or it plays the default tone. A banner does not show
  while Hotkey is the front app, so switch to another app right after sending the test.

## Official desktop updater — 2026-11-22

Desktop Rust owns a single serialized update worker and snapshot. Official arm64
macOS release builds must receive `HOTKEY_OFFICIAL_BUILD=1` and
`HOTKEY_OFFICIAL_UPDATE_PUBLIC_KEY` (base64-encoded minisign public
key file) **at compilation**. Debug builds stay disabled even with these inputs.
No private key belongs in these variables, the bundle or the repository. The
endpoint is compiled as `https://update.hotkey.email/v1/...`; config.toml cannot
redirect requests or change the trusted key. The installation channel (stable by
default) lives in state.json through the dotfiles crate, independent of artifact
promotion. Channel changes serialize through the updater worker and discard old
offers and bytes after the state is durably saved. An uncertain channel write
discards the session and disables further update operations until relaunch, even
if a later machine-state write reconciles the channel in memory. Restart is explicit; ordinary quit never
installs. The plugin's guest commands have no capability permissions.

`automaticUpdateDownloads` is a dotfiles preference, default true. Off keeps the
launch check and manual checking, with an explicit Download action. When on,
checks repeat daily and an overdue check runs within a minute of waking. Failure
backoff starts at two minutes and caps at one hour. One worker and one pending
action bound concurrent requests. Metadata checks have an independent 30-second deadline. The plugin request
timeout and outer download deadline are both 15 minutes and a 256 MiB artifact cap
(the stream may allocate one additional chunk before cancellation). Notes are
limited to 64 KiB after plugin metadata decoding; the plugin itself does not
provide a pre-decode metadata byte limit. No full network memory bound is claimed.
Verified bytes are held only in memory and reused for identical offers this
session; relaunch re-downloads them.

Restart has a dedicated draft-save acknowledgment with an attempt ID, a modal
editing barrier, and a Rust send-submission barrier. Late acknowledgments cannot
approve a later attempt. Preparation waits up to 30 seconds for scheduled or
in-flight sends; failed/uncertain sends and unavailable mail storage block it.
Timeout/failure keeps the app open. A fresh check must still offer exactly the
same version, URL and signature; plugin installation verifies the bytes again
with signed-version binding. Installation work runs off the UI thread. Normal
mail shutdown still runs on the explicit Tauri restart event. If macOS replacement
and restoration both fail, update operations stop and the UI displays the preserved
previous app's filesystem location with manual restore/reinstall guidance. This is
a structured recovery location, not a raw plugin diagnostic. Error chains are not
logged because transport errors may contain signed URLs or tokens.

Native signing identity, macOS Keychain continuity, a real signed artifact update,
first manual official nightly, data preservation, keyboard/focus/VoiceOver,
wake timing and performance have **not** been accepted. No keys were generated,
no release was published and no server/pipeline implementation changed. The
server contract mismatches listed in decisions.md must be reconciled by its owner
before distribution. Full resolved-graph advisory audit remains a release gate.

The user resolved channel/promotion in favor of exact-artifact promotion and an
installation-owned channel, superseding the initial compile-time-channel scope.

## Release version checks

`bun run release:check` verifies Cargo inheritance/lock versions, private JS package
versions/Bun workspace lock entries and Tauri version inheritance against canonical
Cargo workspace.package.version. `bun run release:bump [-- --base <base-ref>]` raises that
version everywhere once a PR is approved. `bun run test:release` exercises the bump,
schedule eligibility, manifest/lock drift and immutable stable promotion. Both checks
run in root `bun run verify`. See [release procedure](releasing.md) for the bump steps,
JSON interfaces and publication gates.

## Sender logos in the desktop app — 2026-11-21

The desktop asks `https://glyphs.fly.dev` for a sender's logo while the `senderLogos` setting
is on; the server decides whether the domain qualifies (it requires an enforcing DMARC
policy). To try it against a local server, run `cargo run -p hotkey-glyphs` and start the
app with `HOTKEY_GLYPHS_URL=http://127.0.0.1:8080`; only `https`, or `http` to this machine,
is accepted. Ordinary tests use fake sources and loopback sockets and never touch the
network:

```sh
cargo test -p hotkey-desktop
bun run --cwd apps/desktop test:frontend
```

## Account interface follow-up — 2026-11-23

The Mail changes settings section and its entry points have been removed at the
user's request, superseding the UI locations described above. The engine retains
its durable queues; an uncertain send is never retried automatically. Parent
folder rows toggle their children. The account settings rows have no expandable
statistics, and the color picker overlays the chosen icon.

### Account interface review follow-through

Presentation-only updates preserve credential availability atomically in the
Rust status hub. Account appearance snapshots change after acknowledgment; a
refused save leaves the stored appearance available for retry. Scope selections
reconcile their cache after successful as well as failed writes. The composer and
mailbox breadcrumb validate their account context.

Folder deletion retries treat an acknowledged missing child as complete. Folder
creation waits for the conversation move, keeps the created folder ID available
when that move fails, and disables competing choices while a request runs. Fake
folder providers enumerate custom scopes and report Archive arrivals to saved
cursors. Regression checks cover these recovery paths, variable-height sorting,
account palette names, and Alt+digit bindings with single-key shortcuts disabled.

The latest visual changes center colors over their selected icon, outline the
editable name, separate account identity from status/actions, sequence footer
fades and align the collapsed-sidebar breadcrumb. The native automation surface
could not attach to the running development executable, so native placement,
motion and layout verification remain outstanding.

## Local Gmail relay test

The relay is opt-in and loopback-only in this first slice. Ordinary tests need no
Google account, credentials or service:

```sh
cargo test -p hotkey-relay --locked
cargo test -p hotkey-mail accounts::google --locked
```

For a live desktop test, use an existing approved Google test project whose desktop
OAuth client and Pub/Sub topic share that project. It needs a pull subscription,
Gmail publisher permission on the topic, and a subscriber identity allowed to pull
and acknowledge. See Google's [push setup](https://developers.google.com/workspace/gmail/api/guides/push).
Provisioning or enabling billing remains a separate operator decision.

In a relay terminal, provide these environment variables (the relay does not read
`.env`), then run `cargo run --locked -p hotkey-relay`:

```text
HOTKEY_GOOGLE_CLIENT_ID=<same desktop OAuth client ID>
HOTKEY_RELAY_LISTEN=127.0.0.1:8787
HOTKEY_RELAY_SUBSCRIPTION=projects/<project>/subscriptions/<subscription>
HOTKEY_RELAY_SUBSCRIBER_TOKEN_FILE=<absolute path to operator access-token file>
```

Keep the short-lived subscriber token in an owner-only file outside the repository.
Refresh that file with your existing Google tooling before its token expires; replace
it atomically. The relay rereads it each pull and never prints it. Do not use the
desktop user's Gmail token for this file. No Google tooling is installed by Hotkey.

In the desktop checkout's ignored `.env`, retain its existing Google OAuth settings
and add:

```text
HOTKEY_GMAIL_RELAY_URL=ws://127.0.0.1:8787/v1/stream
HOTKEY_GMAIL_RELAY_TOPIC=projects/<project>/topics/<topic>
```

Run `bun run dev` from that checkout. Debug desktop builds read this file; release
builds need process environment variables. The URL requires TLS except for literal
loopback addresses, and may not contain credentials, a query or a fragment. Remove
either relay setting and restart to restore polling-only behavior. Invalid relay
settings also leave polling enabled. No new interface toggle is included yet.

With a dedicated test mailbox: send it a message, confirm it appears and account
channel status changes to notified, stop the relay and confirm polling recovers,
restart it and confirm reconciliation, then repeat with two connected clients.
Settings → Labs → Sync inspector shows the notification channel (`notified`,
`polling`, or `No worker`).
Record actual timing and refresh/renewal behavior separately; automated fakes do
not prove live Google setup, production readiness or operation while the app is quit.
