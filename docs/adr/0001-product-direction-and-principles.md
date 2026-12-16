# Product direction and principles

Date: 2026-11-16

Status: accepted

## Context

Hotkey is a desktop email client for technical people and developers who want to move through mail quickly with the keyboard. The product needs a design that keeps mail usable offline and can support multiple providers and future desktop platforms. A solo-maintained community project also needs scope that can be delivered in milestones.

## Decision

- Build for local ownership. Hotkey works offline first and connects directly to email providers without requiring a Hotkey account. Fetch recent mail first, show synchronization progress immediately, and backfill older mail in the background. Keep interface responsiveness ahead of backfill throughput.
- Persist drafts and pending actions, surface failures explicitly, and reconcile uncertain sends before retrying. Keep the Rust engine independent of the desktop UI and of provider implementations. See the [engine design](../engine/README.md).
- Start with macOS and preserve the option to support other desktop platforms. Start provider support with Gmail, follow with generic IMAP/SMTP, and then add Outlook. Treat JMAP as a future extension.
- Keep AI suggestions optional and local, with explicit acceptance and no AI dependency for core mail workflows. Start extensibility with a small, permission-based API before considering a marketplace.
- Build an open-source application with open-source dependencies and no mandatory proprietary infrastructure. Email providers and platform components are accepted exceptions. Deliver through milestones paced by maintainer capacity and evidence.

## Consequences

Local ownership makes durable recovery and a responsive interface part of the product contract. The first platform and provider sequence narrow the initial delivery scope while the engine boundary keeps future adapters and clients possible. The separate [updater service design](../services/updater.md) covers signing and distribution policy.

Open: Choose the exact application license after dependency review and before public distribution. The standing preference is copyleft.
