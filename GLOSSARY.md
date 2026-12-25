# Glossary

Terms used across Hotkey's code, docs and issues. Definitions point to the authoritative document.

## Mail model

- **Account**: one connected mailbox identity with its own database. Owns one provider adapter. See [account foundation](docs/account-foundation.md).
- **Internal ID**: the stable identifier the engine assigns to accounts, mailboxes, messages, threads, drafts and attachments. Email addresses are display data only.
- **Provider reference**: an opaque provider identifier or cursor, held only by the adapter and its mapping tables. The engine never parses it.
- **Mailbox**: a folder or label. A logical message belongs to a set of mailboxes.
- **Role**: a fixed mailbox meaning (Inbox, Sent, Drafts, Trash, Spam, Archive, All) that each adapter maps onto its own mailboxes.
- **Logical message**: the engine's single message, which may have several **remote locations** (a sync scope plus a provider reference).
- **Conversation**: the thread-level unit of the interface. Actions apply to the whole conversation by default.
- **Composer session**: owns the one open message, its pending edits and save state, and the reply context until the message is replaced, closed, discarded or sent.
- **Send handoff**: takes each queued message with its account, whichever screen queued it, and shows its delivery and Undo. A message taken back leaves it, closing only its own notification, and opens in the composer session.
- **Capability**: what an account or adapter can do (for example multi-membership or provider drafts). Unsupported operations are refused up front.

## Engine

- **Engine**: the framework-independent Rust core that owns mail state and rules. See [engine design](docs/engine/README.md).
- **Command**: a typed application operation that every shortcut, menu and control invokes. It is applied locally and queued durably for the provider.
- **Receipt**: the result of a command, including whether it is queued, synchronized or failed.
- **Adapter**: the provider-specific implementation of the `MailProvider` contract (Gmail, IMAP/SMTP). See [provider contract](docs/engine/provider-contract.md).
- **Scope and cursor**: a unit of synchronization and its opaque position marker.
- **Backfill**: loading older history after recent mail is usable.
- **Uncertain send**: a send whose outcome is unknown. It is reconciled, never blindly retried.
- **Relay**: the optional open-source service that forwards Gmail change notifications as hints. See [relay](docs/services/relay.md).

## Desktop

- **Desktop Rust**: the Tauri side that owns IPC, OS integration and the mapping from settings to the engine.
- **Dotfiles**: the user-editable config files and the `dotfiles` crate that owns their schemas and validation.
- **Shortcut system**: Rust-owned shortcut schema with browser key-event policy in `lib/shortcuts`. See [shortcut system](docs/shortcut-system.md).
- **Command runtime**: the React-free desktop module that says what each command in the desktop command catalog is called, which keys run it, whether the palette offers it and why it cannot run now, and runs it. It also decides whether a key press belongs to Hotkey. It is not the engine's **command** registry. See [shortcut system](docs/shortcut-system.md#command-runtime).
- **Command palette**: the contextual keyboard-driven launcher for commands and folders.
- **Overlay**: what is open above the mail shell: the command palette and its pages, the account icon picker, shortcut help or account connection. One is open at a time.
- **Folder workflow**: creating, renaming or deleting folders, or moving a conversation to one, from the command that starts it through its overlay pages to its result, including what can be retried.
- **Undo offer**: the latest change to mail or a reminder that a person can still undo, with its notification and time limit. A newer change replaces it, and dismissing the notification withdraws it. Undo of a sent message belongs to the **send handoff**.
- **Suggestion**: a command palette row built from the chosen conversation or open draft rather than from the command catalog. It acts only when a person chooses it.
- **Current view**: which list a person is viewing and the **account** it is anchored to. The address, the account the sidebar lists and the account viewed last decide it together, in `lib/current-view`.
- **List position**: where a person is in the Inbox list: which **conversations** are listed, which one is open, if any, and which ones an action would change. One module in the Inbox feature owns it.
- **Landing**: the **list position** choosing which conversation opens once an action or an Undo has finished. A choice the person made meanwhile stays.
- **Reader**: the isolated view that renders a message with scripting disabled and remote images blocked by default.

## Services

- **Glyphs**: the sender-icon server. See [Glyphs](docs/services/glyphs.md).
- **Updater**: the release catalog service behind in-app updates. See [updater](docs/services/updater.md).
- **Console**: the internal metrics and release console. See [console](docs/services/console.md).
- **Stable and nightly**: the two release channels sharing one version sequence. See [releasing](docs/releasing.md).
