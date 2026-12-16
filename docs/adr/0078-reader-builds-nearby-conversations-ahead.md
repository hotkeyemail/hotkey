# Reader builds nearby conversations ahead

Date: 2026-11-24

The user wants conversations near the selection to open already rendered, not only
ones already visited, because the mail is read from the local database and a half-second
build-up on first view is noticeable. This resolves the open product question in the
reader render note: the reader builds the two
conversations on each side of the selection out of sight, through the same frames and
the same remote-content settings as an opened message. With remote images or styles on,
that can fire tracking requests for mail the person has not opened, and a neighbour whose
body has not downloaded has it requested. Only the nearest neighbours are built, once the
selection has rested 110 ms, so a steady pace stays ahead of it and a held key, which repeats
faster, builds nothing; the set is bounded. Scripting stays disabled and the frame sandbox
and policies are unchanged. A privacy setting for building ahead remains open if this proves
unwelcome.
