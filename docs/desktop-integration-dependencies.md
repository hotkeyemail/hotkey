# Desktop notifications and launch-at-login proposal

Status: approved by the user and installed 2026-11-19. This is the native integration
scope from the next desktop feature request.

Resolved lockfile delta: 19 packages were added and none upgraded or removed
(auto-launch 0.6.0, cfg_aliases 0.2.2, dirs 6.0.0, mac-notification-sys 0.6.15,
nix 0.31.4, notify-rust 4.19.0, objc2-security 0.3.2, objc2-service-management
0.3.2, os_info 3.15.0, smappservice-rs 0.1.3, tauri-plugin 2.7.3, the two
plugins, tauri-winrt-notification 0.8.1, windows-registry 0.6.1, zbus 6.3.0 with
its macros and utils, zruntime 0.2.3). Every added license is MIT, Apache-2.0,
Zlib or a dual of these.

## Exact additions and ownership

Add only these direct Rust dependencies to `apps/desktop/src-tauri/Cargo.toml`:

| Dependency | Exact version | Source | License |
| --- | --- | --- | --- |
| tauri-plugin-notification | =2.8.1 | [crates.io metadata](https://crates.io/api/v1/crates/tauri-plugin-notification/2.8.1) | MIT OR Apache-2.0 |
| tauri-plugin-autostart | =2.7.0 | [crates.io metadata](https://crates.io/api/v1/crates/tauri-plugin-autostart/2.7.0) | MIT OR Apache-2.0 |

Both are maintained in the official open-source
[Tauri plugins workspace](https://github.com/tauri-apps/plugins-workspace).
Registry metadata checked on 2026-11-19 reports Rust 1.90 minimum for both,
notification released 2026-11-10 and autostart released 2026-10-01. These fit the
pinned Rust 1.100 and Tauri 2.12.6. Release dates are maintenance evidence, not
security audits. No npm plugin, hosted service, Hotkey account or engine dependency
is proposed. Rust owns OS permission/state and persistence; the UI uses generated,
typed IPC rather than granting email content access to plugin commands.

## Concrete behavior

- **Notifications:** opt-in native incoming-mail alerts while Hotkey is running,
  including in the background. Request OS permission only on explicit enable;
  show denied/unavailable states without claiming success. Default previews reveal
  no sender, subject or body. Exclude first-sync/history imports and own outgoing
  messages, and persist deduplication checkpoints across restart. Notification
  delivery is separate from Gmail relay hints and does not require a relay.
  Confirm macOS notification-click callback support before promising navigation
  into a conversation; the official plugin's documented action-event examples
  are platform-specific. Alerts while the app is quit are outside this scope.
- **Launch at login:** off by default. Use the plugin's macOS LaunchAgent mode,
  start the ordinary window at login and read the actual OS registration when
  displaying the setting. A failed enable/disable must not be acknowledged as
  successful. Reconcile moved/missing application paths and test an installed
  `.app`, not just `tauri dev`. No always-running background helper is proposed.

## Costs, risks and alternatives

The notification plugin declares `notify-rust ^4.18` for desktop platforms,
`serde_repr`, `time`, `rand`, `log`, `url`, Serde, Tauri and its build-time plugin
helper; Linux additionally uses `zbus ^5`. Autostart adds `auto-launch ^0.6` with
Serde, Tauri and its plugin build helper. Native notification and startup code
expand the OS/FFI and build-time supply chain. Exact transitive resolution,
licenses, advisories and lockfile delta must be reviewed after approval and before
adoption; metadata alone does not establish compatibility of every transitive.
Do not silently upgrade existing approved dependencies to satisfy resolution.

Costs are additional compiled code, OS permission prompts and a user login entry;
there is no metered runtime cost or required network service. Installation needs
registry access; ordinary operation is local apart from existing mail sync.
Tests must isolate login registration and restore only the entry they created.

Alternatives: write AppKit/UserNotifications and LaunchAgent wrappers locally,
which avoids these plugins but creates ongoing platform, callback, permission and
FFI maintenance; or retain polling without OS alerts and manual application launch.
Prefer the official plugins for this bounded integration. Use the existing
Gmail polling worker as the source of new-mail events; the relay remains optional.

## Verification before completion

Review the resolved graph and licenses; run root `bun run verify`, binding drift,
production frontend and native bundle builds. Fake OS adapters cover permission
rejection, failed registration, deduplication, initial backfill, restart and stale
notifications. Opt-in native checks cover permission grant/denial, notification
privacy, background delivery, actual login registration, moved app recovery and
click navigation if supported. Do not alter the maintainer's login registration
or send test notifications without an explicit test action.

Primary integration references: [notifications](https://v2.tauri.app/plugin/notification/)
and [autostart](https://v2.tauri.app/plugin/autostart/).
