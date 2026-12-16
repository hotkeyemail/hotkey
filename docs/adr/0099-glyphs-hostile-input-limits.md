# Glyphs hostile input limits

Date: 2026-11-29

The [hostile input review](../services/glyphs.md#hostile-input-review) found inputs that could
exhaust the server's memory or CPU. These fixes change behavior:

- **Dashed strokes.** A BIMI logo with any dash pattern is refused, and the domain falls
  through to its site icon. Bounding dash cost per file would be harder to verify.
- **Concurrency.** Two decode, render or parse jobs run at once, and one registrable domain
  can hold 8 of the 32 lookups. A burst of many subdomains of one sender can get `503`.
- **Links.** Icon and base URLs over 2,048 bytes are ignored.
