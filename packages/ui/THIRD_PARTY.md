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
[dependency approvals](../../docs/archive/dependency-records.md#tauri-frontend-components-and-routing). Later sidebar and
command registry snapshots from `https://ui.shadcn.com/r/styles/base-lyra/`:

- sidebar.json: `74a5c0e72817f96807016cbac8b135804778235f5013e2f9c1c21824d23311e5`
- command.json: `9e018bbc843b9e7547d92c8c8c254fdb52d348dc6d309c501f1b80cdb8b8d9ae`
- tooltip.json: `865ab7806455ec56117ad293470b8fb5ef0c767c0f4abbee11efc2fd1683f193`
- collapsible.json: `804c4f88bd8babb75cc04aa4c5c394334358fc0765240b13ff2e9544017a9da1`
- popover.json: `f138b6e27abbd76c0ecb0bf3bfb3ff15ceee273e9bee225effbc9386d68fdd9e`
- dropdown-menu.json: `a12bd6c29422b6aa44b3581cceb2be786f6c81e8498bed3096dbe0b6d857e674`
- button.json: `d4fa1b8055c871576601a95c6993e399db880f62e00e21b7c0c83b9e6190760b`
- input.json: `23d2a71863af80e17277cdf25f9ebc172e6e286d536a7abd4f01302a13e57cab`
- label.json: `b59fd09e97cb48eb8af617b358e178f645d31dcec668eaebe326a194e326e8f6`
- checkbox.json: `f02307dc40b572715b4214b23c8374d514c1a9cd11df121f60609484f0181bec`
- kbd.json: `c394295f403879183ddc8de5107756f04472c95033a49a059e96977f883c6879` (downloaded 2026-11-25; only the `cn` import path and trailing commas differ)

Button, Input and Label were refreshed from these snapshots on 2026-11-23, replacing the older
adapted versions; Checkbox draws its check with the local `CheckIcon` instead of the registry's
icon placeholder.

`components.json` configures the pinned shadcn 4.23.0 CLI for the base-lyra style, so further
components arrive with `bunx --no-install shadcn add <name>` and are then adapted to the
local folder layout and relative imports. `shadcn init` cannot detect a framework in this
source-only package, so the file was written by hand following the manual installation guide.
The **Status** and **Editable** components, and the as-child helper Status needs, come from
[shadcn.io](https://www.shadcn.io) (MIT), which serves them only with a free account token. The
registry items downloaded on 2026-11-23 have these SHA-256 hashes: status.json `1358a3dcabf4afcd2d9fd722bf15ed2b50656c9c3cb60e21985c63ad789b00bc`,
editable.json `5d4cd753dd808cc6dd32543806867193d455db8aa7510179d9f753dae1d8a8d5`. They are vendored with only their imports changed, and add the exact
dependencies `@ark-ui/react` 5.40.1 (Editable) and `tailwind-variants` 4.0.2 (Status), both MIT.
Menus and popovers fade in through the package's `.ui-popup-fade` keyframes instead of the
`tw-animate-css` classes the generated source used.

`GoogleIcon` is a single-colour Google "G" mark added by the maintainer. `MicrosoftIcon` and
`FolderAddFillIcon` use Remix Icon geometry like the other local icons.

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
| folder-open-fill.tsx | Document/folder-open-fill.svg | `6f0f99e49039e2f88b0d537745508294c1817b24fd37b9f6a47c8aee2f665501` |
| folder-2-line.tsx | Document/folder-2-line.svg | `454ce410bbc9c6b971897e95ee0d2aa14d61c02bb69d5af5feff4c12ca173625` |
| folder-2-fill.tsx | Document/folder-2-fill.svg | `48e9b18c0627be4b173462b42b7195faeafd28333fd102d554cce2825449990d` |
| folder-open-line.tsx | Document/folder-open-line.svg | `0e77568cc54466cbf150837352b470bd714bbe4488195a47d2600abdd90a6867` |
| folder-add.tsx | Document/folder-add-line.svg | `ab2ff9afb413fba3be60af3a316c4aad79d1e7f0aa5a47fbd4e777d3f8e2f15f` |
| user-add.tsx | User%20%26%20Faces/user-add-line.svg | `5a704b011e3e9ab7f31342344d2e15666f837c41fd25731d3589cb6282e23618` |
| user-unfollow.tsx | User%20%26%20Faces/user-unfollow-line.svg | `ad61b9e1da90be0dcfea9bb2ec18841357e4bce07e7349ffef791bd0ce9f1f04` |
| grip.tsx | Editor/draggable.svg | `a2dde9ca77c6f92ee3bec88ad0b93d66495dea63d43bf07cc6613d022274c0b8` |
| briefcase.tsx | Business/briefcase-fill.svg | `9c772a7db704dad2ccbe6a574c6e8ca4b0cafd8fdf0e2ab6a417ffef750f993c` |
| home.tsx | Buildings/home-4-fill.svg | `2ea4a92aeaba6f311a32cfa1f1434852073c4a8987c8993c8a7831f3827fe725` |
| heart.tsx | Health%20%26%20Medical/heart-fill.svg | `1eb666b2900eb6794f4684b6671a0efc977482085b2fb3f353dfb634ce63ccf2` |
| building.tsx | Buildings/building-fill.svg | `ed418a453292005244f278b75cc2c90c8cfe049919831c15f1f0998ce0476dd3` |
| graduation.tsx | Others/graduation-cap-fill.svg | `f79647f55885649d83fbe2339e44521043eac31898cec560d4b1174b60c636d8` |
| shopping.tsx | Finance/shopping-bag-fill.svg | `e64b10ad2bacaca9a8d546bc50201d52941c21251823551b2b30cb928bde9c97` |
| code.tsx | Development/code-s-slash-fill.svg | `daa927c289019fa5352855afc6c963d485158471ef390a5c390ebfacbbddf8bf` |
| key.tsx | Others/key-fill.svg | `b3cfe06ff52e7ea215d3c51e83c7b8ab5d70e8029d77fe0f26138a33c026b933` |
| game.tsx | Device/gamepad-fill.svg | `6a69ac90c2d8964c01e453e9cdf8e4ef8d5a22c348cda17bf48be8d24fc80ff6` |
| music.tsx | Media/music-fill.svg | `95fad4b6b631c6dd5cb50c72d07992dbd130f2445c22740ba4a1f67b34bef4fa` |
| camera.tsx | Media/camera-fill.svg | `593b17c98911479cbcd43b50885ad8ae6e6209946ed37723c906c7a71b5d592d` |
| plane.tsx | Map/plane-fill.svg | `6b94b54e2f8396d9b34afcc15dc700bf190980808deb214b54d957bdfb5ecb48` |
| car.tsx | Map/car-fill.svg | `604ee4c018dcf5d559a15e535b60b71a96b81d119e7080052284e2798d04df44` |
| book.tsx | Document/book-fill.svg | `3e31e7d4a399be8e293653fdf3251db5b08f25375413da098cf73ae3ccd5fdec` |
| coffee.tsx | Food/cup-fill.svg | `ebfd4bf904d1fc1afc0e2b8d7ba8470699ed8c2850f5e322eaf2c4fee8f94f84` |
| rocket.tsx | Map/rocket-fill.svg | `9cc2ead7ee9c37c25b8e4fd84e3a086ce612bbc194cb5352943e518aca64493c` |
| shield.tsx | System/shield-fill.svg | `26bfc9c76b183baa51d989c8d81baee68db70c445f979389141e859c453301bb` |
| globe.tsx | Map/earth-fill.svg | `2fe93b1b31396834f00aad61413c49f165f605a3a548dd458ff3c1da3acb87bd` |
| wallet.tsx | Finance/wallet-fill.svg | `fbe3dc037bbd8169c512f11a49dfd443e80925754b6f1bdc50c1ccb6c230b030` |
| gift.tsx | Finance/gift-fill.svg | `9f9f6b205a933bfa7a224eee56813ddd97f8fe697efbe8867e727013e70107e2` |
| leaf.tsx | Others/leaf-fill.svg | `23c061abac7dcc0d5f37f93b06b2a6f8bcb9263641ae2a13b0bdd035a6db83cb` |
| bolt.tsx | Others/lightbulb-flash-fill.svg | `25819f1d9048220e5aced79c1be36fb64af44481f22498ce7d723f5b838a27b0` |

The folder icons `bell.tsx`, `flag.tsx`, `message.tsx`, `messages.tsx`, `tag.tsx` and
`users.tsx` are original artwork for Hotkey, not adapted from a third-party source.


The chart container and tooltip are adapted from the [Base Lyra registry
entry](https://ui.shadcn.com/r/styles/base-lyra/chart.json), SHA-256
`49da1c53db39db2851561855d129afd1bd4c1b9bc9a8fa402414aac5309d9336`.
The shadcn MIT notice applies. Charts use shared palette tokens directly.

Console service icons use Remix Icon v4.6.0 geometry from
`Business/mail-send-line.svg`, `Business/profile-line.svg`, and
`Device/mac-line.svg`. Updater reuses the existing refresh icon.
