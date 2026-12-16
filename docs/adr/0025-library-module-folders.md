# Library module folders

Date: 2026-11-17

The user requires every desktop `lib` module to live in its own named folder,
with its implementation, tests and internal helpers together. Error and router
entry points now use `lib/error/index.ts` and `lib/router/index.ts`; their tests
are colocated. Callers import the folder. Keep the `lib` root free of loose
modules/tests and do not leave compatibility forwarding files. This is a standing
agent instruction; the move changes no runtime behavior or dependencies.
