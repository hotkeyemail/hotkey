# Changelog

## Unreleased

Changes after the baseline belong here. Declare breaking changes explicitly with
`bun run release:bump -- --breaking`; Conventional Commit subjects alone are not
authoritative.

- Accounts have a name, color and icon, and an order the person sets. The sidebar lists
  All Accounts or one account, with the basic folders and the folders the person made.
  The sidebar layout setting, folded account sections and the Labels page are removed.
- Folders are one concept on every provider, managed from the sidebar. Move to folder
  (`V`) replaces the label picker (`L`). Option or Alt plus a digit shows an account.

## 0.1.0 — baseline (not published)

- Establish the initial official Hotkey version and shared nightly/stable sequence.
- Existing development functionality remains subject to the acceptance gates in
  `docs/roadmap.md`; this entry does not claim production readiness.
