# Compact macOS window chrome

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

The user approved hiding the visible native title strip and replacing sidebar
branding with real macOS traffic lights. Use Tauri Overlay/hiddenTitle while
retaining native decorations and an underlying Hotkey window title. Reserve a
40px sidebar header, move search/navigation upward, and use explicitly scoped
Tauri drag regions. Window behavior stays in desktop, not @hotkey/ui. Only drag
and the built-in double-click zoom capability are added to trusted-main. See
[implementation and native checks](../development.md#ui-and-native-verification). No dependency was added.
