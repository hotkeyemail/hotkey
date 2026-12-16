# Frontend architecture and ownership

Date: 2026-11-25

Status: accepted

## Context

The desktop UI needs to display Rust state, support local editing, and recover from failed reads without creating a second authority for mail behavior. Mixing application state, router configuration, and feature hooks into shared frontend modules made ownership hard to follow and enforce.

## Decision

- Rust owns application data, mail rules, persistence, and retries. The engine and desktop adapter retain separate responsibilities. React owns presentation and editing buffers. Generated Specta bindings carry the IPC contract. Map known failures to safe messages and use a sanitized fallback for unknown transport failures.
- TanStack Router owns navigation, validated URL state, loaders, screen composition, and shared loading, error, and not-found behavior. Retry reloads failed data and resets render errors. Loaders use the same query options as their screens, so navigation and rendering agree on which Rust data to fetch.
- TanStack Query holds replaceable in-memory snapshots of Rust state. Local IPC stays available when the browser reports that it is offline. Disable automatic Query retries and apply command results after Rust acknowledges them. When a transport failure may have followed a committed change, reread the affected state to reconcile it. The cache is disposable, and durable mail operations belong to Rust.
- Keep hooks with the features that use them. Reserve `lib` for React-free logic shared by multiple features. The shared router configuration belongs with routing because it composes React screens and recovery states. See the [TypeScript conventions](../typescript.md).
- Use Biome for frontend formatting and strict linting, including enforcement of the `lib` boundary. TypeScript compiler checks still apply, and generated files stay with their owning tools. See the [dependency records](../dependency-records.md).

## Consequences

A reload can reconstruct the displayed mail state from Rust and the route. Keeping query consumers with their features limits coupling while allowing shared, React-free query definitions where needed. Router-level recovery gives screens consistent behavior without exposing raw diagnostics.
