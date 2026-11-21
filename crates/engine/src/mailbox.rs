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

/// The tabs of Gmail's inbox, which providers with categories expose as labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Personal,
    Social,
    Promotions,
    Updates,
    Forums,
}

impl Category {
    fn as_column(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Social => "social",
            Self::Promotions => "promotions",
            Self::Updates => "updates",
            Self::Forums => "forums",
        }
    }

    fn from_column(column: &str) -> Option<Self> {
        Some(match column {
            "personal" => Self::Personal,
            "social" => Self::Social,
            "promotions" => Self::Promotions,
            "updates" => Self::Updates,
            "forums" => Self::Forums,
            _ => return None,
        })
    }
}

/// The color of a star, for providers that let a message carry colored stars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StarColor {
    Yellow,
    Orange,
    Red,
    Purple,
    Blue,
    Green,
}

impl StarColor {
    fn as_column(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Orange => "orange",
            Self::Red => "red",
            Self::Purple => "purple",
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }

    fn from_column(column: &str) -> Option<Self> {
        Some(match column {
            "yellow" => Self::Yellow,
            "orange" => Self::Orange,
            "red" => Self::Red,
            "purple" => Self::Purple,
            "blue" => Self::Blue,
            "green" => Self::Green,
            _ => return None,
        })
    }
}

/// What a mailbox without a role is. Most are the person's own labels or folders;
/// a provider's own bookkeeping labels get a kind so the interface can present them
/// without knowing the provider's identifiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MailboxKind {
    /// The person's own label or folder.
    #[default]
    Label,
    /// An inbox tab. Its mail is the Inbox's mail with that category.
    Category(Category),
    /// A colored star. A message in one is starred in that color.
    Star(StarColor),
    /// The provider's guess at which mail matters.
    Important,
    /// Chat conversations the provider stores beside mail.
    Chat,
}

impl MailboxKind {
    // These strings are the stored format; `None` is a plain label.
    pub(crate) fn as_column(self) -> Option<String> {
        match self {
            Self::Label => None,
            Self::Category(category) => Some(format!("category:{}", category.as_column())),
            Self::Star(color) => Some(format!("star:{}", color.as_column())),
            Self::Important => Some("important".to_owned()),
            Self::Chat => Some("chat".to_owned()),
        }
    }

    /// A column this version does not know is read as a plain label, so a newer
    /// database never hides a mailbox.
    pub(crate) fn from_column(column: Option<&str>) -> Self {
        let Some(column) = column else {
            return Self::Label;
        };
        if let Some(category) = column.strip_prefix("category:") {
            return Category::from_column(category).map_or(Self::Label, Self::Category);
        }
        if let Some(color) = column.strip_prefix("star:") {
            return StarColor::from_column(color).map_or(Self::Label, Self::Star);
        }
        match column {
            "important" => Self::Important,
            "chat" => Self::Chat,
            _ => Self::Label,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    pub id: MailboxId,
    /// A label's full name. Providers that nest labels write the path in it,
    /// segments separated by `/`.
    pub name: String,
    pub role: Option<Role>,
    pub kind: MailboxKind,
    /// The provider's color for the label, as `#rrggbb`.
    pub color: Option<String>,
}

/// A mailbox to store. One with the same provider reference, or the same role, is
/// the same mailbox: storing it again updates its name and returns its ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewMailbox {
    pub name: String,
    pub role: Option<Role>,
    pub provider_ref: Option<String>,
    pub kind: MailboxKind,
    pub color: Option<String>,
}

/// Whether `color` is the `#rrggbb` form stored for a label color.
pub(crate) fn is_label_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}
