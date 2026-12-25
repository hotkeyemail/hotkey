# TypeScript and React

Rules for the desktop frontend in `apps/desktop`, the shared `packages/ui` and the TypeScript services in `infra/`. They add to the [coding standards](../CODING_STANDARDS.md).

## Tooling

Bun runs JavaScript tooling. Biome formats and lints, strictly and with warnings as errors (`bun run lint`, `bun run fmt:check`). Notable rules: no `any`, no `console`, no non-null assertions, no unused imports or variables, exhaustive hook dependencies and no `dangerouslySetInnerHTML`. Use Biome's safe fixes (`bun run lint:fix`).

## Frontend layout

- `routes/` owns validated navigation, loaders, screen composition and the shared router configuration in `routes/router.ts`, including TanStack Router's shared loading, error and not-found defaults. Retry reloads failed data and resets render errors.
- `components/` owns presentation. A feature folder holds its components, a `hooks/` folder with one hook per `use-<name>.ts` file, a `helpers/` folder for pure single-feature logic, and colocated tests. No hook is exported from a provider or component file. `index.tsx` is the feature's screen or section entry. App-level pieces live in `shell/`; cross-cutting preferences in `preferences/`.
- `lib/` holds only React-free logic shared by two or more features: one folder per module with an `index.ts` entry and colocated tests, imported by folder.
- `packages/ui` owns reusable primitives and theme styles. Keep the Tauri → Vite → Tailwind lifecycle in one pipeline.

Enforced by: Biome `noRestrictedImports` for `lib/` (no React, no TanStack Query hooks, no components), and review for the rest.

## State

TanStack Query hooks live in the feature that calls them. React owns UI state and edits awaiting acknowledgment. Rust owns the shortcut schema; `lib/shortcuts` owns browser key-event policy.

`lib/current-view` decides which list the person is viewing. The sidebar and the Inbox read it as they render, and the route loader calls it only to warm the queries they read. A loader's answer is kept with its address and can be out of date when the person returns, so a screen never takes the account or list from it unless the route waits for a new answer, as Drafts does.

`navigateAccountScope` in `lib/account-scope` is the only way to change which account the sidebar lists. It stores the choice, opens the account's Inbox or Drafts, and recovers when either step fails, so no caller does those steps separately.

Enforced by: review.

## IPC and errors

Generated Specta IPC lives in `lib/tauri/`. Use the exhaustive generated failures in `lib/error` plus a safe fallback for unknown transport failures. Raw diagnostics stay out of the UI.

Enforced by: the type check, and the contract drift checker.

## Types and control flow

Descriptive names, explicit public types and straightforward control flow. No `any`, no assertions without a stated reason.

Enforced by: Biome and the type check.
