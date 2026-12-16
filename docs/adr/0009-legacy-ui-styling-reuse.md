# Legacy UI styling reuse

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

The user supplied the older Hotkey UI package as the styling/component reference.
Reuse its compatible components, filled icons and neutral OKLCH tokens while
retaining the approved Base UI stack, native modal behavior, square controls and
Rust-owned application behavior. Radix/cmdk/resizable dependencies are not adopted.
The user separately approved the source package's four regular CommitMono 1.143
weights; retain their OFL notice and bundle fonts locally. Source hashes, retained
MIT notice, adaptations and checks are documented in
[the port record](../development.md#ui-and-native-verification) and packages/ui/THIRD_PARTY.md.
