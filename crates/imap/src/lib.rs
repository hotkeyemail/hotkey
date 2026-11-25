mod connect;
mod error;
mod folders;
mod mailbox_name;

pub use connect::{Connection, Credentials, Security, ServerSettings};
pub use error::ImapError;
