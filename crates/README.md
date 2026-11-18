# Shared Rust libraries

`engine/` owns the initial provider-neutral local mailbox query behavior. It is
independent of Tauri and external dependencies. Create further crates only when
real responsibilities justify a separate boundary.

`window-chrome/` is a small platform adapter, not part of the engine: it is the
workspace's only unsafe code (three AppKit calls: hiding the macOS window buttons, resizing a window around its center in one step, and setting its opacity)
behind safe functions, and depends on Tauri.
