# Native UI verification

[Retained baseline](route-boundaries/baseline.png) is a historical native capture
from the route-boundary work. It is not evidence for the current source revision.
Old screenshot collections and stale file-hash receipts have been removed.

Earlier native checks exercised inbox/reader navigation, account switching,
filtering, themes, command/composer dialogs, text selection, window chrome and
shortcut editing. See the [organization record](../archive/code-organization-plan.md)
for the later refactor checks and explicit limits.

Full VoiceOver, real IME, HTML isolation, matched performance/resource measurement,
clean-machine operation and remaining shortcut/focus branches still require
validation. Removing historical artifacts does not mark these gates passed.

The [route-boundary receipt](route-boundaries/visual-evidence.json) records the
source paths at capture time, before the library-folder move. Its paths/hashes
are retained as historical evidence rather than rewritten to imply a new visual
inspection. The folder-only move passed source checks and existing frontend tests.
