# Development credential store

Date: 2026-11-18

The user asked to stop the Keychain password prompts during development. Debug
builds are unsigned, so each rebuild looks like a new application to the macOS
Keychain. Debug builds on Unix now store credentials in owner-only files under
`development-credentials/` in the app data directory (atomic, durable writes);
`HOTKEY_DEV_KEYCHAIN=1` opts back into the Keychain. The files are not encrypted,
so they suit development accounts only. Release builds always use the OS
credential store, as the security defaults require.
