# Code organization and state ownership plan

Historical migration plan and verification record. Current ownership rules live in
[AGENTS.md](../../AGENTS.md). See the [decision record](../decisions.md) for later changes.

Status: approved by the user on 2026-11-17; implemented. The ownership and
readability principles below were explicitly requested on 2026-11-17. The initial
audit was documentation-only. Implementation and verification are recorded below; the dependency additions received separate explicit approval.

## Standing principles

- Organize desktop code by responsibility: routes, presentation, focused library
  modules and the Tauri adapter. Remove the desktop `features/` catch-all.
- Rust is authoritative for application data and business rules. The engine owns
  mail behavior; desktop Rust owns OS integration, transport and desktop preference
  persistence. Do not put Tauri or Specta into the framework-independent engine.
- TanStack Router owns navigation and route loading. React owns presentation,
  focus, transient interaction and unsaved editing buffers. A frontend snapshot or
  input buffer is not a second authoritative application store.
- Generate transport types and commands from Rust through Specta. Do not recreate
  IPC unions in TypeScript or hide structured payloads inside JSON strings.
- A module earns its place through depth: a small interface that hides meaningful
  behavior and gives callers leverage. Prefer locality over generic registries,
  forwarding layers, giant contexts and folders created for hypothetical reuse.
- Separate responsibilities without scattering every expression into a new file.
  Pure presentation formatting can stay near its caller. Shared application-error
  presentation belongs in `lib/error/index.ts`, not an inbox route.

## Audit findings

1. `src/app-state.tsx` combines root loader data, navigation, UI preferences,
   account-scoped star mutations and composer contents. It imports the root route
   that imports it. Renaming this file would leave the ownership problem intact.
2. `routes/index.tsx` still contains application-wide error translation, synthetic
   reply-address construction, filtering, command registration and reader/list
   presentation. Moving a large screen into a route did not finish separation.
3. The inbox is keyed by account and offset. Paging therefore clears filter text
   and unread selection, unlike the previous implementation. Fix this regression
   explicitly instead of treating it as a harmless structural change.
4. `components/overlays.tsx` combines four unrelated dialog contents. Its command
   query reset effect exists because query state has an unnecessarily wide scope.
5. Shortcut `core.ts` has a useful pure resolver interface, but its provider mixes
   loading, JSON parsing, saving, activation, keyboard listeners, navigation,
   dispatch and notification rendering. The editor has both a router blocker and
   a manual leave-guard interface for settings sections now represented in URL state.
6. Specta currently types shortcut settings only as strings. Rust storage explicitly
   delegates schema validation to TypeScript. This is not end-to-end typed settings.
7. Generated output, exporter destination, compile-only contract assertions,
   imports, lint exclusions and documentation must move together.
8. Shared `packages/ui` already has appropriate controlled presentation interfaces
   and no desktop imports. Preserve that seam. Desktop-specific metrics and
   settings presentation do not belong in the shared package merely because they
   render JSX.
9. Frontend tests are not included in the normal root verification path. Current
   guidance still mentions removed/moving paths. Biome disables non-null assertion
   checking despite an accepted decision describing it as an error; reconcile the
   policy rather than silently weakening it. Existing lint failures remain visible.

## Comparison with the earlier Hotkey repository

Read-only reference: `/Users/pauchiner/Developer/hotkey`. No files or dependencies
were copied. The reference supports the requested responsibility-based layout:

- `apps/desktop/src/lib/tauri/{index.ts,bindings.gen.ts}` groups the IPC contract.
- `src/lib/error/index.ts` gives error presentation one location.
- `src/lib/shortcuts/index.ts`, `components/development/performance.tsx` and focused
  sidebar/list/content/dialog modules separate logic from presentation.
- Its routes use router loading/error rendering and compose focused presentation.
  Its command palette context is narrowly concerned with visibility.
- Rust owns data/storage operations; thin commands call into Rust implementations.

Carry over those organizational ideas while preserving the current engine seam,
explicit generated error types, deterministic exporter and binding drift checks.
Do not copy its global `Promise.prototype.unwrap`, regex error-string parsing,
raw backend-error rendering, debug-launch-only generation or `@ts-nocheck`.
An ordinary explicit result helper is sufficient if repetition justifies it.
Reference background sync uses detached promise work in a loader; do not reproduce
that pattern. Reference sync/state code also needs concurrency review, not adoption
as a monolithic Rust replacement for the independent engine. No new event system,
Query layer, provider integration or dependency is implied by this comparison.

