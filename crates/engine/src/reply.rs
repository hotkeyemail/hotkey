//! Starting a reply, reply-all or forward from a stored message.
//!
//! Recipients come from the headers read when the message's body was downloaded
//! (`Reply-To`, else `From`; then `To` and `Cc` for reply-all). The account's own
//! address is never added as a recipient, and replying to one's own message
//! answers the people it was sent to, as people expect.
use crate::mime::{self, Address};
use crate::store::ReplyContext;
use crate::{Draft, Engine, Error, MessageTarget};

/// What a reply draft answers: the sender, everyone, or nobody (a forward).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyMode {
    Reply,
    All,
    Forward,
}

impl Engine {
    /// A draft answering or forwarding `target`. Nothing is stored: the draft is
    /// the composer's starting point.
    ///
    /// # Errors
    /// `MessageNotFound`, `UnknownAccount` or `SourceUnavailable`.
    pub async fn draft_reply(
        &self,
        target: MessageTarget,
        mode: ReplyMode,
    ) -> Result<Draft, Error> {
        let open = self.find_account(target.account_id)?;
        let store = open.store_or_unavailable()?;
        let original = store
            .reply_context(target.message_id)
            .await?
            .ok_or(Error::MessageNotFound)?;
        let own_address = open.account.address.as_deref();
        Ok(match mode {
            ReplyMode::Reply => reply_draft(&original, own_address, false, target),
            ReplyMode::All => reply_draft(&original, own_address, true, target),
            ReplyMode::Forward => forward_draft(&original),
        })
    }
}

fn reply_draft(
    original: &ReplyContext,
    own_address: Option<&str>,
    reply_all: bool,
    target: MessageTarget,
) -> Draft {
    let is_own = |address: &Address| {
        own_address.is_some_and(|own| own.eq_ignore_ascii_case(&address.address))
    };
    // Stored lists were written by the engine, so they always read back; an
    // unreadable one (a newer format, say) just leaves the field for the person.
    let reply_to = mime::parse_address_list(&original.reply_to).unwrap_or_default();
    let recipients = mime::parse_address_list(&original.reply_recipients).unwrap_or_default();

    let answering_own_message = !reply_to.is_empty() && reply_to.iter().all(is_own);
    let (to, cc) = if answering_own_message {
        // Gmail and most clients answer the original recipients instead.
        let others: Vec<Address> = recipients
            .into_iter()
            .filter(|address| !is_own(address))
            .collect();
        if reply_all {
            (others, Vec::new())
        } else {
            (others.into_iter().take(1).collect(), Vec::new())
        }
    } else if reply_all {
        let cc = recipients
            .into_iter()
            .filter(|address| !is_own(address) && !contains(&reply_to, address))
            .collect();
        (reply_to, cc)
    } else {
        (reply_to, Vec::new())
    };

    Draft {
        to: mime::format_address_list(&to),
        cc: mime::format_address_list(&cc),
        bcc: String::new(),
        subject: mime::reply_subject(&original.subject),
        body: String::new(),
        body_html_v1: None,
        in_reply_to: Some(target.message_id),
    }
}

/// A forward starts a new conversation with the original quoted in the body.
fn forward_draft(original: &ReplyContext) -> Draft {
    // A message stored with only a display name has no address to put in brackets.
    let sender = if original.sender_address.is_empty() {
        original.sender_name.clone()
    } else {
        mime::format_address_list(&[Address {
            name: Some(original.sender_name.clone()).filter(|name| !name.is_empty()),
            address: original.sender_address.clone(),
        }])
    };
    let body = format!(
        "\n\n---------- Forwarded message ----------\nFrom: {}\nSubject: {}\n\n{}",
        sender, original.subject, original.body
    );
    Draft {
        subject: mime::forward_subject(&original.subject),
        body,
        ..Draft::default()
    }
}

fn contains(addresses: &[Address], wanted: &Address) -> bool {
    addresses
        .iter()
        .any(|address| address.address.eq_ignore_ascii_case(&wanted.address))
}
