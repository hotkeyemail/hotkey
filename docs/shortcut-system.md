# Shortcut system

Agreed through design review on 2026-11-17. The user approved implementation.

## Boundaries

The desktop command catalog defines stable IDs, titles, contexts, repeat policy,
input eligibility and unavailable reasons. Commands, presets, the resolver,
configuration storage and the editor are separate responsibilities under
`apps/desktop/src/lib/shortcuts`. This is a UI command catalog, not adoption
of the proposed Rust engine command registry or a plugin API. Real mail mutations
will still need typed engine behavior, persistence and capability checks.

All accounts on a device share one selected preset: Superhuman (default), Gmail,
or Outlook desktop for Mac. Presets change bindings, never provider semantics. Each
preset retains separate user overrides, including explicit empty bindings.
Multiple bindings, command reset and preset reset are supported. Public preset
sharing, scripting, physical-position bindings, per-account settings and sync
are deferred.

The command menu, help, editor and shortcut hints derive labels from the catalog
and effective bindings. Unavailable actions explain their reason and never fall
through to another action. Archive, trash, read state and undo are recorded by
Rust (see [decisions](adr/0018-shortcut-system-and-command-palette.md));
send, compose, reply and forward now use the engine's durable drafts and outgoing
queue (see the [decision record](adr/0004-sending-drafts-and-uncertain-send-recovery.md)),
and stars are engine organizing changes. "Check for new mail" (`syncNow`, default
`Mod+Shift+S`, global) wakes the viewed account's sync worker.

While an undo runs, organizing actions are unavailable on every surface, including
keys and the command menu. While a change is still being saved, only the row menu and
the selection panel wait for it; keys, the command menu and the reader stay available,
so quick repeated actions are not lost.

Navigation commands are part of the Rust-owned schema (`goStarred`, `goSent`,
`goDrafts`, `goTrash`, `switchAccount`, `showAllAccounts`, `showAccount1` to `showAccount9`)
and run in `components/shortcuts/hooks/use-mail-navigation.ts`. Each is only a router navigation: under one
account the go-to commands open that account's mailbox with the fixed role (Rust's mailbox
list decides whether the account has it, and a missing one is explained, not guessed), and
under All Accounts they open the merged role. Drafts are the exception: `goDrafts`
opens the last-viewed account’s drafts, because merged drafts are not implemented. `switchAccount` (`Mod+Shift+O`) opens the next
connected account's Inbox, or its drafts when Drafts is showing, and the sidebar then lists that
account. If that choice cannot be stored, the sidebar and the screen both return to the stored
account, or to All Accounts. `showAccount1` to
`showAccount9` (Option or Alt plus the digit) show the first to ninth account in the
person's order and `showAllAccounts` (Option or Alt plus 0) shows All Accounts. They match the
physical digit key, since Option plus a digit types a symbol on a Mac, never resolve in text
fields, and are the only Option or Alt bindings the policy allows. Superhuman and
Gmail bind `G` then `S` (starred), `T` (sent), `D` (drafts) and `#` (trash); Outlook
leaves them unbound like its other single-key navigation. `moveToFolder` (`V` in
Superhuman and Gmail, context inbox; it replaced `openLabels`) opens the Move to folder
picker for the open message. `remind` (`H` in Superhuman, from its keyboard reference v8; unbound
in Gmail and Outlook, context inbox) opens the palette on its Remind me page (presets and typed times) for the selected conversation.
`goReminders` (`G` then `H` in Superhuman, unbound elsewhere) opens the Remind Me list, which merges every account's reminders, soonest first.
The Drafts list shares its navigation and selection commands with the mail list, so
they behave the same in both. Enter opens the focused draft.

`settings` and every other way into Settings carry the whole address of the list on screen: its
mailbox, folder, category or merged role, the search text and the unread filter. `exitSettings`
returns to it, whatever account was viewed in Settings meanwhile. Settings opened from a screen that
is not a list, such as Drafts, returns to the Inbox of what the sidebar lists.

