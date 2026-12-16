# Production Tauri adoption and initial engine scaffold

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

The user explicitly selected Tauri for production and confirmed the initial
scaffold proposal, React / shadcn Base UI Lyra / Tailwind / TanStack Router,
Rust-owned application behavior and generated Rust-to-TypeScript IPC bindings.
This supersedes earlier statements that framework adoption remains unresolved;
remaining M0 acceptance checks are still open and are not waived.

Production dependency scope and exact approved Specta pins are in
[the scaffold proposal](../dependency-records.md#production-scaffold-proposal). The user prefers Vite;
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
