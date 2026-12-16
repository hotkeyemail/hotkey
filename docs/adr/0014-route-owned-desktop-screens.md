# Route-owned desktop screens

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

Account discovery and inbox pages use TanStack Router loaders rather than React
fetch effects. Validated search parameters own account selection, starred view,
page offset and settings section; inbox loader dependencies include account and
offset. Reload invalidates router data. Inbox and settings screens live in their
route files. Shared shortcut machinery and focused supporting components remain
outside routes. Temporary command/composer dialogs remain local UI state; theme
DOM synchronization and keyboard subscriptions retain effects. No dependency or
production persistence scope changed.