## Proposed desktop layout

```text
apps/desktop/src/
  main.tsx
  routes/
    __root.tsx                  root loading and shell composition
    index.tsx                   inbox loader, search validation and screen composition
    settings.tsx                settings navigation and screen composition
  components/
    app-shell.tsx
    sidebar-controls.tsx
    ui-preferences.tsx          shared presentation preferences only
    performance-metrics.tsx
    developer-tools.tsx
    inbox/                     focused message list/reader presentation
    settings/                  substantial settings sections
    dialogs/                   command palette, shortcut help, composer, account preview
    shortcuts/                 provider, editor and editor styles
  lib/
    error/
      index.ts                 exhaustive generated-error presentation
      index.test.ts            error presentation tests
    router/
      index.ts                 router configuration, query context and fallback defaults
      index.test.ts            route loading/navigation tests
    query/
      index.ts                 shared QueryClient policy for Rust-backed snapshots
    mail/
      index.ts                 account, session and inbox query options and session commands
    developer-tools/
      index.ts                 native build eligibility query
    tauri/
      generated/bindings.ts     Rust-generated commands and DTOs
      contract.check.ts        handwritten compile-time contract assertions
    shortcuts/                 catalog, presets, resolver, stored-config query and tests
  routeTree.gen.ts              router-generated, unchanged ownership
  style.css                    desktop layout styles
```

This is a destination for existing responsibilities, not a requirement to create
all directories immediately. Add files when extraction improves understanding.
Keep React integration under `components/shortcuts`; keep reusable keyboard logic
under `lib/shortcuts`. Do not add a wrapper for every generated command. Use direct
generated calls where no extra policy is needed.

## State ownership and interfaces

| State or behavior | Authority | Frontend responsibility |
| --- | --- | --- |
| Accounts, messages, capabilities, mail mutations | Rust engine | Render generated query snapshots; issue typed commands |
| Account being viewed, starred view, page offset, settings section | Router | Validate search state; pass references to Rust queries |
| Persistent default account | Rust application preference, if implemented | Distinguish preference from the currently viewed account |
| Theme, density, motion, undo window, sync intervals | Rust preference store (`config.toml`; the account the sidebar lists and open folders in `state.json`) | Edit through generated commands; apply the returned snapshot |
| Sidebar open state | React presentation state | Local state first; a narrowly scoped provider only for real shared consumers |
| Developer surfaces | Debug builds only | Hidden in release builds |
| Dialog visibility, focused message, the search box draft, recording state | React interaction state | Keep near the presentation that uses it; search results come from the engine |
| Stars | Engine organizing changes | Render snapshots; issue typed commands |
| Composer text before a save | React editing buffer | Unacknowledged until `save_draft` succeeds; flushed on close and on quit |
| Drafts, queued actions, outgoing messages and durable mutation status | Rust engine and its per-account store | Acknowledge only confirmed durable results |
| Stored shortcut configuration | Desktop Rust preference module | Edit a local buffer; activate returned validated config only after save succeeds |
| Key events, keyboard context, resolution and hints | Frontend keyboard module | Protect native inputs, composition and accessibility; no IPC per keypress |

Stars and composer content are currently explicitly temporary previews. Recommend
moving their session authority to Rust while preserving those labels and keeping
send disabled. This does not establish crash recovery or approve a storage tool.
The implementation must preserve text across dialog close/reopen and account-scoped
stars. A Rust-owned session preview remains temporary. Production draft persistence
is a separate M1 gate. Editing buffers are allowed in React; they must never be
reported as saved merely because React accepted an update.

Remove `AppProvider` once callers use their actual owner. Account, session and
inbox snapshots come from the shared query cache that route loaders preload (see
the TanStack Query decision); navigation comes from route search; mail preview
commands cross the Rust seam and replace the cached snapshot with Rust's response. Avoid replacing one broad context with many trivial contexts.

## Error and IPC interface

`lib/error/index.ts` accepts generated application error unions and returns safe display
messages. Exhaustive mapping must fail compilation when a Rust variant is added.
Handle unknown IPC rejection values separately; do not cast `unknown` to a generated
union. Never expose raw provider failures, credentials or mail content in messages
or logs. Cover command, shortcut storage and developer-action failures as needed.

