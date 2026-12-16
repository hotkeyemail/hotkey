# Shared UI package extraction

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

At the user's request, reusable desktop UI is extracted to private `@hotkey/ui`
under `packages/ui`. Its interface exposes Button/buttonVariants, controlled
Dialog and Toggle, and a shared Tailwind CSS entry. Desktop owns feature layouts,
routing, app state, settings content, command/composer content and Rust IPC.
The package must not import desktop, Tauri or provider concerns. It is source-only,
consumed by Vite/Tailwind, with React/React DOM peers and existing approved pins.
This adds no external dependency/version, distribution build tool, publication
or product scope.
