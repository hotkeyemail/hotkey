//! Sender logos for the reader's message header.
//!
//! The Glyphs service turns a sender's domain into a small PNG (see
//! `docs/glyphs-design.md`). Rust owns every rule about asking it, so the webview
//! cannot be made to look up a domain it was not shown:
//!
//! - the setting is checked here, on every request;
//! - the domain comes from the stored message, never from the caller;
//! - only a message whose provider reported a passing DMARC check for the sender's
//!   own domain is looked up, so a forged `From:` cannot borrow a brand, and its
//!   domain is not sent anywhere;
//! - a failure is a missing logo, never an error the interface has to explain.
use std::sync::Arc;

use hotkey_dotfiles::preferences::PreferencesStore;
use hotkey_engine::{AccountId, MessageId};
use hotkey_mail::MailRuntime;
use serde::Deserialize;
use specta::Type;

use crate::commands::CommandError;

mod domain;
mod service;
mod source;

pub use service::{Policy, SenderLogos};
pub use source::GlyphsSource;

/// Which message's sender to show a logo for.
#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SenderLogoRequest {
    account_id: u32,
    message_id: u32,
}

/// The logo of a message's sender as a `data:image/png` URL, or `None` when the
/// setting is off, the message is not authenticated, or no logo exists.
#[tauri::command]
#[specta::specta]
pub async fn sender_logo(
    request: SenderLogoRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    logos: tauri::State<'_, Arc<SenderLogos>>,
) -> Result<Option<String>, CommandError> {
    let enabled = preferences.current().sender_logos;
    if !enabled {
        return Ok(None);
    }
    let message = mail
        .engine()
        .message(AccountId(request.account_id), MessageId(request.message_id))
        .await?;
    let Some(domain) = domain_to_look_up(&message) else {
        return Ok(None);
    };
    Ok(logos.logo(&domain).await.map(|logo| logo.to_string()))
}

/// The domain to ask the service about: the sender's, and only when the provider
/// vouched for it. `None` means no request at all.
fn domain_to_look_up(message: &hotkey_engine::Message) -> Option<String> {
    if !message.sender_authenticated {
        return None;
    }
    domain::lookup_domain(&message.sender.address)
}

#[cfg(test)]
mod tests {
    use hotkey_engine::{Folder, Message, MessageState, ThreadId};

    use super::*;

    fn message(address: &str, sender_authenticated: bool) -> Message {
        Message {
            id: MessageId(1),
            thread_id: ThreadId(1),
            received_at: 0,
            sender: hotkey_engine::mime::Address {
                name: Some("Brand".into()),
                address: address.into(),
            },
            subject: "Hello".into(),
            body: String::new(),
            body_complete: true,
            to: Vec::new(),
            cc: Vec::new(),
            sender_authenticated,
            mailboxes: Vec::new(),
            state: MessageState {
                folder: Folder::Inbox,
                unread: false,
                starred: false,
            },
        }
    }

    #[test]
    fn only_an_authenticated_sender_is_looked_up() {
        assert_eq!(
            domain_to_look_up(&message("news@brand.example", true)).as_deref(),
            Some("brand.example")
        );
        assert_eq!(
            domain_to_look_up(&message("news@brand.example", false)),
            None
        );
    }

    #[test]
    fn an_authenticated_sender_without_a_usable_domain_is_not_looked_up() {
        assert_eq!(domain_to_look_up(&message("", true)), None);
        assert_eq!(domain_to_look_up(&message("news@localhost", true)), None);
    }
}
