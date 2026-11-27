# Hotkey desktop scaffold

Tauri hosts a React/TypeScript frontend built with Vite, shadcn Base UI Lyra,
Tailwind and file-based TanStack Router routes using hash history. Rust owns
mailbox behavior through the independent `hotkey-engine` crate.

Connect a Gmail account from the onboarding account step (needs a Google OAuth
client; see `docs/development.md`). Each account's mail is synchronized into a local
engine store, searched locally and shown as plain text; no email HTML or external
resources are loaded. Send queues a message in the engine behind an undo window;
stars, folders, search and mailbox navigation are engine-backed. The composer
autosaves into the engine's durable drafts; its text is an unacknowledged buffer
held in React until Rust confirms a save, and it is flushed when the window closes
or the app quits.

From the repository root:

```sh
bun install --frozen-lockfile
bun run dev
```

From this directory:

```sh
bun run bindings        # Regenerate the committed Rust→TS contract
bun run check           # Binding drift, Cargo all targets, strict TypeScript
bun run verify          # Rust fmt, Clippy, Rust/frontend tests, and check
bun run frontend        # TypeScript plus Vite/Tailwind production bundle
bun run build           # Frontend plus local macOS .app packaging
```

`bun run dev` invokes Tauri, which starts Vite on localhost:1420. The official
Tailwind Vite plugin handles CSS compilation and HMR in that same process. Vite
also handles React HMR and route generation; no custom process supervisor or
intermediate generated CSS file is needed. The production bundle has no server.
Use the pinned local CLI, not a downloaded scaffolding command. Root Turbo tasks
discover this package; it owns production-workspace Cargo checks so shared engine
checks are not duplicated in a second JavaScript package.

## Boundaries

- `../../crates/engine`: provider-neutral account IDs, bounded local queries and
  typed failures; no Tauri, Serde, Specta or frontend dependency.
- `src-tauri/src/commands.rs`: transport types, validation and engine mapping.
- `src-tauri/src/lib.rs`: one command registry for dispatch and binding generation.
- `src/lib/tauri/generated/bindings.ts`: generated commands/types; never hand-edit.
- `src/routes`: file-based routes; `routeTree.gen.ts` is generated and committed.
- `src/components`: focused desktop presentation, UI preferences and keyboard integration.
- `src/lib/shortcuts`: pure keyboard policy, presets, resolver and tests; wire types
  come from the generated Rust contract.
- `src/lib/error/index.ts`: exhaustive generated-error messages and sanitized transport fallback.
- `src-tauri/src/{mailboxes,outgoing,reply,organize,outbox}.rs`: typed adapters for
  mailbox listing and pages, sending and its recovery, replies, and organizing.
- `../../crates/dotfiles`: the authoritative schemas, validation and persistence of
  `config.toml` and `shortcuts.toml`; `src-tauri/src/{preference_storage,shortcuts,config_files}.rs`
  are its IPC adapters (blocking-thread wrappers, generated errors, reload and reset).
- `../../packages/ui`: shared Button, Dialog, Toggle and theme styles, consumed through `@hotkey/ui` exports.
- `src/style.css`: desktop layouts and feature-specific styling; imports the shared Tailwind entry.

The dedicated exporter uses manifest-relative paths and needs no running WebView.
`bindings:check` generates a temporary comparison file without rewriting tracked
bindings. The compile-only contract assertions verify that missing/wrong arguments
and nonexistent commands fail TypeScript checking. Generated bindings do not
validate arbitrary runtime input or grant permissions. Rust remains authoritative.

The initial local query trait is not a finalized provider protocol or extension
ABI. Real adapters must map provider IDs privately and synchronize local state
away from the UI thread with explicit concurrency/cancellation decisions.

## Verification limits

See docs/development.md for actual checks. Build/type checks do not prove native
keyboard behavior, HMR in WKWebView, VoiceOver, IME, clean-machine operation or
performance. Existing M0 acceptance work remains open. Source retention is recorded
in THIRD_PARTY.md; the application license is still undecided.

## UI preview workflows

The shell includes local mail search, an unread filter, engine-backed stars and
folders, a Cmd+K command menu, keyboard help and a composer with durable drafts.
C opens compose, slash focuses search, Cmd+, opens settings, and G then I
returns to the inbox outside editing fields. Reply, reply all and forward never
overwrite a message being written.

Settings contains General, Accounts, Appearance, Shortcuts, Privacy & security
and About (plus a developer section in debug builds). Theme, density, motion, the
undo window and sync intervals are stored by Rust in `config.toml`, which you can edit
and keep in a dotfiles repository (see
[development](../../docs/development.md#user-editable-config-files--2026-11-20)). The
onboarding provider list offers Gmail; IMAP and Outlook are listed as not available.
Privacy states describe the current build rather than exposing unimplemented
controls. CSS motion honors the OS reduced-motion media query and the motion
preference.

Native keyboard, account selection, settings and dialog checks are recorded in
[UI evidence](../../docs/ui-evidence/README.md). Full VoiceOver/IME, motion video,
minimum native window size and other M0 acceptance checks remain open.

Shared UI implementation/attribution now lives in [@hotkey/ui](../../packages/ui/README.md).
Application overlays retain command/composer/provider content and state; only
the native dialog shell is shared. Root check follows package dependencies.

## Ownership and verification

TanStack Router owns account/page/settings navigation and read loaders. Loader
results are snapshots of Rust state. React owns theme/density/motion, dialogs,
focus, the search box draft and unsaved editing buffers; it is not an authoritative
mail store. Composer text is an unacknowledged React buffer until Rust confirms a
save; the composer says "Saved on this device" only after `save_draft` succeeds and
keeps the text visible when saving or sending fails. Drafts, stars, folders and
delivery state are Rust's.

Run `bun run test:frontend` for deterministic error, routing/IPC and keyboard tests.
Root `bun run verify` includes these as well as locked Cargo tests, Clippy, binding
drift, formatting and strict TypeScript. The implementation and limitations are
recorded in [the organization report](../../docs/archive/code-organization-plan.md).

Shared error, loading and not-found fallbacks are configured in `src/lib/router/index.ts`.
New routes inherit them. `components/route-state.tsx` supplies the common desktop
layout; recovery uses router invalidation/reset and a valid inbox link. Error
details remain sanitized through `lib/error/index.ts`. Native evidence and outstanding
checks are recorded in
[the boundary receipt](../../docs/ui-evidence/route-boundaries/visual-evidence.json).
