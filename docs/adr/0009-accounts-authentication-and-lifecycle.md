# Accounts, authentication, and lifecycle

Date: 2026-11-23

Status: accepted

## Context

Hotkey needed to connect, restart, and recover a Gmail account while modeling multiple accounts from the start. Account metadata, credentials, and cached mail have different lifetimes. People need to be able to disconnect an account without losing local work and to understand what removal would discard.

## Decision

- The account lifecycle owns account existence and authentication. The shared application database is the authority for which accounts exist, and the engine owns each account's mail and synchronization. Startup opens mail for every retained account, including disconnected accounts. A failed store open leaves the account listed with its mail unavailable. Connection, authentication, and synchronization are separate status dimensions.
- Identify a Google account by the issuer and subject of its ID token. Sign-in uses the system browser, a bounded loopback callback, PKCE, state, and a nonce. Canceled attempts cannot complete a later sign-in. Request full Gmail access at sign-in with `openid email https://mail.google.com/`. Decline setup and revoke the token if Gmail access is withheld. Accounts set up with identity-only consent must reconnect.
- Release builds keep refresh tokens in the OS credential store. Access tokens stay in memory and reach the provider adapter through the engine's token interface. Unsigned Unix debug builds use durable, owner-only credential files to avoid repeated Keychain prompts. On macOS, `HOTKEY_DEV_KEYCHAIN=1` selects Keychain. The files are unencrypted and intended for development accounts.
- Disconnect stops synchronization and preserves local mail. Credential rejection requires reconnecting. Recovery distinguishes an unreadable credential store from rejected credentials and preserves state when the store is unreadable. Disconnect records revocation owed before deleting credentials.
- Removal requires local credential deletion. The lifecycle serializes local account and credential deletion before waiting for remote revocation, which can clear only its own account generation. The removal dialog lists unresolved sends and blocks deletion while delivery is in flight or uncertain. The user can record confirmed delivery or keep an uncertain message as a draft. The account record determines whether remaining mail belongs to a retained account. A startup sweep removes mail left without a record after an interruption.
- Store the editable name, color, icon, and user-defined account order with the account metadata. Defaults are assigned at creation and new accounts go last. Names are unique ignoring ASCII case. Rust defines the available colors and icons. Reconnecting preserves the account's identity.

## Consequences

Account presentation follows the lifetime of the account record, so it belongs in the application database. Running the app for development uses real provider accounts, without demo accounts. Ordinary tests use fake providers. Lifecycle and authentication details are in the [account foundation](../account-foundation.md).

Open: Official distribution still requires Google's restricted-scope verification and security assessment. A narrower scope such as `gmail.modify` remains an option to revisit.
