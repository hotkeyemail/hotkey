# Authentication adapters

Date: 2026-11-17

The user approved the [authentication dependency set](../account-foundation.md#authentication)
as proposed and chose identity-only scopes (`openid email`) for the first milestone.

- The OS credential store (macOS Keychain through `keyring`) and the Google OAuth
  adapter are implemented behind the lifecycle's two seams. The placeholder
  credential store was removed; the placeholder provider remains for builds without
  an OAuth client in the environment.
- The adapter uses the system browser, a loopback listener on `127.0.0.1`, PKCE
  (S256), `state` and a nonce. The listener is bound, size- and time-limited,
  checks `Host` and `state`, and closes when the attempt ends.
- Identity is the ID token's `iss`/`sub`, validated for issuer, audience, expiry
  and nonce but **not** signature, because it comes directly from Google's token
  endpoint over validated TLS (OpenID Connect Core 3.1.3.7). The token is never
  accepted from any other source.
- The refresh token is the stored credential and lives only in the OS store. Real
  endpoints are HTTPS-only. Gmail scopes arrive with synchronization via
  incremental authorization, so the first live consent shows identity only.
- Google's 7-day refresh-token expiry for apps in "Testing" applies to apps that
  request more than basic identity scopes; whether it applies here has not been
  observed. Verify during the live check.
- The live Google flow passed on a development client per the user's report on
  2026-11-18. An OAuth client for distribution and non-macOS builds are unverified.

Agreed during project planning on 2026-11-16.
