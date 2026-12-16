# Shared router recovery states

Date: 2026-11-17

At the user's request, use the earlier Hotkey desktop's router-wide fallback
approach with the current visual system. Shared error/loading/not-found modules
live under `components/`; `lib/router/index.ts` owns their default configuration and
pending timing. Routes inherit the defaults. Retain safe generated-error messaging,
loader invalidation plus render-error reset, and a real return-to-inbox action.
Do not copy raw diagnostic rendering, unsupported contact links or app-close IPC
from the reference. These states add no provider or persistence capability.
