# Strict frontend folder structure

Date: 2026-11-25

The user replaced the earlier rule that put all reusable logic in named `lib/`
folders. An audit found React hooks loose in component folders, exported from
provider files, and inside twenty `lib/` module indexes, so hooks lived in four
different kinds of places. The agreed rules, written into
[development](../development.md#frontend-folder-structure--2026-11-25) and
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
