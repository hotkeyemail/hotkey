# Sender icons

Date: 2026-11-18

> Superseded on 2026-11-19: the Google favicon lookup, its preloading, the Privacy
> toggle and the CSP allowance were removed. See "Structured senders, snippets and the
> reader".

The reader avatar shows a brand icon for the sender's domain, with initials as the
fallback and while loading. The user approved Google's favicon service
(`t1.gstatic.com/faviconV2`) as the source, plus preloading icons for the visible
page so the avatar is ready when a message opens. Fetching `favicon.ico` from each
sender's own server was rejected: it was slow, often missing, and let every sender
see the user's IP address when they read a message.

- Icons are application chrome, not email content, so the blocked-remote-images rule
  for message bodies is unchanged. The webview CSP allows `img-src` for
  `https://t1.gstatic.com` only.
- Privacy cost: Google learns which sender domains the user receives mail from.
  The Privacy settings toggle (on by default) says so and turns the lookups off.
  Requests send no referrer.
- Subdomains are tried first, then their parent domain, because the service has no
  icon for most subdomains.
- Preloading is bounded (4 concurrent loads), deduplicated and cancelled when the
  page changes. Results live in memory for the session only.
- Open: this should move behind a Hotkey relay endpoint (see M3) so a third party
  does not see per-user sender domains. BIMI remains a later, provider-trusted
  source that would take priority. Taken up on 2026-11-20 by
  [Glyphs](0065-glyphs-the-sender-icon-server.md).
