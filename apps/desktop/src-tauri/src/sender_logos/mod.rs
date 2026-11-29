//! Sender logos for the reader's message header.
//!
//! The Glyphs service turns a sender's domain into a small PNG (see
//! `docs/services/glyphs.md`). Rust owns every rule about asking it, so the webview
//! cannot be made to look up a domain it was not shown:
//!
//! - the setting is checked here, on every request;
//! - the domain comes from the stored message, never from the caller;
//! - the service only returns a logo for a domain that publishes an enforcing DMARC
//!   policy, so Hotkey does not judge individual messages itself;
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
/// setting is off or no logo exists.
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
    let Some(domain) = domain::lookup_domain(&message.sender.address) else {
        return Ok(None);
    };
    Ok(logos.logo(&domain).await.map(|logo| logo.to_string()))
}