## Command runtime

The command runtime, `components/shortcuts/helpers/command-runtime.ts`, owns what each command is
called, its keys, whether the palette offers it and why it cannot run. It is React-free and reads the
current facts for every answer: the screen, where focus last was, whether a message is being written
in view, the accounts, the configuration, developer tools availability and what the current screen
registered. The palette, shortcut help and key hints show its description, and running a command asks
it again, so a command that stopped being available is refused with its current reason.

- Help lists the fixed catalog name and the command's own keys. The palette shows the name for the
  current state and can borrow the keys of a fallback command.
- Account commands are offered only for accounts that exist, developer tools only in a debug build,
  and a command only while no suggestion shown in the palette takes its place.
- The newest registration of a command wins, and removing an older one leaves it alone. A command
  no screen registered is unavailable in the current view.

It also performs commands. Keys, palette rows, suggestions and buttons that run a catalog command ask
it to run one, and it uses the effects the shortcut provider gives it: overlays, navigation, a new
message, notices, the update check and developer tools. Every catalog command is matched by name, so a
new one fails the type check until it is handled. The palette closes and the old notice goes away
before an outcome is reported, so closing never removes a new outcome.

The sidebar's Compose button starts a message directly, because it also works while a reply is open,
where the New message command is not available.

The runtime also decides what a key press means. `helpers/key-press.ts` turns the browser event into
facts: the stroke, the part of the screen, whether it would type, and whether a recorder, input
method, menu or focused control owns it. The runtime then leaves the key alone, waits for the rest of
a sequence or runs a command. The provider keeps browser events, subscriptions and saving.

Two known exceptions remain. With a message open beside Drafts, a palette search can find mail
commands that are then refused as not available in the current context. Help says Dismiss
notification is unavailable in the current view, although its key works.

## Resolution and protection

Contexts cover application navigation, inbox, focused list, reader, composer,
settings and modal. Inbox commands apply in its list and reader. Modal contexts
contain handling; application shortcuts do not pierce an open dialog. Text fields,
editable content and IME are protected. Only explicitly eligible modified
commands run in inputs. Native list navigation remains in the focused list.
Next/previous message commands (J/K in Superhuman and Gmail, Ctrl+]/Ctrl+[ in
Outlook) apply across the inbox workspace, including the reader, toolbar and
sidebar. They start from the displayed message, focus the destination row,
repeat while held and stop at the current filtered page boundaries without
wrapping or changing pages. Arrow keys for these commands remain list-only.
Navigation repeats; other actions execute once per press.

Printable shortcuts follow the active layout's produced character. Shifted
punctuation uses the resulting character. Option/Alt and AltGraph input are
protected; known native editing and OS shortcuts are rejected. OS delivery of
other combinations cannot be guaranteed. There is a separate switch disabling
unmodified character bindings and sequences.

Sequences allow up to four strokes, expire after one second, show possible
continuations, and cancel with Escape, focus changes, route changes, overlays,
account or configuration changes, window blur and composition. A mismatching
stroke is processed as a fresh shortcut. Complete bindings cannot also be
sequence prefixes in overlapping contexts. Conflicts require explicit removal
or reassignment; reuse in mutually exclusive contexts is permitted.

## Editing and durability

Settings → Shortcuts provides command/context search, a keyboard recorder,
multiple bindings, removals, reset and explicit Save/Discard. Captured keys never
execute commands. Settings changes are drafts until Save succeeds. Other
preferences remain session-only.

The version-1 configuration is validated on load. Unknown/invalid entries produce
visible explanations. Conflicting valid overrides are retained for repair and
ambiguous bindings are inactive. Original stored bytes remain untouched until
an explicit successful Save. New preset defaults apply only where no override
exists; removals remain removals.

