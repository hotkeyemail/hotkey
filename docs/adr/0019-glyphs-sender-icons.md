# Glyphs sender icons

Date: 2026-11-29

Status: accepted

## Context

Sender icons help people recognize a sender in the reader. The Google favicon lookup was removed because it disclosed the domains a person received mail from to a third party. Fetching icons directly from sender sites would expose the reader's network address to those sites.

## Decision

- Run Glyphs as a separate open-source service operated by Hotkey at `glyphs.hotkey.email` on a VPS managed with Dokploy. Glyphs contacts sender sites on the desktop's behalf. The service receives the sender domain and client network address, records neither in logs, and keeps both out of metrics. Requests carry no account, mailbox or user identifier.
- Try BIMI for the exact sender domain and then the registrable domain. Fall back to the registrable domain's site icon. Both sources require an enforcing DMARC policy. BIMI also requires strict SVG validation, with certificate verification deferred. Exclude consumer mailbox and ISP domains so personal addresses do not inherit their provider's logo.
- Desktop Rust looks up the domain from the stored sender address. Sender logos are on by default, with disclosure during onboarding and an opt-out under Privacy. Glyphs normalizes images to PNG tiles for the desktop. The reader uses a monogram while loading and whenever logos are disabled, unavailable or unsuitable.
- Stable release requires the Glyphs stable release checklist, covering hostile input, performance, scanning, alerting and anonymous service metrics. Export is optional OTLP over HTTPS with a credential per service, and an export failure leaves icon serving available. The token-protected built-in dashboard suffices for this gate. Glyphs bounds outbound lookups, limits concurrent parsing and rendering, and falls back to a site icon when a BIMI image uses dashed strokes.

## Consequences

The icon reflects the sender domain's published policy. A forged message that a provider still delivers can display that domain's logo. The enforcing-DMARC rule also means some legitimate senders get a monogram.

Open: Personal-address images through Gravatar require a separate privacy decision and setting because the lookup would disclose a hash of the full address.

See the [Glyphs service design](../services/glyphs.md) and [dependency records](../dependency-records.md).
