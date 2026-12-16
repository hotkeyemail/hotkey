# Glyphs SVG site icons

Date: 2026-12-01

The user chose to use SVG site icons because the metrics showed many icons lost to the
bitmap size floor. This supersedes the 2026-11-20 rule that SVG site icons are not used.
The `below_floor` metric counts refused candidates, not domains, so it does not show how
many domains will gain a logo.

- **Handling.** A site SVG is validated and drawn on the server; only the PNG is cached,
  in the same in-memory caches. Unsafe or costly content refuses the whole file instead
  of being edited out. See the [rules](../services/glyphs.md#site-svg-icons).
- **Order.** Bitmaps of at least 128 px still come first, since sites ship them as
  finished tiles.
- **Rendering.** Site and BIMI logos are drawn at 256×256, so cropping margins no longer
  blurs them. The `/v1` output stays 128×128.
- **Dependencies.** None added.
