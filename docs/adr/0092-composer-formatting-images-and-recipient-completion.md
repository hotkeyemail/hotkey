# Composer formatting, images and recipient completion

Date: 2026-11-26

Extends the [rich-text composer](0090-rich-text-email-composer.md) and replaces
its deferral of tables and inline images. Task lists and block drag handles stay
deferred; the maintainer declined checklists.

- **Formatting.** Add underline, dividers, code blocks, left, center and right
  alignment, tables, and text and background color from a fixed palette. The selection
  toolbar names each control and its shortcut in a tooltip. Table controls appear
  while the caret is in a table, where Tab and Shift+Tab move between cells.
- **Embedded images.** Paste, drop or pick PNG, JPEG, GIF or WebP files, up to 1 MiB
  each and 3 MiB per draft. The draft holds them as `data:` URLs, so saving, provider
  sync and Undo Send need no second store. The engine sends them as related MIME
  parts and restores them from drafts edited elsewhere.
- **Web images.** An HTTPS image is added only through Image from link. Neither the
  composer nor its HTML export requests it; the composer shows its address. Recipients
  load it from that server. Pasted web content and drafts edited elsewhere lose web
  images, so a quoted tracker is not carried along.
- **Outgoing markup.** The engine allows only the composer's elements, plain color
  values and alignment, and adds its own table, image and code styles when it writes
  the message.
- **Recipients.** To, Cc and Bcc complete from the newest 5,000 stored messages of the
  sending account. People written to rank above people who only wrote in. Spam, Trash,
  drafts and automated senders never written to are left out. Nothing new is stored
  and no contacts permission is requested.