Retain one Rust registry for invocation and generation, transport validation and
engine-to-DTO conversion. Those mappings are useful adapter implementation. Keep
transport error types in desktop Rust and domain errors in the engine.

Use router pending/error rendering and retry for route failures, keeping the shell
available when an account or mailbox query fails. Eliminate duplicate boolean/
nullable error state where a generated discriminated result can express the state.
Add a shared transport helper only if repeated result/rejection policy warrants it;
no generic command bus or error framework.

Replace shortcut string payloads with Rust-owned structured settings DTOs and
validation, preserving existing files and user overrides. Keep browser-specific
binding interpretation in TypeScript. Rust save validation must reject malformed
or unsupported stored settings; client validation provides immediate feedback.
Do not duplicate the entire browser resolver in Rust.

**Dependency checkpoint (resolved):** at audit time desktop Rust had no direct
`serde_json` dependency. The user subsequently approved exact serde_json 1.0.154
and Tailwind Vite 4.3.5 through the [concrete proposal](../dependency-approvals.md#refactor-dependency-proposal).
Both are now adopted. Future dependency changes retain the approval policy;
framework reexports must not be used to evade it.

## Implementation sequence after validation

1. **Characterize behavior and correct route regressions.** Specify reset behavior:
   preserve page filter/unread view when paging; reset account-specific selection
   and filter on account change as before. Exercise initial load, account changes,
   retry, Back/Forward, invalid URL state and overlapping account/page requests.
   Consolidate settings departure handling through the router blocker, including
   search-only navigation; preserve Save, Discard and Keep editing behavior.
2. **Move files through their owners.** Remove `features/`; relocate the pure
   shortcut module, React presentation and metrics/tools. Move binding generation
   through the exporter, regenerate output, update contract assertions, imports,
   active docs and test commands. Keep generated code excluded by its exact generated
   location. Preserve historical evidence and source/license notices.
3. **Separate presentation and shared policy.** Extract substantial shell/list/
   reader/settings/dialog responsibilities; leave route declarations and loaders
   readable. Scope palette query to its mounted dialog. Add exhaustive error
   presentation and remove route-local `describe`. Replace nested ternaries with
   metadata or clear named functions where they obscure behavior.
4. **Remove mixed application context.** Migrate authoritative preview stars and
   composer session state to narrow Rust command/query interfaces, with framework-
   independent mail behavior in the engine. Keep UI preferences/interaction local
   or narrowly shared. Remove fake reply-recipient construction from presentation;
   synthetic message/reply data must be explicitly modeled by the synthetic source.
   Do not generate addresses from a sender's display name. Keep unsupported actions
   visibly unavailable.
5. **Complete typed shortcut settings.** After any required dependency approval,
   introduce typed Rust DTOs and validated persistence; regenerate TypeScript,
   remove frontend JSON transport/schema ownership, and narrow provider responsibilities.
   Preserve bounded worker admission, atomic replacement, symlink protections,
   save failure and uncertain-commit behavior. Never activate an unconfirmed save.
6. **Verify and document the actual result.** Integrate a frontend-test script
   explicitly into verification without changing `bun run test`'s Cargo meaning.
   Refresh active architecture/development guidance; report checks and remaining
   acceptance limits. Apply readability review to all changed source.

Each phase must remain reviewable and buildable. Do not mass-format unrelated
work or add dependencies, speculative crates, providers or generalized interfaces.

## Verification required for implementation

- Deterministic error presentation tests for every generated variant and unknown
  transport failures; negative TypeScript contract assertions and binding drift.
- Router/account/page/reset/race/retry behavior, including missing accounts and
  preserved shell access. Test the observable interface rather than source layout.
- Shortcut resolver tests, typed configuration rejection and save/activation/failure
  behavior; existing Rust storage recovery tests; unsaved-editor navigation tests.
- Engine tests for migrated session behavior, account isolation, unavailable targets,
  text preservation and explicit temporary status. No provider accounts required.
- `bun run fmt:check`, `bun run lint`, `bun run check`, `bun run test`, explicit
  frontend tests, and `bun run --cwd apps/desktop frontend`. For Rust edits, pinned
  workspace rustfmt, locked Clippy with `-D warnings` and locked workspace tests.
- Native keyboard, dialog focus return, IME and Save/Discard flows after structural
  migration. Report unperformed native checks; builds do not establish acceptance.

## Validation requested

The user approved the layout, state ownership and implementation sequence,
including Rust-owned temporary stars/composer state. The user separately approved
the exact dependencies in [the dependency proposal](../dependency-approvals.md#refactor-dependency-proposal).
Production persistence remains a separate design and dependency gate.

## Checks performed for this planning change

Read-only parallel audits covered the current frontend, Rust engine/IPC, shared UI,
workspace tooling and earlier local repository. Only this plan, `AGENTS.md` and the
decision record were edited. Documentation whitespace checks passed for the edited
tracked files; the new plan was also checked for trailing whitespace.

`bun run fmt:check` failed on existing formatting in
`apps/desktop/src/features/shortcuts/provider.tsx`. `bun run lint` failed on existing
frontend violations, including missing block statements in developer tools. These
source files were not changed during this planning task. Builds, type checks,
behavior tests and native checks were not rerun for documentation-only edits.

## Implemented result and verification — 2026-11-17

- Removed the desktop `features/` directory and `app-state.tsx`. Presentation now
  lives in focused shell, inbox, settings, shortcut and dialog modules. Shared
  React context contains only UI preferences/dialog selection. Router consumers
  use typed route interfaces without importing route declarations.
- Root loaders coordinate accounts, temporary engine session snapshots and
  persisted shortcut preferences; failures retain shell/settings access. Inbox
  loaders use declared account/page dependencies, router pending/error rendering
  and invalidation. Page filtering/unread state survives pagination.
- Engine session commands own bounded account-scoped stars, bounded composer
  contents and reply preparation. Unknown targets and oversized updates fail
  without overwriting existing state. Replies never invent recipient addresses
  from display names. These previews remain temporary and sending is disabled.
- Specta bindings now live in `lib/tauri/generated`; the exporter, compile-only
  negative assertions, imports and documentation moved together. Rust owns typed
  shortcut configuration/JSON validation; frontend policy retains native editing
  protection and conflict resolution. Removed duplicate TS schema parsing and
  the obsolete loading/reset effects. The editor uses one router departure guard.
- Shared error messages exhaustively cover generated variants. One small read
  helper handles repeated typed-result/unknown-rejection policy; no prototype
  patches, error-string parsing or command-forwarding layer was introduced.
- Deleted `dev.ts` and intermediate generated CSS. Tauri starts Vite directly;
  the approved Tailwind plugin compiles styles and provides HMR. Desktop frontend
  builds type-check before bundling. Root verification explicitly runs frontend
  tests. Strict Biome checks now pass, including the restored non-null rule.

Passed on the existing Mac/toolchains: frozen Bun installation, root
`bun run fmt` and `bun run verify` (Biome format/lint, workspace rustfmt, locked
Clippy with warnings denied, 17 Rust tests, binding drift, shared/desktop strict
TypeScript and 28 frontend tests); frontend production build and macOS release
`.app` packaging; documentation/source whitespace checks. No install hook was
enabled. The Cargo graph retains existing serde_json 1.0.154; the JS change adds
one Vite integration package and prunes the desktop CLI graph.

Native release UI checks observed pagination preserving both page-filter text and
unread selection, a Rust-backed star update, composer subject retention after
Escape/close/reopen, existing saved shortcut overrides loading, and dirty shortcut
changes blocking search-only section navigation until Discard and leave. No
persistent shortcut changes were saved during this check. The final small cleanup
of redundant shortcut loading state/schema code and explicit dialog unmount focus
restoration passed automated checks/builds; that focus-restoration change was not
retested natively. Full Save/Keep editing branches, VoiceOver, IME, HTML isolation,
performance and clean-machine acceptance were not exercised. Historical hashed
UI evidence was left intact.

The root `bun run dev` lifecycle was launched: Vite became available on localhost
1420 and Tauri compiled/launched `target/debug/hotkey-desktop`. HTTP checks
confirmed the Vite client and transformed app/style modules. This confirms startup,
not a complete native HMR acceptance test. No provider/backend was contacted.

## Update — 2026-11-19

Stars are now engine organizing changes and the composer buffer is a React editing
buffer saved through durable engine drafts (the session preview is removed), so the "Rust-owned temporary stars/composer state" rows above no longer
describe the desktop. Mailbox navigation uses a `mailbox` search parameter instead of
`starred`. See the
[decision record](../decisions.md#sending-real-stars-and-mailbox-navigation-in-the-desktop--2026-11-19).
