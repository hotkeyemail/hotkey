# Architecture decision records

Accepted decisions, one file per decision, numbered in date order. A later record supersedes an earlier one where they differ; the newest record on a topic wins. Add new records as the next number. Terms are defined in the [glossary](../../GLOSSARY.md).

| # | Decision | Date |
| --- | --- | --- |
| 0001 | [Accepted product direction](0001-accepted-product-direction.md) | 2026-11-16 |
| 0002 | [Provisional technical choices](0002-provisional-technical-choices.md) | 2026-11-16 |
| 0003 | [Repository working rules](0003-repository-working-rules.md) | 2026-11-16 |
| 0004 | [Deferred decisions and their trigger](0004-deferred-decisions-and-their-trigger.md) | 2026-11-16 |
| 0005 | [Command-driven engine candidate](0005-command-driven-engine-candidate.md) | 2026-11-16 |
| 0006 | [Production Tauri adoption and initial engine scaffold](0006-production-tauri-adoption-and-initial-engine-scaffold.md) | 2026-11-16 |
| 0007 | [Desktop presentation refinement and preview scope](0007-desktop-presentation-refinement-and-preview-scope.md) | 2026-11-16 |
| 0008 | [Shared UI package extraction](0008-shared-ui-package-extraction.md) | 2026-11-16 |
| 0009 | [Legacy UI styling reuse](0009-legacy-ui-styling-reuse.md) | 2026-11-16 |
| 0010 | [Modular shortcut system](0010-modular-shortcut-system.md) | 2026-11-16 |
| 0011 | [Compact macOS window chrome](0011-compact-macos-window-chrome.md) | 2026-11-16 |
| 0012 | [Shortcut settings feedback and desktop Outlook preset](0012-shortcut-settings-feedback-and-desktop-outlook-preset.md) | 2026-11-16 |
| 0013 | [Shortcut settings refinement](0013-shortcut-settings-refinement.md) | 2026-11-16 |
| 0014 | [Route-owned desktop screens](0014-route-owned-desktop-screens.md) | 2026-11-16 |
| 0015 | [Account foundation design](0015-account-foundation-design.md) | 2026-11-17 |
| 0016 | [Account foundation implementation](0016-account-foundation-implementation.md) | 2026-11-17 |
| 0017 | [Authentication adapters](0017-authentication-adapters.md) | 2026-11-17 |
| 0018 | [Biome linting and formatting](0018-biome-linting-and-formatting.md) | 2026-11-17 |
| 0019 | [shadcn sidebar and command palette](0019-shadcn-sidebar-and-command-palette.md) | 2026-11-17 |
| 0020 | [Retired experiment cleanup](0020-retired-experiment-cleanup.md) | 2026-11-17 |
| 0021 | [Responsibility-based organization and Rust authority](0021-responsibility-based-organization-and-rust-authority.md) | 2026-11-17 |
| 0022 | [Organization plan implementation and Vite lifecycle](0022-organization-plan-implementation-and-vite-lifecycle.md) | 2026-11-17 |
| 0023 | [Workspace and attribution cleanup](0023-workspace-and-attribution-cleanup.md) | 2026-11-17 |
| 0024 | [Shared router recovery states](0024-shared-router-recovery-states.md) | 2026-11-17 |
| 0025 | [Library module folders](0025-library-module-folders.md) | 2026-11-17 |
| 0026 | [Contextual command palette](0026-contextual-command-palette.md) | 2026-11-17 |
| 0027 | [First-run onboarding mockup](0027-first-run-onboarding-mockup.md) | 2026-11-17 |
| 0028 | [First-launch window and handoff](0028-first-launch-window-and-handoff.md) | 2026-11-18 |
| 0029 | [TanStack Query for Rust snapshots](0029-tanstack-query-for-rust-snapshots.md) | 2026-11-18 |
| 0030 | [Durable message state ahead of the storage gate](0030-durable-message-state-ahead-of-the-storage-gate.md) | 2026-11-18 |
| 0031 | [Organizing commands in the desktop](0031-organizing-commands-in-the-desktop.md) | 2026-11-18 |
| 0032 | [Email engine design](0032-email-engine-design.md) | 2026-11-18 |
| 0033 | [Accounts drive the engine; providers first](0033-accounts-drive-the-engine-providers-first.md) | 2026-11-18 |
| 0034 | [Engine-owned account storage implemented](0034-engine-owned-account-storage-implemented.md) | 2026-11-18 |
| 0035 | [Markdown composer editor](0035-markdown-composer-editor.md) | 2026-11-18 |
| 0036 | [Mail model and keyset pages implemented](0036-mail-model-and-keyset-pages-implemented.md) | 2026-11-18 |
| 0037 | [Development credential store](0037-development-credential-store.md) | 2026-11-18 |
| 0038 | [Onboarding on restart](0038-onboarding-on-restart.md) | 2026-11-18 |
| 0039 | [Sender icons](0039-sender-icons.md) | 2026-11-18 |
| 0040 | [Storage gate passed; engine robustness](0040-storage-gate-passed-engine-robustness.md) | 2026-11-18 |
| 0041 | [Sending, real stars and mailbox navigation in the desktop](0041-sending-real-stars-and-mailbox-navigation-in-the-desktop.md) | 2026-11-19 |
| 0042 | [Sending, uncertain-send recovery and drafts in the engine](0042-sending-uncertain-send-recovery-and-drafts-in-the-engine.md) | 2026-11-19 |
| 0043 | [Durable drafts in the desktop](0043-durable-drafts-in-the-desktop.md) | 2026-11-19 |
| 0044 | [Structured senders, snippets and the reader](0044-structured-senders-snippets-and-the-reader.md) | 2026-11-19 |
| 0045 | [Rust-owned preferences and honest Settings](0045-rust-owned-preferences-and-honest-settings.md) | 2026-11-19 |
| 0046 | [Search in the desktop](0046-search-in-the-desktop.md) | 2026-11-19 |
| 0047 | [Sync visibility, stuck work and account removal in the desktop](0047-sync-visibility-stuck-work-and-account-removal-in-the-deskto.md) | 2026-11-19 |
| 0048 | [Conversations, unread counts and the unified Inbox](0048-conversations-unread-counts-and-the-unified-inbox.md) | 2026-11-19 |
| 0049 | [Spam and label management](0049-spam-and-label-management.md) | 2026-11-19 |
| 0050 | [Composer flush and sender, keyboard navigation, cleanup](0050-composer-flush-and-sender-keyboard-navigation-cleanup.md) | 2026-11-19 |
| 0051 | [Engine completion and sync speed](0051-engine-completion-and-sync-speed.md) | 2026-11-19 |
| 0052 | [Phase 1 live measurement and quota budget](0052-phase-1-live-measurement-and-quota-budget.md) | 2026-11-19 |
| 0053 | [Phase 2: request budget, lanes and scheduling](0053-phase-2-request-budget-lanes-and-scheduling.md) | 2026-11-19 |
| 0054 | [Core actions audit, live settings, label removal, search paging, last account](0054-core-actions-audit-live-settings-label-removal-search-paging.md) | 2026-11-19 |
| 0055 | [Storage completion and attachments (W4, W7 engine side)](0055-storage-completion-and-attachments-w4-w7-engine-side.md) | 2026-11-19 |
| 0056 | [W3: conflict rules, notification channels and suspension](0056-w3-conflict-rules-notification-channels-and-suspension.md) | 2026-11-19 |
| 0057 | [Derived mail HTML](0057-derived-mail-html.md) | 2026-11-19 |
| 0058 | [Search, header threading and recovery continuation](0058-search-header-threading-and-recovery-continuation.md) | 2026-11-19 |
| 0059 | [Next desktop features and remote-content defaults](0059-next-desktop-features-and-remote-content-defaults.md) | 2026-11-19 |
| 0060 | [Desktop reading, feedback and diagnostics implementation](0060-desktop-reading-feedback-and-diagnostics-implementation.md) | 2026-11-19 |
| 0061 | [Isolated threads and PR review](0061-isolated-threads-and-pr-review.md) | 2026-11-20 |
| 0062 | [Shared mail runtime and backend reliability](0062-shared-mail-runtime-and-backend-reliability.md) | 2026-11-20 |
| 0063 | [Sidebar layouts and account sync icons](0063-sidebar-layouts-and-account-sync-icons.md) | 2026-11-20 |
| 0064 | [Labels as folders and Gmail system labels](0064-labels-as-folders-and-gmail-system-labels.md) | 2026-11-20 |
| 0065 | [Glyphs: the sender icon server](0065-glyphs-the-sender-icon-server.md) | 2026-11-20 |
| 0066 | [User-editable config files](0066-user-editable-config-files.md) | 2026-11-20 |
| 0067 | [App update policy and updater service](0067-app-update-policy-and-updater-service.md) | 2026-11-21 |
| 0068 | [CodeRabbit review gate](0068-coderabbit-review-gate.md) | 2026-11-21 |
| 0069 | [Sender logos in the desktop client](0069-sender-logos-in-the-desktop-client.md) | 2026-11-21 |
| 0070 | [Official desktop updates](0070-official-desktop-updates.md) | 2026-11-22 |
| 0071 | [Notification content, clicks and permission](0071-notification-content-clicks-and-permission.md) | 2026-11-22 |
| 0072 | [Shared release version sequence](0072-shared-release-version-sequence.md) | 2026-11-22 |
| 0073 | [Continuous message list](0073-continuous-message-list.md) | 2026-11-22 |
| 0074 | [Account identity and the account-scoped sidebar](0074-account-identity-and-the-account-scoped-sidebar.md) | 2026-11-23 |
| 0075 | [Account interface refinements](0075-account-interface-refinements.md) | 2026-11-23 |
| 0076 | [Account presentation polish](0076-account-presentation-polish.md) | 2026-11-23 |
| 0077 | [Review recovery corrections](0077-review-recovery-corrections.md) | 2026-11-23 |
| 0078 | [Reader builds nearby conversations ahead](0078-reader-builds-nearby-conversations-ahead.md) | 2026-11-24 |
| 0079 | [Context-aware palette, reminders and on-device suggestions](0079-context-aware-palette-reminders-and-on-device-suggestions.md) | 2026-11-24 |
| 0080 | [Alert clicks open the narrowest view](0080-alert-clicks-open-the-narrowest-view.md) | 2026-11-24 |
| 0081 | [Opening a conversation waits for less](0081-opening-a-conversation-waits-for-less.md) | 2026-11-24 |
| 0082 | [Search across accounts](0082-search-across-accounts.md) | 2026-11-24 |
| 0083 | [Version bump per approved PR](0083-version-bump-per-approved-pr.md) | 2026-11-24 |
| 0084 | [Holding a list key rolls previews](0084-holding-a-list-key-rolls-previews.md) | 2026-11-24 |
| 0085 | [Clipboard guard for copied codes](0085-clipboard-guard-for-copied-codes.md) | 2026-11-24 |
| 0086 | [IMAP/SMTP ships in the first release](0086-imap-smtp-ships-in-the-first-release.md) | 2026-11-24 |
| 0087 | [One toast stack for transient feedback](0087-one-toast-stack-for-transient-feedback.md) | 2026-11-25 |
| 0088 | [Selecting several conversations](0088-selecting-several-conversations.md) | 2026-11-25 |
| 0089 | [Strict frontend folder structure](0089-strict-frontend-folder-structure.md) | 2026-11-25 |
| 0090 | [Rich-text email composer](0090-rich-text-email-composer.md) | 2026-11-25 |
| 0091 | [Reader header appears on scroll](0091-reader-header-appears-on-scroll.md) | 2026-11-26 |
| 0092 | [Composer formatting, images and recipient completion](0092-composer-formatting-images-and-recipient-completion.md) | 2026-11-26 |
| 0093 | [Composer inside the mail workspace](0093-composer-inside-the-mail-workspace.md) | 2026-11-26 |
| 0094 | [Feature and fix version bumps](0094-feature-and-fix-version-bumps.md) | 2026-11-26 |
| 0095 | [Folder workflows in the command palette](0095-folder-workflows-in-the-command-palette.md) | 2026-11-26 |
| 0096 | [Glyphs production hosting](0096-glyphs-production-hosting.md) | 2026-11-29 |
| 0097 | [Server-side apps live under infra](0097-server-side-apps-live-under-infra.md) | 2026-11-29 |
| 0098 | [Glyphs stable release requirements](0098-glyphs-stable-release-requirements.md) | 2026-11-29 |
| 0099 | [Glyphs hostile input limits](0099-glyphs-hostile-input-limits.md) | 2026-11-29 |
| 0100 | [Glyphs API and metrics contracts](0100-glyphs-api-and-metrics-contracts.md) | 2026-11-29 |
| 0101 | [Rust dependency scanning](0101-rust-dependency-scanning.md) | 2026-11-29 |
| 0102 | [Glyphs metrics export](0102-glyphs-metrics-export.md) | 2026-11-29 |
| 0103 | [Backend-neutral on-device AI](0103-backend-neutral-on-device-ai.md) | 2026-11-29 |
| 0104 | [Hotkey console](0104-hotkey-console.md) | 2026-11-30 |
| 0105 | [Console Glyphs history and ingest](0105-console-glyphs-history-and-ingest.md) | 2026-12-01 |
| 0106 | [Console container deployment](0106-console-container-deployment.md) | 2026-12-01 |
| 0107 | [Glyphs SVG site icons](0107-glyphs-svg-site-icons.md) | 2026-12-01 |
| 0108 | [Glyphs square tiles](0108-glyphs-square-tiles.md) | 2026-12-01 |
| 0109 | [Glyphs relay domains and tall marks](0109-glyphs-relay-domains-and-tall-marks.md) | 2026-12-01 |
| 0110 | [Glyphs public health endpoint](0110-glyphs-public-health-endpoint.md) | 2026-12-01 |
| 0111 | [Public status page](0111-public-status-page.md) | 2026-12-01 |
| 0112 | [Website animated background](0112-website-animated-background.md) | 2026-12-02 |
