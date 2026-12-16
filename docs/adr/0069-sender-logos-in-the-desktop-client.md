# Sender logos in the desktop client

Date: 2026-11-21

The Glyphs server is deployed as a prototype at `https://glyphs.fly.dev`, so the desktop
client that the [Glyphs decision](0065-glyphs-the-sender-icon-server.md) left open is
built. The user chose the Privacy placement below and approved the `ureq` scope in the
desktop crate on 2026-11-21.

- **Where it fetches from.** Desktop Rust, not the webview. The service answers `403` to
  anything but a `Hotkey Email/<version>` User-Agent, which a webview `<img>` cannot send.
  The webview receives a `data:image/png` URL, which its existing content security policy
  allows for images, so the policy did not change. The IPC command `sender_logo` takes an
  account and a message, never a domain: Rust reads the stored message, so the interface
  cannot be made to look up a domain it was not shown.
- **No per-message authentication gate.** **This supersedes the Glyphs decision's rule
  that the client shows an icon only for a message that passed authentication.** The user
  first chose to parse the receiving server's `Authentication-Results` and built it, then
  reversed that on 2026-11-22 once it was clear the server already requires the domain to
  publish an enforcing DMARC policy (`quarantine` or `reject`) before it returns a logo. The
  gate was removed (the parser, migration 0021 and the provider hook) because it duplicated
  that check, hid logos on all mail stored before it existed and on every message whose body
  had not downloaded, and needed a backfill. **Accepted residual risk:** the server judges
  the domain's policy, not each message, so a forged message that a provider delivers anyway
  (for example into Spam, or from a domain whose policy a provider does not enforce) shows
  that brand's logo. Hotkey does not suppress logos in Spam; add that if it matters.
- **The server's DMARC rule covers site icons too (2026-11-22).** A review found the
  enforcing-DMARC requirement applied only to BIMI logos; the site-icon fallback returned a
  logo for any domain, so the reasoning for dropping the gate was not true as built. The user
  chose to require an enforcing policy for site icons as well. A domain without one now gets no
  logo, which costs some smaller senders their logo. The desktop's Settings text and the
  module documentation were true only after this change.
- **More domains are sent.** With no gate, the domain of every sender whose message is shown
  in the reader is asked about, including spam, subject to the setting. Each distinct domain
  is asked once and remembered.
- **The setting.** `senderLogos` in `config.toml`, on by default (the opt-out posture the
  Glyphs decision chose), with a Settings > Privacy row that explains what is sent and a
  matching switch on the onboarding Appearance step as the disclosure. Rust checks it on
  every request, so a stale interface cannot send one.
- **Cache and limits.** In memory only: logos 24 hours, "no logo" 6 hours, a failure 5
  minutes, 512 domains, four lookups at once, and one lookup per domain however many
  messages ask. The server's own cache absorbs repeats after a restart. Fetches run on the
  blocking pool with a 3 second connect and 8 second total timeout, no redirects, no
  proxy, a 256 KiB cap and a PNG signature check. A failure is a missing logo and never an
  interface error.
- **Which server.** `HOTKEY_GLYPHS_URL` replaces the default; only `https`, or `http` to
  this machine for a local `cargo run -p hotkey-glyphs`, is accepted. The host is read from
  the parsed address and userinfo is refused.
- **Logo shape is the server's job.** Logos differ in shape (a dark rounded square, a narrow
  mark in transparent margins), so one tile style cannot suit all. The desktop first measured
  and fitted each logo on a canvas, then the user moved that to the server on 2026-11-22: it
  is done once per domain and cached, every client gets the same result, and the desktop only
  shows an image. The desktop's fitting was removed. The new output needs the server
  redeployed; until then the desktop shows the old transparent-padded PNGs.
- **Not done.** Internationalized sender domains are not looked up (the service takes
  punycode and the desktop has no IDNA conversion). The production host and domain remain
  undecided. The reader was run natively against a copy of a real Gmail profile on
  2026-11-21 and showed the logo in the header; no dark-mode, VoiceOver or Settings check
  was made.
