# @hotkey/ui

Private, source-only Bun workspace package for shared React components, local
SVG icons, CommitMono fonts and neutral light/dark theme styles. It does not own
Tauri, routing, mailbox behavior, application state or provider integration.

```tsx
import { Button, Dialog, Input, Label, Toggle } from "@hotkey/ui";
import { CloseIcon } from "@hotkey/ui/icons";
```

Components live under `src/components/<name>/index.tsx`; the components barrel is
the public package entry. Additional exports include Select, Sidebar, Command,
Notice and Spinner. Consumers own controlled values, actions and error presentation.
Dialog uses a native modal; cmdk handles command filtering and keyboard selection.
Select uses Base UI: supply value/label items and an accessible trigger name.

## Styles and fonts

Import the shared theme through the consumer's stylesheet:

```css
@import "@hotkey/ui/styles.css";
@source "./**/*.{ts,tsx}";
```

The desktop compiles this through Tailwind's official Vite plugin. Do not build
or load a second shared stylesheet. Shared source scanning discovers component
utility classes. `@hotkey/ui/globals.css` is a compatibility alias for the same
entry. Theme and motion preferences belong to the consumer.

Import `@hotkey/ui/fonts.css` through Vite to include local CommitMono regular
weights 400/500/600/700. Vite rebases and fingerprints font URLs. Menlo remains a
fallback. React/React DOM are pinned peers; Vite consumes TS source directly.
There is no emitted package distribution or separate bundler.

App chrome and controls disable text selection. Inputs, textareas,
contenteditable regions and `[data-selectable]` preserve native selection.
Apply that attribute to reader text, not a container containing toolbar buttons.

## Checks and notices

`bun run --cwd packages/ui check` runs strict TypeScript. Root Turbo checks this
package before desktop through `^check`. Use the root Bun lockfile.

[THIRD_PARTY.md](THIRD_PARTY.md) is the single source attribution/provenance index.
[LICENSE](LICENSE) preserves the complete Hotkey MIT, shadcn MIT, CommitMono OFL
and Remix Apache 2.0 notices, each with its own scope. The desktop emits the exact
file as `dist/licenses/hotkey-ui-LICENSE.txt`; other consumers must retain the
relevant notices when redistributing these assets. The application license is
still undecided.