Rust stores bounded UTF-8 configuration in `shortcuts.toml` in the configuration
directory (see [development](development.md#user-editable-config-files--2026-11-20));
it does not interpret keybindings. The file is TOML that a person may edit and keep in
a dotfiles repository, and Hotkey edits only the lines that change. Generated IPC and a
trusted main-window permission expose load/save. I/O runs on a background worker with
single-operation admission. Save writes a private temporary file, syncs it,
atomically replaces the destination (following a symlink to its target) and syncs the
Unix directory before acknowledgment. Errors are sanitized and surfaced; uncertain
commits never claim success. An invalid file runs on the default shortcuts and is not
overwritten. Hardware power-loss durability and Windows replacement behavior require
platform-specific validation.

## Preset references and deliberate differences

Verified against official product documentation during implementation:

- [Superhuman keyboard reference](https://download.superhuman.com/Superhuman%20Keyboard%20Shortcuts.pdf):
  C compose, G then I inbox, J/K navigation, R reply, Enter reply-all, F forward,
  S star, E archive and # trash, U mark read or unread, Z undo. Enter reply-all
  is reader-only and never overrides native button/link activation.
- [Gmail keyboard shortcuts](https://support.google.com/mail/answer/6594):
  C compose, G then I inbox, J/K navigation, R reply, A reply-all, F forward,
  S star, E archive and # trash, Shift+I mark read, Shift+U mark unread, Z undo.
- [Outlook for Mac desktop shortcuts](https://support.microsoft.com/en-us/accessibility/outlook/mac/keyboard-shortcuts-in-outlook-for-mac):
  Command+N compose, Command+R reply, Command+Shift+R reply-all,
  Command+J forward, Control+E archive, Delete/Backspace trash,
  Control+[ / Control+] previous/next message, Command+T mark read,
  Shift+Command+T mark unread, Command+Z undo. The user replaced the original
  web preset with the Mac desktop preset on 2026-11-17. Existing explicit
  per-command overrides remain intact.

Dismissing the newest notification is a Hotkey command with no upstream equivalent: D in the
Superhuman and Gmail presets, Command+D in Outlook. It does not resolve in editable fields,
dialogs or the composer, and a G then D sequence still goes to drafts. A key saved for another
command takes precedence: Dismiss then has no default key in that preset until one is assigned.

These are familiarity presets for supported workflows, not exact emulations.
Hotkey adds Command/Ctrl+K command menu, Command/Ctrl+comma settings, ? help,
focused arrows/Home/End, Escape to exit settings and Command/Ctrl+Enter for the
unavailable send command. Superhuman G then G selects and scrolls to the first
message in the current loaded/filtered list without changing account, mailbox,
filter or pagination. In current Superhuman, ? invokes AI; Hotkey intentionally
uses it for help. Gmail/Superhuman / focuses Hotkey's search box, which searches
the account's downloaded mail (the command was the page filter before search existed
and settings saved under `filter` still apply to it).

Outlook now follows the Mac desktop reference: Command+N compose, Command+R
reply, Shift+Command+R reply-all, Command+J forward, Control+E archive,
Delete/Backspace trash and Control+[ / Control+] message navigation. It retains
focused arrow navigation. Current-folder Option+Command+F search stays unbound
because Option input remains protected; inbox/star remain unbound. Exceptions to
reserved key validation are limited to compose Command+N, archive Control+E,
trash Backspace and settings Escape; input fields still retain native editing.
Existing user overrides/removals remain intact. No bindings imply unsupported
provider features are implemented.

## Verification

Core behavior is exercised with Bun's explicit test runner invocation (distinct
from the Cargo-backed package test script):

```sh
bun test ./apps/desktop/src/lib/shortcuts/core.test.ts
```

Desktop checks use `bun run --cwd apps/desktop check` and build uses
`bun run --cwd apps/desktop build`. Storage changes require the root workspace's
pinned Cargo formatting, Clippy and locked tests. Full VoiceOver, real IME,
non-US physical keyboards, hardware power-loss and future platforms remain
manual acceptance gates; deterministic checks are not substitutes for those.

### Implementation checks — 2026-11-17

Passed root `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings`, and
`cargo test --workspace --locked` (9 tests, including 5 storage tests).
Desktop `bun run --cwd apps/desktop check` passed generated binding drift,
Cargo check and strict TypeScript. Explicit Bun core tests passed 17 tests /
71 assertions. An initial Bun test invocation without the relative `./` prefix
failed with EMFILE while resolving the test path; the explicit relative path
passed. Release Tauri `.app` packaging passed with the existing dependencies.

Native production-app inspection verified shortcut settings navigation,
search-field typing without triggering commands, recording X as an additional
compose binding without executing it, explicit Save, updated sidebar hints,
execution of X after Save, persistence after a full quit/relaunch, and reset/save
back to the original C binding. The editor was visually inspected in the existing
light neutral theme at the app's current desktop size. No screenshot artifact was
saved. Final small repeat-timer and inactive-preset validation fixes were checked
by TypeScript/core tests and release compilation; those fixes were not separately
exercised through native automation.

Full VoiceOver, real IME, actual international keyboard layouts, all conflict
editor interactions, sequence timing under native input, dark/minimum-size visual
coverage and hardware power-loss behavior remain unverified. No claim of M0
acceptance completion follows from these checks.


### Shortcut settings refinements — 2026-11-17

The user requested a visible unsaved-changes popup, Superhuman G then G for the
current mail list, Escape to exit settings, red recording errors and Outlook
desktop bindings. A sticky unsaved-changes bar exposes Save/Discard immediately;
leaving through a route change (including Escape) or a different settings section
opens a Save and leave / Discard and leave / Keep editing dialog. Failed saves
keep the editor open. Browser unload protection is also enabled while dirty;
native process termination/OS shutdown is not claimed to be intercepted.

Escape cancels recording, open select menus and dialogs before it exits settings.
The exit-settings command is available in inputs but nowhere outside settings.
Superhuman G then G selects and scrolls to the first message of the current
filtered/paginated list; it never changes mailbox, account or pagination. The
[continuous message list](adr/0012-reader-html-rendering-and-remote-content.md) replaces
pages: G then G then goes to the newest row, takes pending new mail and keeps the
loaded rows.

Mac desktop Outlook shortcuts require narrow native-policy exceptions:
Command+N belongs only to compose, Control+E only to archive, Backspace only
to trash, Command+T only to mark read and Command+Z only to undo outside editable
fields. Inbox commands never resolve in fields, so native text undo is kept. Native text editing stays protected. Shortcut
recording validation, conflicts and storage errors use the destructive red theme
token, with explanatory text and alert semantics retained.

### Unsaved changes and desktop refinements — 2026-11-17

The user requested an explicit unsaved-changes popup, Superhuman G G, settings
Escape, red shortcut errors and desktop Outlook mappings. A sticky Save/Discard
bar appears for unapplied changes, and navigation away or changing settings
sections prompts with Keep editing, Discard and leave, or Save and leave. Failed
saves keep the editor and draft open. Browser unload protection is enabled while
dirty; native OS force-quit/crash recovery of unapplied configuration is not
claimed. Recording Escape cancels recording; dialog/dropdown Escape dismisses
that surface before settings can exit. The prompt is portaled to the document
body so the scrolling/animated settings content cannot clip it in WebKit.

Recorder validation/conflict messages and save/storage errors use the existing
red destructive theme token while retaining text explanations and alert roles.
No external dependencies or Rust implementation were changed.

Refinement verification: `bun test ./apps/desktop/src/lib/shortcuts/core.test.ts`
passed 20 tests / 93 assertions; `bun run --cwd apps/desktop check` passed
binding drift, Cargo check and TypeScript; `bun run --cwd apps/desktop build`
passed final macOS release packaging. Native production-app checks verified
sticky unsaved controls, route and section departure prompts, Keep editing,
Discard and leave, Save and leave, saved preference reload in the editor,
recording conflict feedback, Escape canceling recording before exiting settings,
and G G restoring the first selected message after J navigation. The temporary
single-character setting change was restored; existing custom bindings were
preserved. The visible confirmation uses explicit fixed placement with opaque
background and no backdrop filter on the dialog itself to avoid the observed
WebKit compositing failure. Its backdrop retains the shared dim treatment.
Recorder red styling is code-checked; a reliable native screenshot of that error
state was unavailable. Full VoiceOver, real IME and dark/minimum-size coverage
were not repeated. Rust formatting/Clippy/tests were not rerun because no Rust
source or dependency changed; Cargo checks and release compilation passed.

## Sidebar toggle — 2026-11-17

`toggleSidebar` is a global UI command, available from the command palette and
shortcut editor. All presets default to `Mod+s` (⌘S on Mac, Ctrl+S elsewhere).
It does not resolve while editing, in compose/modal contexts, or on key repeat;
native editor actions remain available. The binding-policy exception is specific
to this command. Shell registers the action and retains width when toggled.

The toggle uses Remix Icon v4.6.0 `side-bar-line`, matching the existing icon
collection; source URL/hash is recorded in [UI attribution](../packages/ui/THIRD_PARTY.md).
Sidebar remains mounted but inert while hidden. A 180ms slide/fade and width
transition animate both directions, with existing reduced-motion and disabled
animation overrides. Pointer resizing bypasses the width transition.

Verification: 21 shortcut tests passed, including all-preset toggle resolution,
settings context, editing/modal exclusion and key-repeat behavior. Desktop check
(binding drift, Cargo check, TypeScript), shared UI TypeScript, frontend build,
root formatting and targeted UI/icon Biome checks passed. Root lint remains
blocked by pre-existing missing-block-statement violations, including in the
shortcut core and app-state; no blanket suppression was added. Native animation
and shortcut interaction were not visually retested in this pass. No Rust source
changed, so Rust tests were not rerun.


### Traffic-light placement refinement

User changed the default to ⌘S / Ctrl+S. The toggle is now a single persistent
button beside native traffic lights at x=88px in both states. Removed the
collapsed full-width chrome and shell top padding; only the first content heading
reserves horizontal room for native controls. Sidebar slide/fade is retained.
Custom shortcut overrides remain authoritative.

Verified native macOS release app at 1200×720: ⌘S hides and reopens the sidebar,
toggle remains beside traffic lights, content expands without an extra top bar.
21 shortcut tests, desktop check (bindings/Cargo/TypeScript), frontend build and
release app packaging passed. Root fmt:check and lint were attempted and failed
on existing/concurrent formatting in shortcuts/provider.tsx and missing braces
in shortcut core/tests and developer-tools.tsx. Changed layout files are formatted.
No Rust behavior tests rerun; no Rust source changed. Dark/minimum-size and full
accessibility checks were not rerun.

## Typed desktop settings contract

The `shortcuts` module of the `hotkey-dotfiles` crate owns the versioned schema. Specta
generates command IDs, presets, configuration and error types under
`src/lib/tauri/generated`. Persistence accepts a structured configuration, validates
its version, known preset values and bounded binding syntax, and retains
atomic replacement and uncertain-commit handling. A command this version does not know
is skipped and reported, not an error. The version-one shape and explicit removals
(`[]`) carry over to the TOML file. Browser policy still protects
native inputs, validates context-specific reservations and detects conflicts.
The editor keeps an unsaved buffer; activation follows confirmed save success.
React integration/editor presentation lives in `src/components/shortcuts`; the
pure resolver and its tests live in `src/lib/shortcuts`. Settings section changes
use router search navigation and the same router blocker as route departures.

## Palette action discovery

`lib/shortcuts/core.ts` owns `actionCatalog`, assembled from the existing shortcut
command definitions and desktop-only actions with optional shortcut IDs. Add labels,
aliases and contexts there. Desktop execution and
availability belong to the [command runtime](#command-runtime). Mail behavior remains Rust-owned. Palette-only
actions do not enter the persisted Rust shortcut schema automatically.

`lib/shortcuts/palette` ranks the actions that the shared `applicable` policy offers
(the [2026-11-24 decision](adr/0020-on-device-ai-and-reminders.md)).
Every action has a weight in `weights.ts`; the record is exhaustive, so a new action must
choose one. With an empty query the palette lists the six heaviest actions that can run
now. Actions that cannot run and weight-0 actions, such as moving between messages, are
left out. A typed query matches the title, the account name and aliases by fuzzy match on
every word. An action's score is its match score, plus a bonus for an exact title, plus its
weight, so a heavier action can outrank a slightly closer match; an alias match scores a
little less than a title match. Actions that cannot run still appear when typed, below the
ones that can, with their reason, and are skipped by selection. The row limit applies only
to the empty query. Ranking never records usage.

A screen that registers an action may also register its title for the current state, as the
inbox does for "Mark as read" or "Mark as unread", "Star" or "Unstar" and "Report spam" or
"Not spam"; the palette shows that title while the catalog title stays searchable. An open
palette refreshes when a registered title or fallback key changes, and ignores a registration
that only replaces its callback. A row whose
own command has no binding in the preset borrows the key of its fallback command. Undo is
offered only while a change can be undone, and then leads the actions. "Mark as read" and "Mark as unread"
are left out of the palette because the one read row covers both. Archive is titled "Mark
done"; when an alias is what matched, it shows beside the title.

Suggestions are rows built from facts the engine found in the selected conversation (see
[message signals](engine/README.md#message-signals)). The Inbox offers them only when exactly one
conversation is chosen: the cursor's, or the only listed one of a persistent selection. While
several are selected, or none is left, there are no suggestions, model boosts or reading indicator,
and no facts are read. A screen registers them like
actions, and they rank with the actions: base weight 60 plus their confidence when the query
is empty, fuzzy title and keyword match plus confidence when typed. A detected verification
code therefore leads the empty palette as one line, a key icon and "Copy OTP code" with the digits, with the excerpt it
came from in a hover tooltip. A code
scores at least 125 and Undo 110, so with both present the code comes first and Undo is
the first action after it. Choosing one closes the palette, runs it and shows its result as a
notice. A suggestion never acts until chosen. "Unsubscribe" is a suggestion for a conversation whose newest message offers a method. Choosing it runs
that method at once with no confirmation: a one-click request to the sender, a removal email queued with
the usual undo window and its send toast, or the sender's page opened in the browser. The result shows
as a notice. Hotkey states what happened and no more: a sender that accepts the request is reported as accepting it, not as having removed the address,
and a refusal or failure says so.
"Join meeting" is one, with a camera icon and the provider
and host beside it; it opens the link in the browser through the same command as links in a message.
A detected date becomes "Remind me on <day>", at most two, soonest first, only while Remind me
is available for the conversation; choosing it sets the reminder for 09:00 that day with undo. A date
in the past, or one without a year that falls more than 180 days after the message, is not offered.
The attachments of the selected conversation's newest message are suggestions too: "Open <file>" for each
file and "Download <file>" while its bytes are not on the device, with its size and state as the excerpt.
Embedded images are left out and at most four files are listed. They have confidence 10, so they stay
below the actions until the person types.
Open and Download run the same commands as the reader's attachment list.
The registered suggestions live in a small
store that only the open palette subscribes to, so replacing them on every screen render
changes nothing unless a title, excerpt, confidence or keyword changed, and a screen that
unmounts empties the list.

Each conversation suggestion is identified by its account and conversation, so a row left from one
conversation never runs for another. A new list takes the old one's place without an empty list in between.

While the palette is open, its suggestions, model boosts and reading indicator stay with the conversation
chosen when it opened, even if new mail moves the selection or that conversation leaves the list. Its own rows
can still arrive or change as its facts load. If none or several were chosen when it opened, there are no
suggestions until it is closed and opened again. A row still acts on its own conversation, and a reminder is
refused once the selection has moved.

A conversation whose newest message carries a calendar invitation adds "Add to calendar" with the event's summary and
date. Choosing it opens the invitation's `.ics` attachment with the system's default calendar application, so the
application, not Hotkey, reads time zones and recurrence. An exact time shows in the viewer's zone; a written or
all-day time shows as written.

When the account's own address is among those invited and the organizer can be answered, the palette also offers
"Accept invitation", "Tentatively accept invitation" and "Decline invitation". Choosing one queues a calendar reply
to the organizer through the outbox, so the send toast offers the same undo as any message; an undo puts a plain note
to the organizer among the drafts.

"Search mail from <sender>" is a suggestion built from the selected message's sender rather
than from engine facts. It has confidence 0, so it sits among the actions instead of leading
them, and choosing it puts `from:<address>` in the search box of the current view.

The palette uses the underlying route and last focused list/reader, not its modal
keyboard context. Keyboard interception still isolates dialogs and composer input.
Discovery and execution both ask the [command runtime](#command-runtime). Settings-only
commands disappear outside Settings. Empty results show an explicit message. Opening
starts a fresh query.

## Composer formatting commands

The markdown composer ([decision](adr/0017-composer.md))
adds nine commands in the `compose` context: `toggleBold`, `toggleItalic`,
`insertLink`, `toggleInlineCode`, `toggleBulletedList`, `toggleNumberedList`,
`toggleQuote`, `indentListItem` and `outdentListItem`. They are catalog entries with
`allowInInput`, so the resolver runs them while the editor has focus, and the editor
registers their handlers through the provider like other commands. The Rust
`ShortcutCommandId` enum, the generated bindings and the catalog change together.
The pure editing logic and its tests live in `src/lib/markdown-editor`.

- Defaults in every preset: `Mod+B` bold, `Mod+I` italic, `Mod+E` inline code,
  `Mod+Shift+K` link, `Mod+]` indent and `Mod+[` outdent. Lists and quotes have no
  default; Shift+digit is encoded as the produced character, which depends on the
  keyboard layout. Users can bind them in settings.
- `Mod+K` stays the command palette's key and does nothing in the composer.
- `Mod+B` and `Mod+I` are exempt from the native-editing reservation for their own
  commands only.
- The commands set `hideFromPalette`, so they never appear in the palette. They are
  listed in help and the shortcut editor, and the composer shows the bound ones in a
  one-line hint.
- The editor's own keymap binds only text-editing keys (arrows, Enter, Backspace,
  history, select all). It leaves Tab and `Mod+Enter` unbound so focus navigation and
  send keep working.

## Selecting conversations

`toggleSelect` (`x`) starts or ends select mode; `extendNext` and `extendPrevious`
(`Shift+j`/`Shift+k`, `Shift+ArrowDown`/`Shift+ArrowUp`) enter it and extend the range in
one step; `selectAll` (`Mod+a`) selects every loaded conversation. They are shared by every
preset. All but `selectAll` apply in the list and the reader; `selectAll` applies only with focus
in the list, so `Mod+a` still selects the text of an open email. Shifted letters follow the produced-character
rule above, so the Shift bindings depend on the keyboard layout. `Mod+a` is an exception to
the reserved native-editing keys, safe because inbox commands never resolve in editable
fields. Escape leaves select mode through a handler on the list, not a command, because
Escape stays reserved. The commands extend the schema without a version change. See the
[decision](adr/0015-multi-select.md).
