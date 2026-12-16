# Desktop stack and shared UI

Date: 2026-11-18

Status: accepted

## Context

Hotkey needed a production desktop framework that could host the Rust engine and expose a typed contract to the frontend. The desktop also needed to share reusable visual primitives while retaining control of native window behavior and mail-specific UI.

## Decision

- Use Tauri for the production desktop, with React, shadcn Base UI Lyra, Tailwind, and TanStack Router in the webview. Use Vite for the frontend and Bun for package management and scripts. Rust owns application behavior, and generated Specta bindings expose the typed IPC contract. Keep desktop IPC permissions and the content security policy narrowly scoped.
- Keep reusable components and Tailwind styles in the private, source-only `@hotkey/ui` package. Desktop owns routing, feature layouts, application state, command dispatch, and IPC. The shared package is independent of the desktop application, Tauri, and email providers. Reuse compatible styling and components from the earlier Hotkey UI, retaining license notices and bundled fonts. Adopt adapted shadcn sidebar and command primitives, including cmdk. See the [dependency records](../dependency-records.md).
- On macOS, use compact overlay chrome with real traffic lights and an underlying native window title. Desktop Rust owns native window chrome, including button visibility and native materials. Setup opens with its own button-free chrome and the mail shell restores the normal app chrome. The mail sidebar uses the native material with a solid surface under reduced transparency.
- Enable Tauri's macOS private API support for the transparent window behavior used by onboarding. Rust handles native chrome changes, and a failure to apply the requested appearance leaves the app usable.

## Consequences

The shared package can evolve with the desktop frontend while feature behavior and platform permissions stay with the desktop application. Private WebKit API use can affect Mac App Store review. The choice leaves direct, notarized distribution available.

Open: Revisit use of private macOS APIs before pursuing Mac App Store distribution.
