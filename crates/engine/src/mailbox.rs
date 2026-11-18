//! Mailboxes: Gmail labels and IMAP folders alike. A message belongs to a set of
//! them; a few carry a fixed role that the engine's rules rely on.
use std::fmt;

/// An application-owned mailbox identity, scoped to an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MailboxId(pub u32);

/// The fixed roles each provider adapter maps onto its own mailboxes. Custom
/// labels and folders have no role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Spam,
    /// Where archived mail goes on folder providers. Gmail has no archive
    /// mailbox: archiving there only removes the Inbox label.
    Archive,
    /// Every message (Gmail's "All Mail").
    All,
    /// Starred (Gmail's STARRED label, IMAP's \\Flagged flag). On providers with
    /// labels, starring adds the message to this mailbox.
    Starred,
}

impl Role {
    // These strings are the stored format; changing one needs a migration.
    pub(crate) fn as_column(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Sent => "sent",
            Self::Drafts => "drafts",
            Self::Trash => "trash",
            Self::Spam => "spam",
            Self::Archive => "archive",
            Self::All => "all",
            Self::Starred => "starred",
        }
    }

    pub(crate) fn from_column(column: &str) -> Option<Self> {
        Some(match column {
            "inbox" => Self::Inbox,
            "sent" => Self::Sent,
            "drafts" => Self::Drafts,
            "trash" => Self::Trash,
            "spam" => Self::Spam,
            "archive" => Self::Archive,
            "all" => Self::All,
            "starred" => Self::Starred,
            _ => return None,
        })
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_column())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    pub id: MailboxId,
    pub name: String,
    pub role: Option<Role>,
}

/// A mailbox to store. One with the same provider reference, or the same role, is
/// the same mailbox: storing it again updates its name and returns its ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMailbox {
    pub name: String,
    pub role: Option<Role>,
    pub provider_ref: Option<String>,
}
