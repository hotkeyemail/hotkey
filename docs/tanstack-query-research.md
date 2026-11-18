# TanStack Query for Rust-backed desktop data

Research date: 2026-11-17. Recommendation only; no dependency adoption or product decision.

> Status 2026-11-18: the user chose to adopt Query now rather than in M1. The
> implemented policy is recorded in [decisions](decisions.md#tanstack-query-for-rust-snapshots--2026-11-18);
> this note remains the research evidence.

## Recommendation

**Keep Router loaders for M0. Reevaluate TanStack Query in M1 when local storage queries have multiple live consumers or Rust background changes need targeted refresh.** Query works with promise-returning Tauri commands; HTTP is not required. It would manage frontend snapshots, subscriptions and request lifecycle, not make IPC itself faster or replace Rust persistence/synchronization. [Query functions](https://tanstack.com/query/v5/docs/framework/react/guides/query-functions), [Tauri commands](https://v2.tauri.app/develop/calling-rust/).

The present app has one paginated inbox query and a handful of root snapshots. Router already provides loading, caching, navigation coordination and recovery. Adding Query now primarily trades broad reloads for an additional cache, integration policy and tests. M0's open accessibility, isolation and performance gates remain higher priority; Query cannot close them. M1's real local storage and command semantics will make its value easier to measure. This is an engineering recommendation, not measured performance evidence.

## Evidence from the shared checkout

Inspected the working tree, including uncommitted user changes, rather than only HEAD. Read root AGENTS, specification, decisions, M0/M1 roadmap, development guidance and approved organization plan. No nested AGENTS files were found under apps, crates, packages or docs. Read the repository Rust skill and relevant result/error, lock/await and serialization rules for read-only IPC inspection. No Rust correctness audit is claimed.

| Current code | Consequence |
| --- | --- |
| `apps/desktop/src/routes/__root.tsx` concurrently loads accounts, session and shortcuts with `Promise.allSettled`; each failure is retained independently; root `staleTime` is Infinity. | Shell/settings survive partial failures. A caught failure becomes successful loader data and needs explicit refresh. Preserve this recovery behavior. |
| `routes/index.tsx` validates offset, depends on account/offset, waits for parent account discovery and reads a 25-message page. | Route loading is already correctly located. Starred/unread/text filtering is currently presentation over a page, not a Rust search query. |
| `components/inbox/index.tsx` calls `toggleStar`/`prepareReply`, checks generated results, then awaits `router.invalidate()`. | Successful mutations discard returned session snapshots and reload unrelated root data and inbox. This is the strongest current opportunity for targeted refresh. |
| `components/dialogs/compose-preview.tsx` keeps an editing buffer, guards saving, updates Rust on close and invalidates before closing. | Preserve text on errors and distinguish mutation success from subsequent refresh failure. It is explicitly session-only, not durable save. |
| `components/shortcuts/provider.tsx` checks save results and activates its local validated config only after success. | Query is optional here; it should not duplicate the browser shortcut resolver or override an unsaved editor. |
| `lib/tauri/generated/bindings.ts`, `lib/tauri/result.ts`, `lib/error/index.ts` | Specta commands return discriminated results; `readCommand` already unwraps them and produces sanitized errors. No new error framework is necessary. |
| Desktop Rust `commands.rs`/`session.rs`; engine `session.rs` | Bounded fixture reads and Rust-owned temporary session mutations exist. Snapshots have no revision field. No production provider, durable mail storage or background mail event integration is established. |

These paths are relative to `apps/desktop/src` except where qualified. Product constraints come from [specification](project-spec.md), [decisions](decisions.md), [roadmap](roadmap.md) and [organization plan](code-organization-plan.md).

## Benefits and overlap with Router

Router's cache is keyed by route identity/dependencies and supports freshness, preloading and stale-while-revalidate. Query is useful when a resource must have an identity independent of a screen: the same message in list/reader/dialog, counts shared across screens, targeted account invalidation, pagination and background refresh subscriptions. It also exposes pending/error/mutation states. Router alone remains a reasonable alternative for today's small route-owned dataset. [Router data loading](https://tanstack.com/router/latest/docs/framework/react/guide/data-loading), [external data loading](https://tanstack.com/router/latest/docs/framework/react/guide/external-data-loading).

If adopted, use one stable QueryClient in desktop integration, supplied through Router context and QueryClientProvider. Routes still validate navigation and preload/await required queries; components subscribe to those same query options. Do not retain loader snapshots as a separately updated mail store. Keep focused options/key policy in a named `lib` folder and generated commands in `lib/tauri`. Shared UI must remain independent.

Choose freshness deliberately: `ensureQueryData` returns existing cached data unless absent; background stale revalidation requires its corresponding option. Use a freshness-checking fetch when navigation must await fresh data. Configure Router `defaultPreloadStaleTime: 0` when Query should decide preload freshness. Do not blindly copy current upstream examples: documentation is rolling and may show newer APIs than a pinned release. Existing error/loading defaults remain; a Query suspense integration additionally needs Query error reset coordinated with Router retry/reset. Never copy upstream raw-error rendering. [QueryClient API](https://tanstack.com/query/v5/docs/reference/QueryClient), [Router integration](https://tanstack.com/router/latest/docs/framework/react/guide/external-data-loading).

## Required policies if adopted

### Ownership and errors

Rust remains authoritative for mail rules, capability checks, persistence, durable operation status and provider retries. Query stores replaceable snapshots only. React owns unacknowledged editing buffers. Do not persist Query caches or use paused mutations as a durable outbox. A successful Rust session-preview command still does not mean a draft survives restart.

A query function must resolve data or throw/reject to enter Query's error state. Passing `commands.inbox(...)` directly would cache `{ status: "error", error }` as success. Use the existing `readCommand(commands.inbox(request), describeCommandError)` inside the query function. Mutation functions need equivalent unwrapping before `onSuccess`; `null` success from shortcut save is valid, whereas undefined query data is not. Keep exhaustive generated-error mapping and unknown transport fallback; no string parsing, duplicate DTOs, prototype patches or generated-file edits. The current helper deliberately loses error kinds in its sanitized Error; leave retries off unless a later typed policy genuinely needs to retain a safe discriminant. [Query functions](https://tanstack.com/query/v5/docs/framework/react/guides/query-functions).

### Offline, refresh and retry

For reads of Rust local state and commands that durably enqueue locally, set `networkMode: 'always'` on queries **and mutations**. The default `online` can pause work based on frontend connectivity despite local IPC being usable. `offlineFirst` runs initially but can pause retries; it is not the correct substitute for always-available local operations. Neither option establishes provider connectivity; Rust handles that separately. Avoid globally lying to the online manager to accommodate IPC. [Network modes](https://tanstack.com/query/v5/docs/framework/react/guides/network-mode).

Query defaults include immediately stale data, refetch on mount/focus/reconnect, three query retries and five-minute inactive garbage collection. Start with explicit per-resource freshness, `retry: false`, `refetchOnWindowFocus: false`, `refetchOnReconnect: false`, no polling, and a bounded cache retention policy. Use Infinity freshness only with reliable invalidation/reconciliation; avoid `static` for changeable mail. These are proposed policies, not upstream defaults. [Important defaults](https://tanstack.com/query/v5/docs/framework/react/guides/important-defaults).

Mutations default to no retries; keep that explicit. Do not retry `toggleStar` (a second execution reverses the first), uncertain sends or `commitUncertain` saves. A transport failure can occur after Rust committed. Reconcile against Rust before repeating actions. Query's mutation tracking and serial scopes can help UI ordering but do not provide cross-window idempotency, durable acknowledgment or exactly-once delivery. Separate a successful command from a failed refresh so the UI does not invite executing an already committed command again. [Mutations](https://tanstack.com/query/v5/docs/framework/react/guides/mutations).

### Keys, invalidation, events and races

Use array keys containing every input to the Rust query, for example `['mail', accountId, 'inbox', { offset, limit }]` and future `['mail', accountId, 'message', messageId]`. Resolve the default account to its actual ID before keying. Include mailbox/search/sort/filter inputs when Rust actually consumes them; don't include today's presentation-only filters. Session preview is currently global, so its key must reflect that rather than pretend there are separate account drafts. Never key messages solely by message ID. [Query keys](https://tanstack.com/query/v5/docs/framework/react/guides/query-keys).

On confirmed changes, invalidate the smallest affected resource family. Archive/move will affect pages, counts and possibly multiple mailboxes; invalidating only the visible page is insufficient. Mutation-returned snapshots can update exact keys with `setQueryData`, but older in-flight reads and out-of-order mutation responses can overwrite them. Cancel relevant frontend reads before replacement and serialize conflicting operations; for robust future concurrency add Rust-issued revisions/generation checks. Query alone cannot infer domain ordering. Prefer invalidate-and-read over complex optimistic mail edits initially. [QueryClient invalidation/update/cancellation APIs](https://tanstack.com/query/v5/docs/reference/QueryClient).

Future Rust change events should carry minimal scoped identifiers/revisions, trigger coalesced invalidations, and have listener cleanup. Install listeners before initial reads or use a revision handshake to close the read/subscribe gap; reconcile on window return/restart to recover missed events. Each webview cache needs its own updates. Events are notifications, not authoritative storage. Tauri supports events and channels; channels suit ordered streaming, but neither removes the need for application reconciliation. This event policy is a proposed design, not existing Hotkey behavior. [Tauri frontend communication](https://v2.tauri.app/develop/calling-frontend/).

### Cancellation, memory and privacy

Query supplies AbortSignal, but cancellation only stops underlying work if the transport consumes it. Current generated Tauri calls expose InvokeOptions without an AbortSignal cancellation contract; wrapping invoke in a query does not cancel Rust work. Frontend cancellation can prevent an obsolete result updating the cache, but expensive future Rust searches need explicit request IDs, bounded concurrency and cooperative cancellation. Aborting a UI wait never proves a mutation was rolled back. Query suspense hooks also have documented cancellation limitations. [Query cancellation](https://tanstack.com/query/v5/docs/framework/react/guides/query-cancellation), [Tauri commands](https://v2.tauri.app/develop/calling-rust/).

Current pages contain full bodies, so retaining many query pages duplicates sensitive Rust data in JS memory. Bound page retention and body caching; gcTime is a time policy, not a byte limit. Avoid unlimited infinite-query pages and persistent/dehydrated mail caches. Clear account data and mutation variables/results on removal or session changes; do not retain compose contents through mutation history unnecessarily. Keep content out of keys, telemetry and diagnostics; even account IDs/search terms need care. Do not ship Query devtools by default. Cache eviction is not secure memory erasure and Query does not isolate untrusted HTML. [Important defaults](https://tanstack.com/query/v5/docs/framework/react/guides/important-defaults), [QueryClient removal/clear APIs](https://tanstack.com/query/v5/docs/reference/QueryClient).

## Future dependency proposal checkpoint

No installation is recommended now. If M1 demonstrates duplicated subscriptions or frequent unrelated reloads, the concrete evaluated candidate is **`@tanstack/react-query@5.108.0`**, desktop runtime only, from [TanStack source manifest](https://github.com/TanStack/query/blob/main/packages/react-query/package.json). Read-only registry metadata independently confirmed that published version and exact runtime dependency `@tanstack/query-core@5.108.0`; React and type peers accept ^18 or ^19, matching the current React 19 major. Recheck metadata before approval; this is not a compatibility test.

The upstream [MIT license](https://github.com/TanStack/query/blob/main/LICENSE) fits the project's open-source direction and customary copyleft combination, with notices retained; final application redistribution review remains open. Maintained v5 docs, current published metadata and upstream test scripts indicate ongoing maintenance, not a security guarantee. No vulnerability audit or full transitive/source review was performed. Supply-chain code runs in the trusted webview and can access cached mail; avoid adding devtools/persistence/Router integration packages incidentally.

Costs: two runtime packages, JS bundle/heap overhead, key/freshness/invalidation policy, migration of loader consumers and retry/error integration tests. No new Rust crate, native SDK, server, hosted account or provider account is required for local fixture use. Exact bundle/startup/memory costs are unmeasured. Existing Router loaders plus focused invalidation are the recommended immediate alternative; a bespoke global cache would add more maintenance than it saves once shared resources become real. Any adoption still requires explicit approval and Bun-managed exact pins/lockfile review.

After approval, verify generated result failures are errors, safe transport fallback, offline local reads/mutations, one shared request per key, cross-account separation, targeted refresh, shared route recovery, command-success/refresh-failure distinction, uncertain saves without retry, slow read versus mutation races, missed-event reconciliation and cache clearing. Use deterministic IPC mocks, existing binding drift/type/frontend checks and root `bun run verify`; measure IPC calls, bundle size and native memory/interaction behavior before claiming improvement. Provider integration and M0 acceptance remain separate gates.

## Limitations and validation

Only this note is authored by this research task. Production code, manifests, lockfiles and accepted decisions are unchanged. Online evidence is first-party TanStack v5 documentation/source and Tauri v2 documentation; the npm registry was used solely to corroborate published package metadata. Rolling docs may differ from installed Router 1.170.46 and any future pinned Query release; validate APIs against that exact release during implementation. No benchmark, live-provider run, runtime prototype, vulnerability audit or adoption compatibility build was performed. Builds/tests were skipped for this documentation-only task. `git diff --no-index --check /dev/null docs/tanstack-query-research.md` passed.
