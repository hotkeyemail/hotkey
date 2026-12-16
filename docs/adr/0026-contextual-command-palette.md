# Contextual command palette

Date: 2026-11-17

The user approved a Superhuman-inspired, search-first command palette: no visible
header, at least 44px result rows, larger icons and right-aligned shortcut hints.
Keep an accessible dialog name and native focus containment/return. Search matches
names and aliases with stable relevance ranking; empty search puts contextual
commands before global ones. No usage tracking or recent-command persistence.

The desktop action catalog extends the shortcut catalog without duplicating its
command definitions. Actions may have no keyboard binding or persisted shortcut
ID. Palette discovery and execution share the keyboard context eligibility rule;
opening the palette retains the underlying route and last mail-surface focus.
Irrelevant commands are hidden; relevant unavailable actions show a reason and
cannot execute. Exit Settings is Settings-only and preserves account/starred state.

Open developer tools is global, with native Rust reporting debug-build eligibility
and retaining enforcement on execution. Check for updates is globally discoverable
but explicitly disabled until updater integration is implemented. This adopts no
updater dependency, engine registry, provider behavior or public automation API.
