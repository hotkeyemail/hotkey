# Outlook adapter plan

Status: **planned 2026-11-24.** Only step 1's sign-in provider is implemented. The decision and its rationale are in
the [decision record](decisions.md#outlook-adapter-plan--2026-11-24). The behavioral authority
stays [the provider contract](provider-adapter-contract.md). Outlook is built after the
[IMAP/SMTP adapter](decisions.md#imapsmtp-ships-in-the-first-release--2026-11-24) has
validated the contract's folder-provider rules.

## Shape

```text
crates/outlook   hotkey-outlook   implements MailProvider over Microsoft Graph; consumes access tokens only
desktop Rust                      Microsoft sign-in, token client, OS credential store, settings mapping
```

The engine keeps no Graph identifiers. A location is the immutable message ID plus its folder,
opaque outside the adapter. The crate adds no dependencies: it uses the same approved
`ureq`, `serde`, `serde_json`, `base64` and `tokio` versions as `hotkey-gmail`. Anything new
goes through [dependency approval](dependency-approvals.md).

## Rules

- **Accounts.** Personal (Outlook.com, Hotmail, Live) and Microsoft 365 work or school accounts
  share one multi-tenant Entra app and the `/me` Graph surface. Personal accounts ship first.
  Work accounts are documented as supported only after publisher verification; until then a
  tenant that blocks consent produces a typed "needs admin approval" account state.
- **Transport.** Microsoft Graph REST only. IMAP is not used for Outlook.
- **Authentication.** Public client, authorization code with PKCE and a loopback redirect, the
  same lifecycle as Google. Scopes: `offline_access`, `User.Read`, `Mail.ReadWrite`,
  `Mail.Send`. The refresh token lives in the OS credential store; access tokens stay in
  memory. The client ID is committed; self-builders register their own.
- **Scopes.** One sync scope per folder, each with an opaque delta-token cursor. Lost delta
  history is `CursorExpired` and resyncs that folder only.
- **Identity.** Always request immutable IDs so a move updates the location instead of looking
  like a delete plus an import.
- **Threading.** Graph `conversationId` is the provider thread.
- **Mailboxes.** Folders only, one folder per message. Fixed roles use Graph's well-known
  folders (`inbox`, `sentitems`, `drafts`, `deleteditems`, `junkemail`, `archive`). A missing
  Archive follows the contract's confirm-once rule. Categories, focused/other inbox and rules
  are deferred.
- **Content.** Raw MIME (`/$value`) feeds the engine's existing MIME, sanitization and
  attachment path; JSON carries only flags, folder and thread state.
- **Initial sync.** The engine's newest-first, resumable backfill per folder, capturing the
  delta token before listing.
- **Sending and drafts.** Drafts and sends are MIME so the engine's generated `Message-ID`
  survives, and an ambiguous send is resolved by searching Sent for it, never by retrying.
  Oversized sends are refused with a typed error; upload sessions follow only if the spike
  shows they can preserve the `Message-ID`.
- **Throttling.** HTTP 429 and `Retry-After` map onto the engine's budget and backoff, with a
  small fixed concurrency cap per account. `$batch` is deferred.
- **Notifications.** v1 polls with delta queries plus the safety poll. See the relay seam below.

## Relay seam

The adapter declares its notification channel through the existing channel contract: polling
now, a relay-hint channel later. A future Outlook relay would reuse the Gmail relay shape:
Graph change-notification subscriptions need a public HTTPS endpoint and renewal (mail
subscriptions are short-lived), the relay only forwards hints, and it never holds Microsoft
tokens. No relay code, crate or hosted service is added by the Outlook adapter.

## Spike (step 0)

Gates every later step. Verified with a throwaway personal account, recorded as evidence:

- Whether a MIME-created draft or send preserves the supplied `Message-ID`, and the MIME size
  cap for create and send.
- Whether a delta token can be obtained without walking a large folder.
- Immutable IDs across moves between folders.
- `Retry-After` and per-mailbox concurrency behavior under load.
- Whether Archive exists on a fresh personal and work mailbox.

## Research before public work accounts

Publisher verification requirements (Microsoft Partner Network account, verified domain),
admin-consent behavior, and conditional-access failures, recorded like the Gmail
restricted-scope research.

## Build order

0. Spike and research above.
1. Microsoft sign-in in `hotkey-mail`, generalizing the OAuth pieces into `accounts/oauth`.
   **Implemented** as `MicrosoftProvider` against a fake token endpoint; unverified against
   Microsoft (the `localhost` redirect host and granted-scope format wait for the spike).
   It is not offered in onboarding until the read path lands.
2. Read path: folders, delta, raw fetch.
3. Organizing actions: move, trash, archive, flags.
4. Drafts and sending with uncertain-send recovery.
5. Folder management.
6. Polling channel and failure mapping, including throttling and consent states.
7. Opt-in live tests and evidence.

Ordinary tests use a Graph-like fake provider with fault injection and need no account. Live
checks are opt-in against a personal Outlook.com account; work-tenant checks are manual and
recorded as evidence. Each step is its own small PR.
