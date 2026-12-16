# Reader HTML rendering and remote content

Date: 2026-11-24

Status: accepted

## Context

HTML email needs its original layout to be readable. Message markup is untrusted, and loading its resources can reveal network metadata to a sender or a third party. The reader also needs to keep keyboard navigation and scrolling responsive while it prepares message bodies.

## Decision

- The engine derives HTML from stored raw MIME on demand, sanitizes it with ammonia, and keeps the original MIME as the source. It preserves embedded CSS and eligible HTTPS image and stylesheet references. Supported inline raster attachments can be embedded as images. Plain text is the fallback when usable HTML is unavailable. See the [dependency approvals](../dependency-records.md#html-sanitization).
- The desktop renders the HTML in an opaque-origin sandboxed frame with its own Content Security Policy. The app and frame policies allow one fixed desktop script by its SHA-256 hash. Email scripting is disabled, and the frame has no access to app commands. The trusted script reports layout, link clicks, and keyboard events to the app, which accepts reports from the corresponding frame window. Sanitized mail HTML belongs only inside this frame.
- Remote HTTPS images and styles load by default, replacing the original deny-network default. Privacy & Security has separate persisted controls. Turning images off also blocks image requests from CSS. Turning styles off blocks external stylesheets, imports, and remote fonts while preserving embedded CSS.
- The app handles links. It opens validated HTTP and HTTPS addresses in the system browser and opens `mailto:` links in the composer for the viewed account. The frame itself cannot navigate.
- Conversation lists are continuous timelines over the engine's keyset pages. Rows already loaded stay available while older mail loads or a page is retried, and incoming mail preserves scroll and selection. Search keeps an explicit Show more for its ranked results. The reader prepares a bounded set of nearby conversations in the same isolated frames.

## Consequences

Preparing nearby conversations can request missing bodies and trigger remote tracking before a message is opened. Privacy settings explain the tracking exposure, and the same resource controls apply to both opened and prepared conversations.

Open: Whether to add a separate privacy control for preparing nearby conversations.
