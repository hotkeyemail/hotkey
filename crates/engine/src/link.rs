mod anchors;
mod pick;

use std::fmt;

use crate::html::{MAX_HTML_BYTES, RENDER_SLOTS};
use crate::intent::clean::clean;
use crate::{AccountId, Engine, Error, MessageId, ThreadId};

/// The one link a message is evidently asking its reader to open.
#[derive(Clone, PartialEq, Eq)]
pub struct ThreadLink {
    pub url: String,
    /// The words the message put on the link, if it put any.
    pub label: Option<String>,
}

impl fmt::Debug for ThreadLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ThreadLink").finish_non_exhaustive()
    }
}

impl Engine {
    /// The clear link of the newest message of a conversation: the only link worded as
    /// an action, or else the only link at all. Footer, subscription and meeting links
    /// never count. Derived on demand from the stored message, with no network access.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn thread_link(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<Option<ThreadLink>, Error> {
        let Some(newest) = self
            .readable(account)?
            .newest_complete_message(thread)
            .await?
        else {
            return Ok(None);
        };
        if !newest.complete {
            return Ok(None);
        }
        let slot = RENDER_SLOTS
            .get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(2)))
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::SourceUnavailable)?;
        let message = u32::try_from(newest.message).map_err(|_| Error::SourceUnavailable)?;
        let raw = match self.raw_message(account, MessageId(message)).await {
            Ok(raw) => Some(raw),
            Err(Error::RawCopyUnavailable) => None,
            Err(error) => return Err(error),
        };
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let links = raw.as_deref().and_then(html_of).map_or_else(
                || anchors::in_text(&clean(&newest.body)),
                |html| anchors::in_html(&html),
            );
            pick::clear_link(links)
        })
        .await
        .map_err(|_| Error::SourceUnavailable)
    }
}

fn html_of(raw: &[u8]) -> Option<String> {
    let parsed = mail_parser::MessageParser::default().parse(raw)?;
    if parsed.html_body().len() == 0 {
        return None;
    }
    let html = parsed.body_html(0)?;
    (html.len() <= MAX_HTML_BYTES).then(|| html.into_owned())
}
