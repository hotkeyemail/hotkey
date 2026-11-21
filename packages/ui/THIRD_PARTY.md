# UI source attribution

[LICENSE](LICENSE) contains the complete notices for the material below. The
Hotkey application license remains undecided. Vite copies LICENSE byte-for-byte
to `dist/licenses/hotkey-ui-LICENSE.txt`; keep that asset when distributing fonts
or retained UI source. The notices cover retained material, not a complete
inventory of dependencies in Cargo.lock or bun.lock.

| Material | Origin | Notice in LICENSE |
| --- | --- | --- |
| Adapted Hotkey components and theme | Older Hotkey repository, commit `cc46e568330ccbf036e0cc4ca7ed033c5c4037b2` | Hotkey UI MIT |
| Base Lyra components and styling | shadcn-ui/ui; original stylesheet revision `e62c9435fff729a175f38983dee73b2cb4f6a069` | shadcn MIT |
| CommitMono 1.143 regular fonts, weights 400/500/600/700 | [CommitMono](https://github.com/eigilnikolajsen/commit-mono) | SIL OFL 1.1 |
| Local SVG icon geometry | [Remix Icon v4.6.0](https://github.com/Remix-Design/RemixIcon/tree/v4.6.0) | Apache 2.0 |

## Adaptations

The older repository supplied Button variants, Input, Label, Spinner,
theme tokens and font assets. Components use the approved Base UI/cn stack;
Dialog uses the native modal element. Command uses cmdk, and Sidebar keeps the
fixed desktop subset of the Base Lyra source. Icons forward SVG attributes and
accessible names while retaining upstream geometry. No separate icon runtime
or service is required. Desktop owns application state and behavior.

Exact shadcn registry revisions/hashes and dependency approvals are retained in
[dependency approvals](../../docs/dependency-approvals.md). Later sidebar and
command registry snapshots from `https://ui.shadcn.com/r/styles/base-lyra/`:

- sidebar.json: `74a5c0e72817f96807016cbac8b135804778235f5013e2f9c1c21824d23311e5`
- command.json: `9e018bbc843b9e7547d92c8c8c254fdb52d348dc6d309c501f1b80cdb8b8d9ae`
- tooltip.json: `865ab7806455ec56117ad293470b8fb5ef0c767c0f4abbee11efc2fd1683f193`
- collapsible.json: `804c4f88bd8babb75cc04aa4c5c394334358fc0765240b13ff2e9544017a9da1`

`components.json` configures the pinned shadcn 4.23.0 CLI for the base-lyra style, so further
components arrive with `bunx --no-install shadcn add <name>` and are then adapted to the
local folder layout and relative imports. `shadcn init` cannot detect a framework in this
source-only package, so the file was written by hand following the manual installation guide.
`GoogleIcon` is a single-colour Google "G" mark added by the maintainer.

## Font provenance

The four original font binaries remain unmodified. Their original SHA-256 hashes:

| File | SHA-256 |
| --- | --- |
| CommitMono-400-Regular.otf | `58c55c192a94cba2b7c3868d90ed418087e5b4e645c104bb6bdc13665252623e` |
| CommitMono-500-Regular.otf | `f4b4f7cb1e0f904e767d1d897b3c0694772390157f97a5fe5e67ee9f6f288d02` |
| CommitMono-600-Regular.otf | `a5199b9f3bb01c40a2ddd535197d06494d3c048c0a4bc382cd8681aa1864f775` |
| CommitMono-700-Regular.otf | `5edc25e28f79d68f974d4bedc2704e9c93f3eaa645f8c5b85f5a73718c82589c` |

## Icon provenance

Hashes below identify original SVG source bytes, not adapted TSX wrappers.
Source paths are relative to the Remix Icon v4.6.0 repository's `icons/` directory.

| Local TSX file | Upstream SVG | SHA-256 |
| --- | --- | --- |
| archive.tsx | Business/archive-2-fill.svg | `3116471414e8a8558f09a1592676cbcebd93e5068db6635884c02eb8f2b84c5a` |
| arrow-up-right.tsx | Arrows/arrow-right-up-line.svg | `4cda2791f28ca17397cada507f1b53e82cf3683a81e08e722342efe310b4f707` |
| check.tsx | System/check-line.svg | `b83a64bf881169d5edeaa6134a7ba37192f0ddc80c2e2a890578ae0f2f8f9169` |
| chevron-down.tsx | Arrows/arrow-down-s-line.svg | `4b0bf8a45d554ba97d8115ef2713010f196ad49d57eeecb8a42d4839a5ba8f9e` |
| chevron-up.tsx | Arrows/arrow-up-s-line.svg | `16a65c8f89983508e145c681e40889825d6f8f45faa30f895a3faed65cb7072e` |
| chevron-left.tsx | Arrows/arrow-left-s-line.svg | `7d0407d47b59e7d69446ef81b79e95c5d5a4085e7fa7ba30770556b67197407e` |
| chevron-right.tsx | Arrows/arrow-right-s-line.svg | `2c579a4dbaf25e19a128d71e04f4cf43b19ad2487a0076ff7e7e5a94c9b3e013` |
| circle.tsx | System/checkbox-blank-circle-fill.svg | `cc93f79801d8743c1a574917ba42b6de91c85d237dfe88ed659075188499d080` |
| forward.tsx | System/share-forward-fill.svg | `7d73a67382ad220c5888d23a35eb6398f14b8042e0bd80ae056e2348364b39e0` |
| keyboard.tsx | Device/keyboard-fill.svg | `930a88cbe75f567b02c2a0a2fbda0a578393e31e1df97bce1399279da4d23d0a` |
| laptop.tsx | Device/macbook-fill.svg | `e11486a523f665d3c316dae0ba776db076f0600d433b135cb41ea6d02593c781` |
| lock.tsx | System/lock-fill.svg | `5bd6b3b9028a163c64a1c9b4e4e6d14f31802577ae72166fdfaf1c529b055dca` |
| monitor.tsx | Device/computer-fill.svg | `61f19a23fbe98b7020767762fc4e3b67cc1942305f23653fcbd7eb25a9217272` |
| moon.tsx | Weather/moon-fill.svg | `2f50c564758c7ab8310a60fb774da9d13880774cd3959448d8624ac873807c83` |
| more-horizontal.tsx | System/more-fill.svg | `f6189eaf04aeb7f380ed6873ece8ab6e5197c78eb0516175c706c1cf025c4b91` |
| palette.tsx | Design/palette-fill.svg | `ccfabce6677be751d52dbad543ac49efc61ddfbdebacbf482475d36682143d56` |
| pencil.tsx | Design/edit-fill.svg | `c634620d8fb46fd703af0b21cc1bae2ce895dd3b0491a98a279daed0c56e2f6b` |
| refresh-cw.tsx | System/refresh-line.svg | `6768ce94b9e55f865945bf27ae1a238303f0d1d5d0f6e2bedfd4d4123a578d23` |
| reply.tsx | Business/reply-fill.svg | `92f6ea7ad5e589a87ef49d143742f958671ed5ea635ddd7100b5d8db402db6fe` |
| reply-all.tsx | Business/reply-all-fill.svg | `cee78616d2a57296b9b04c3bbc1c43f03291baadd8930a6e538a553b1d0443b7` |
| shield-check.tsx | System/shield-check-fill.svg | `0dfb6acada0a39fd892a4082df6a87ddce61d9317b48c3b4fe91baaa5bcc2011` |
| sun.tsx | Weather/sun-fill.svg | `4fae37b82042a792c2ebb3d818774fa63cf8e8dfc200146a3bfda430947b3838` |
| user-round.tsx | User%20%26%20Faces/user-fill.svg | `ae089e9c4b7209ad824c984bfdbee0847c50479961983b01f5c93452edf8d225` |
| side-bar.tsx | System/side-bar-line.svg | `ae6159841ea31099c9ad12114e8c79f806000639b8a2fb83a6f692371c2f3e08` |
| sidebar-unfold.tsx | System/sidebar-unfold-line.svg | `6c4a88a78b63c5983d40ece0c8cbf18d8a1b1207f3aecc34ae860eb01625f820` |

The folder icons `bell.tsx`, `flag.tsx`, `message.tsx`, `messages.tsx`, `tag.tsx` and
`users.tsx` are original artwork for Hotkey, not adapted from a third-party source.
