# Folder workflows in the command palette

Date: 2026-11-26

New folder, New subfolder, Rename folder, Delete folder, and Move to folder share
the command palette. Sidebar and context-menu triggers carry their account and
folder context. Commands use the active folder when applicable and prompt for a
target when needed. Creating a folder in All Accounts asks for an account when
more than one account can create it.

Folder names are entered in the palette input. Confirmation and retry are
selectable palette rows. Escape goes back one step, then closes the palette and
restores focus. Folder changes remain open while the provider responds. A failed submission preserves
the input. If creating a move destination succeeds and moving fails, retry
targets the created folder directly. Deletion still requires explicit
confirmation and explains what happens to mail and subfolders.
