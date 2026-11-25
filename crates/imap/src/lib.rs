mod connect;
mod error;
mod folders;
mod mailbox_name;
mod snapshot;

pub use connect::{Connection, Credentials, Security, ServerSettings};
pub use error::ImapError;
pub use snapshot::MailboxSnapshot;
